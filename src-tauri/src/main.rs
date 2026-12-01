#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bootstrap;
mod cleanup;
mod dns;
mod probe;
mod releases;
mod service;
mod updater;
mod warp;
mod zapret;

use service::{Core, Settings, Status};
use std::{path::PathBuf, sync::atomic::{AtomicBool, Ordering}, time::Duration};
use tauri::{
    image::Image,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager, State, WindowEvent,
};
use tauri_plugin_autostart::ManagerExt;
use tokio::sync::Mutex;
use tauri_plugin_window_state::{AppHandleExt, StateFlags};

const WINDOW_STATE: StateFlags = StateFlags::SIZE.union(StateFlags::POSITION).union(StateFlags::MAXIMIZED);

type Shared = Mutex<Core>;
#[derive(Default)]
struct Quitting(AtomicBool);

#[tauri::command]
fn open_warp_install() -> Result<(), String> {
    tauri_plugin_opener::open_url("https://developers.cloudflare.com/warp-client/get-started/windows/", None::<&str>)
        .map_err(|error| error.to_string())
}

#[tauri::command]
async fn status(core: State<'_, Shared>) -> Result<Status, String> {
    Ok(core.lock().await.status())
}

#[tauri::command]
async fn toggle(app: AppHandle, core: State<'_, Shared>, feature: String, enabled: bool) -> Result<Status, String> {
    let mut core = core.lock().await;
    core.toggle(&feature, enabled).await?;
    let status = core.status();
    update_tray(&app, &status);
    Ok(status)
}

#[tauri::command]
async fn save_settings(app: AppHandle, core: State<'_, Shared>, settings: Settings) -> Result<Status, String> {
    settings.validate()?;
    let mut core = core.lock().await;
    let previous = &core.settings;
    let current = core.status();
    if current.dpi && (previous.scope != settings.scope || previous.domains != settings.domains ||
        previous.exclusions != settings.exclusions || previous.strategy != settings.strategy) {
        return Err("Turn off Bypass DPI before editing routing or strategy.".into());
    }
    if current.dns && previous.mode != settings.mode {
        return Err("Turn off Cloudflare before changing modes.".into());
    }
    let autolaunch = app.autolaunch();
    let changed = previous.autostart != settings.autostart;
    let set_autostart = |enabled| if enabled { autolaunch.enable() } else { autolaunch.disable() };
    if changed { set_autostart(settings.autostart).map_err(|error| error.to_string())?; }
    if let Err(error) = core.persist(&settings) {
        if changed {
            set_autostart(previous.autostart).map_err(|rollback| format!("{error}; autostart rollback: {rollback}"))?;
        }
        return Err(error);
    }
    core.settings = settings;
    let status = core.status();
    update_tray(&app, &status);
    Ok(status)
}

#[tauri::command]
async fn rescan(app: AppHandle, core: State<'_, Shared>) -> Result<Status, String> {
    let mut core = core.lock().await;
    core.rescan().await?;
    let status = core.status();
    update_tray(&app, &status);
    Ok(status)
}

fn storage(app: &AppHandle) -> tauri::Result<PathBuf> {
    #[cfg(target_os = "windows")]
    if let Some(local) = std::env::var_os("LOCALAPPDATA") { return Ok(PathBuf::from(local).join("Void")); }
    #[cfg(target_os = "linux")]
    if let Some(home) = std::env::var_os("HOME") { return Ok(PathBuf::from(home).join(".local/share/void")); }
    app.path().app_local_data_dir()
}

fn tray_icon(filled: bool) -> Image<'static> {
    let mut rgba = Vec::with_capacity(24 * 24 * 4);
    for y in 0..24 {
        for x in 0..24 {
            let radius = ((x as f32 - 11.5).powi(2) + (y as f32 - 11.5).powi(2)).sqrt();
            let outer = (9.5 - radius).clamp(0.0, 1.0);
            let coverage = if filled { outer } else { outer * (radius - 6.8).clamp(0.0, 1.0) };
            rgba.extend_from_slice(&[244, 244, 246, (coverage * 255.0) as u8]);
        }
    }
    Image::new_owned(rgba, 24, 24)
}

fn update_tray(app: &AppHandle, status: &Status) {
    let russian = status.settings.language == "ru";
    let text = |en, ru| if russian { ru } else { en };
    if let Some(tray) = app.tray_by_id("void") {
        let active = status.dpi || status.dns;
        let _ = tray.set_icon(Some(tray_icon(active)));
        let _ = tray.set_tooltip(Some(if active {
            text("VOID · Active", "VOID · Активно")
        } else {
            text("VOID · Ready", "VOID · Готово")
        }));
    }
    if let Some(items) = app.try_state::<TrayItems>() {
        let _ = items.open.set_text(text("Open VOID", "Открыть VOID"));
        let _ = items.exit.set_text(text("Quit VOID", "Выйти из VOID"));
        let _ = items.dpi.set_text(if status.dpi {
            text("Turn off Bypass DPI", "Выключить обход DPI")
        } else {
            text("Turn on Bypass DPI", "Включить обход DPI")
        });
        let _ = items.dns.set_text(if status.settings.mode == "warp" {
            if status.dns { text("Disconnect WARP", "Отключить WARP") }
            else { text("Connect WARP", "Подключить WARP") }
        } else if status.dns {
            text("Turn off Cloudflare DNS", "Выключить Cloudflare DNS")
        } else {
            text("Turn on Cloudflare DNS", "Включить Cloudflare DNS")
        });
    }
}

