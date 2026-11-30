use crate::{bootstrap, cleanup, service::Settings, updater};
use std::{path::Path, process::Stdio, time::Duration};
use tokio::{process::{Child, Command}, time::sleep};

pub const PRESETS: [&str; 2] = ["v4-general", "v4-split"];
const FOCUSED: &str = "youtube.com\nyoutu.be\ngooglevideo.com\nytimg.com\nyoutubei.googleapis.com\ndiscord.com\ndiscord.gg\ndiscordapp.com\ndiscordapp.net\ntelegram.org\nt.me\ntelegram.me\n";


pub fn domains(input: &str) -> Result<Vec<String>, String> {
    if input.len() > 8192 { return Err("Domain list is too long".into()); }
    input.split(|character: char| character.is_whitespace() || character == ',')
        .filter(|value| !value.is_empty())
        .map(|value| {
            let domain = value.trim_end_matches('.').to_ascii_lowercase();
            let valid = domain.len() <= 253 && domain.contains('.') && domain.split('.').all(|label|
                !label.is_empty() && label.len() <= 63 && !label.starts_with('-') && !label.ends_with('-')
                && label.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
            );
            if valid { Ok(domain) } else { Err(format!("Invalid domain: {value}")) }
        }).collect()
}

pub async fn start(root: &Path, settings: &Settings, preset: &str) -> Result<Child, String> {
    #[cfg(target_os = "windows")]
    let dir = {
        use winreg::{enums::HKEY_LOCAL_MACHINE, RegKey};
        let system = RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey(r"SOFTWARE\Microsoft\Windows\CurrentVersion")
            .map_err(|error| error.to_string())?;
        let program_files: String = system.get_value("ProgramFilesDir")
            .map_err(|error| error.to_string())?;
        // Keep the driver and its DLLs outside user-writable application data.
        let protected = std::path::PathBuf::from(program_files).join("VOID Runtime");
        bootstrap::install(&protected)?
    };
    #[cfg(not(target_os = "windows"))]
    let dir = bootstrap::install(root)?;
    let extra = domains(&settings.domains)?;
    let excluded = domains(&settings.exclusions)?;
    let mut list = String::from(FOCUSED);
    if settings.scope == "broad" {
        list.push_str(&updater::list(root));
        list.push('\n');
    }
    for domain in extra {
        list.push_str(&domain);
        list.push('\n');
    }
    bootstrap::write_atomic(&dir.join("domains.txt"), list.as_bytes())?;
    bootstrap::write_atomic(&dir.join("exclude.txt"), excluded.join("\n").as_bytes())?;
    #[cfg(target_os = "windows")]
    let mut command = {
        use std::os::windows::process::CommandExt;
        let mut command = std::process::Command::new(dir.join("winws.exe"));
        command.creation_flags(0x08000000).args(["--wf-tcp=443", "--wf-udp=443,50000-50100"]);
        Command::from(command)
    };
    #[cfg(not(target_os = "windows"))]
    let mut command = {
        let mut command = Command::new(dir.join("nfqws"));
        command.arg("--qnum=21790");
        command
    };
    let exclusion = if excluded.is_empty() { vec![] } else { vec!["--hostlist-exclude=exclude.txt"] };
    command.current_dir(&dir).kill_on_drop(true).stdin(Stdio::null())
        .stdout(Stdio::null()).stderr(Stdio::null())
        .arg("--filter-tcp=443").arg("--hostlist=domains.txt").args(&exclusion);
    if preset == "v4-split" {
        command.args(["--dpi-desync=multisplit", "--dpi-desync-split-pos=1,midsld"]);
    } else {
        command.args(["--dpi-desync=fake,multidisorder", "--dpi-desync-split-pos=1,midsld", "--dpi-desync-fooling=badseq"]);
    }
    command.args(["--new", "--filter-udp=443", "--filter-l7=quic", "--hostlist=domains.txt"])
        .args(&exclusion).args(["--dpi-desync=fake", "--dpi-desync-repeats=5", "--new",
            "--filter-udp=50000-50100", "--filter-l7=discord,stun", "--dpi-desync=fake", "--dpi-desync-repeats=5"]);
    let mut child = command.spawn().map_err(|error| {
        #[cfg(target_os = "windows")]
        if error.raw_os_error() == Some(740) {
            return "Windows requires administrator privileges to start winws and WinDivert.".to_owned();
        }
        format!("Zapret launch failed: {error}")
    })?;
    sleep(Duration::from_millis(650)).await;
    if let Some(status) = child.try_wait().map_err(|error| error.to_string())? {
        return Err(format!("Zapret exited ({status}). Check component permissions and driver availability."));
    }
    #[cfg(target_os = "linux")]
    if let Err(error) = cleanup::add(root).await {
        let _ = child.kill().await;
        return Err(error);
    }
    Ok(child)
}

pub async fn stop(root: &Path, child: &mut Option<Child>) -> Result<(), String> {
    if let Some(mut process) = child.take() {
        let result = match process.try_wait() {
            Ok(Some(_)) => Ok(()),
            Ok(None) => process.kill().await,
            Err(error) => Err(error),
        };
        if let Err(error) = result {
            *child = Some(process);
            return Err(error.to_string());
        }
    }
    cleanup::remove(root).await
}
