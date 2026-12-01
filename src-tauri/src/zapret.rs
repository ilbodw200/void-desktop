use crate::{cleanup, service::Settings};
#[cfg(not(windows))]
use crate::{bootstrap, updater};
use std::{path::Path, process::Stdio, time::Duration};
use tokio::{process::Child, time::sleep};
#[cfg(not(windows))]
use tokio::process::Command;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
mod flowseal;

pub struct Worker {
    child: Child,
    #[cfg(windows)]
    _job: std::os::windows::io::OwnedHandle,
}

impl Worker {
    pub fn try_wait(&mut self) -> std::io::Result<Option<std::process::ExitStatus>> {
        self.child.try_wait()
    }
}

#[cfg(windows)]
pub fn presets() -> impl Iterator<Item = &'static str> {
    flowseal::PROFILES.iter().map(|(name, _)| *name)
}

#[cfg(not(windows))]
pub fn presets() -> impl Iterator<Item = &'static str> {
    ["v4-general", "v4-split"].into_iter()
}

const FOCUSED: &str = "youtube.com\nyoutu.be\ngooglevideo.com\nytimg.com\nyoutubei.googleapis.com\ndiscord.com\ndiscord.gg\ndiscordapp.com\ndiscordapp.net\n";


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

pub async fn start(root: &Path, settings: &Settings, preset: &str) -> Result<Worker, String> {
    #[cfg(windows)]
    let (dir, mut command) = flowseal::command(root, settings, preset)?;
    #[cfg(not(windows))]
    let (dir, mut command) = linux_command(root, settings, preset)?;
    let log = tempfile::tempfile_in(&dir).map_err(|error| error.to_string())?;
    let pipe = || log.try_clone().map(Stdio::from).map_err(|error| error.to_string());
    command.kill_on_drop(true).stdin(Stdio::null())
        .stdout(pipe()?).stderr(pipe()?);
    #[cfg(windows)]
    let job = windows::create_job().map_err(|error| format!("Could not prepare winws supervision: {error}"))?;
    let mut child = command.spawn().map_err(|error| {
        #[cfg(target_os = "windows")]
        if error.raw_os_error() == Some(740) {
            return "Windows requires administrator privileges to start winws and WinDivert.".to_owned();
        }
        format!("Zapret launch failed: {error}")
    })?;
    #[cfg(windows)]
    {
        if let Err(error) = windows::attach(&job, &child) {
            if let Some(status) = child.try_wait().map_err(|error| error.to_string())? {
                return Err(start_failure(status, log));
            }
            let _ = child.kill().await;
            return Err(format!("Could not supervise winws: {error}"));
        }
    }
    sleep(Duration::from_millis(650)).await;
    if let Some(status) = child.try_wait().map_err(|error| error.to_string())? {
        return Err(start_failure(status, log));
    }
    #[cfg(target_os = "linux")]
    if let Err(error) = cleanup::add(root).await {
        let _ = child.kill().await;
        return Err(error);
    }
    Ok(Worker {
        child,
        #[cfg(windows)]
        _job: job,
    })
}

#[cfg(not(windows))]
fn linux_command(root: &Path, settings: &Settings, preset: &str) -> Result<(std::path::PathBuf, Command), String> {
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
    let exclusion = if excluded.is_empty() { vec![] } else { vec!["--hostlist-exclude=exclude.txt"] };
    let mut command = Command::new(dir.join("nfqws"));
    command.current_dir(&dir).arg("--qnum=21790")
        .arg("--filter-tcp=443").arg("--hostlist=domains.txt").args(&exclusion);
    if preset == "v4-split" {
        command.args(["--dpi-desync=multisplit", "--dpi-desync-split-pos=1,midsld"]);
    } else {
        command.args(["--dpi-desync=fake,multidisorder", "--dpi-desync-split-pos=1,midsld", "--dpi-desync-fooling=badseq"]);
    }
    command.args(["--new", "--filter-udp=443", "--filter-l7=quic", "--hostlist=domains.txt"])
        .args(&exclusion).args(["--dpi-desync=fake", "--dpi-desync-repeats=5", "--new",
            "--filter-udp=50000-50100", "--filter-l7=discord,stun", "--dpi-desync=fake", "--dpi-desync-repeats=5"]);
    Ok((dir, command))
}

fn start_failure(status: std::process::ExitStatus, mut log: std::fs::File) -> String {
    use std::io::{Read, Seek, SeekFrom};
    let mut bytes = Vec::new();
    if let Ok(length) = log.metadata().map(|metadata| metadata.len()) {
        if log.seek(SeekFrom::Start(length.saturating_sub(8192))).is_ok() {
            let _ = log.take(8192).read_to_end(&mut bytes);
        }
    }
    let output = String::from_utf8_lossy(&bytes);
    if output.contains("already running with the same filter") {
        return "Another winws process is already using this filter. Exit the other Zapret instance and retry.".into();
    }
    let details: Vec<_> = output.lines().rev().map(str::trim).filter(|line| !line.is_empty()).take(3).collect();
    if details.is_empty() {
        format!("Zapret exited ({status}) without a startup message.")
    } else {
        format!("Zapret exited ({status}): {}", details.into_iter().rev().collect::<Vec<_>>().join(" · "))
    }
}

pub async fn stop(root: &Path, child: &mut Option<Worker>) -> Result<(), String> {
    if let Some(mut process) = child.take() {
        let result = match process.try_wait() {
            Ok(Some(_)) => Ok(()),
            Ok(None) => process.child.kill().await,
            Err(error) => Err(error),
        };
        if let Err(error) = result {
            *child = Some(process);
            return Err(error.to_string());
        }
    }
    cleanup::remove(root).await
}