struct TrayItems {
    open: MenuItem<tauri::Wry>,
    dpi: MenuItem<tauri::Wry>,
    dns: MenuItem<tauri::Wry>,
    exit: MenuItem<tauri::Wry>,
}

fn show(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn quit(app: AppHandle) {
    if app.state::<Quitting>().0.swap(true, Ordering::SeqCst) { return; }
    tauri::async_runtime::spawn(async move {
        let state = app.state::<Shared>();
        let mut core = state.lock().await;
        match core.shutdown().await {
            Ok(()) => app.exit(0),
            Err(error) => {
                core.error = Some(error);
                app.state::<Quitting>().0.store(false, Ordering::SeqCst);
                show(&app);
            }
        }
    });
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| show(app)))
        .plugin(tauri_plugin_autostart::Builder::new().build())
        .plugin(tauri_plugin_window_state::Builder::default().with_state_flags(WINDOW_STATE).build())
        .manage(Quitting::default())
        .invoke_handler(tauri::generate_handler![status, toggle, save_settings, rescan, open_warp_install, releases::check_updates, releases::open_releases])
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.app_handle().save_window_state(WINDOW_STATE);
                if window.app_handle().tray_by_id("void").is_some() {
                    let _ = window.hide();
                } else {
                    quit(window.app_handle().clone());
                }
            }
        })
        .setup(|app| {
            let handle = app.handle().clone();
            let update_handle = handle.clone();
            let root = storage(&handle)?;
            let mut core = Core::new(root);
            if let Err(error) = tauri::async_runtime::block_on(cleanup::remove(&core.root)) {
                core.error = Some(error);
            }
            let initial_status = core.status();
            app.manage(Mutex::new(core));
            let open = MenuItem::with_id(app, "open", "Open VOID", true, None::<&str>)?;
            let dpi = MenuItem::with_id(app, "dpi", "Turn on Bypass DPI", true, None::<&str>)?;
            let dns = MenuItem::with_id(app, "dns", "Turn on Cloudflare", true, None::<&str>)?;
            let exit = MenuItem::with_id(app, "quit", "Quit VOID", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &dpi, &dns, &exit])?;
            app.manage(TrayItems { open, dpi, dns, exit });
            if let Err(error) = TrayIconBuilder::with_id("void").icon(tray_icon(false)).menu(&menu)
                .tooltip("VOID · standby").show_menu_on_left_click(false)
                .on_tray_icon_event(|tray, event| {
                    if matches!(event, TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. }) {
                        show(tray.app_handle());
                    }
                })
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "open" => show(app),
                    "quit" => quit(app.clone()),
                    "dpi" | "dns" => {
                        let feature = event.id().as_ref().to_owned();
                        let app = app.clone();
                        tauri::async_runtime::spawn(async move {
                            let state = app.state::<Shared>();
                            let mut core = state.lock().await;
                            let status = core.status();
                            let enabled = if feature == "dpi" { !status.dpi } else { !status.dns };
                            if let Err(error) = core.toggle(&feature, enabled).await {
                                core.error = Some(error);
                                show(&app);
                            }
                            update_tray(&app, &core.status());
                        });
                    }
                    _ => {}
                }).build(app)
            {
                tauri::async_runtime::block_on(async {
                    app.state::<Shared>().lock().await.error = Some(format!("Tray unavailable: {error}"));
                });
            }
            update_tray(&handle, &initial_status);
            tauri::async_runtime::spawn(async move {
                loop {
                    tokio::time::sleep(Duration::from_secs(8)).await;
                    if handle.state::<Quitting>().0.load(Ordering::SeqCst) { break; }
                    let state = handle.state::<Shared>();
                    let mut core = state.lock().await;
                    core.recover().await;
                    update_tray(&handle, &core.status());
                }
            });
            tauri::async_runtime::spawn(async move {
                loop {
                    let state = update_handle.state::<Shared>();
                    let (enabled, root) = {
                        let core = state.lock().await;
                        (core.settings.updates, core.root.clone())
                    };
                    if enabled {
                        let _ = updater::refresh(&root).await;
                    }
                    tokio::time::sleep(Duration::from_secs(3600)).await;
                }
            });
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("VOID initialization failed")
        .run(|app, event| {
            if let tauri::RunEvent::ExitRequested { api, .. } = event {
                if !app.state::<Quitting>().0.load(Ordering::SeqCst) {
                    api.prevent_exit();
                    quit(app.clone());
                }
            }
        });
}
