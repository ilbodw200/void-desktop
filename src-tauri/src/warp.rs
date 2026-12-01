use serde::Serialize;

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Off,
    #[cfg(windows)]
    Connecting,
    Connected,
}

#[cfg(windows)]
mod windows {
    use super::State;
    use std::{path::PathBuf, process::Stdio, time::Duration};
    use tokio::{process::Command, time::{sleep, timeout, Instant}};

    fn executable() -> Result<PathBuf, String> {
        let path = crate::bootstrap::program_files()?
            .join("Cloudflare").join("Cloudflare WARP").join("warp-cli.exe");
        if path.is_file() { Ok(path) } else { Err("WARP_INSTALL_REQUIRED".into()) }
    }

    async fn run(executable: &std::path::Path, args: &[&str]) -> Result<String, String> {
        let mut command = Command::new(executable);
        command.creation_flags(0x08000000).args(args).kill_on_drop(true).stdin(Stdio::null());
        let output = timeout(Duration::from_secs(5), command.output()).await
            .map_err(|_| "The Cloudflare WARP client did not respond.".to_owned())?
            .map_err(|error| error.to_string())?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let stdout = String::from_utf8_lossy(&output.stdout);
            let details = if stderr.trim().is_empty() { stdout.trim() } else { stderr.trim() };
            return Err(format!("Cloudflare WARP: {}", details.chars().take(500).collect::<String>()));
        }
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }

    pub async fn state() -> State {
        async fn read() -> Result<State, String> {
            let executable = executable()?;
            let status = run(&executable, &["status"]).await?;
            let state = match status.lines().find_map(|line| line.trim().strip_prefix("Status update: ")) {
                Some("Connected") => State::Connected,
                Some(status) if status.starts_with("Connecting") => State::Connecting,
                _ => return Ok(State::Off),
            };
            let settings = run(&executable, &["settings"]).await?;
            let tunnel_mode = settings.lines().any(|line| {
                line.ends_with("Mode: WarpWithDnsOverHttps") || line.ends_with("Mode: TunnelOnly")
            });
            Ok(if tunnel_mode { state } else { State::Off })
        }
        read().await.unwrap_or(State::Off)
    }

    pub async fn set_enabled(enabled: bool) -> Result<(), String> {
        let executable = executable()?;
        if !enabled {
            run(&executable, &["disconnect"]).await?;
            return Ok(());
        }
        run(&executable, &["mode", "warp+doh"]).await?;
        run(&executable, &["connect"]).await?;
        Ok(())
    }

    pub async fn wait_until_connected() -> State {
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            let state = state().await;
            if state == State::Connected || Instant::now() >= deadline {
                return state;
            }
            sleep(Duration::from_millis(750)).await;
        }
    }
}

#[cfg(windows)]
pub use windows::{set_enabled, state, wait_until_connected};

#[cfg(not(windows))]
pub async fn state() -> State { State::Off }

#[cfg(not(windows))]
pub async fn set_enabled(_: bool) -> Result<(), String> {
    Err("Cloudflare WARP integration is available on Windows.".into())
}

#[cfg(not(windows))]
pub async fn wait_until_connected() -> State { State::Off }
