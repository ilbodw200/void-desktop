use serde::{Deserialize, Serialize};
use std::time::Duration;

const REPOSITORY: &str = "https://github.com/ilbodw200/void-desktop/releases";
const LATEST: &str = "https://api.github.com/repos/ilbodw200/void-desktop/releases/latest";

#[derive(Deserialize)]
struct GitHubRelease {
    tag_name: String,
    body: Option<String>,
}

#[derive(Serialize)]
pub struct UpdateInfo {
    installed: &'static str,
    latest: String,
    available: bool,
    notes: String,
}

#[tauri::command]
pub async fn check_updates() -> Result<UpdateInfo, String> {
    let installed = env!("CARGO_PKG_VERSION");
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("VOID/", env!("CARGO_PKG_VERSION")))
        .build().map_err(|error| error.to_string())?;
    let response = client.get(LATEST).header("Accept", "application/vnd.github+json")
        .send().await.and_then(reqwest::Response::error_for_status)
        .map_err(|error| error.to_string())?;
    let mut response = response;
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|error| error.to_string())? {
        if bytes.len() + chunk.len() > 262_144 { return Err("Release information exceeds the allowed size".into()); }
        bytes.extend(chunk);
    }
    let release: GitHubRelease = serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
    let tag = release.tag_name.trim_start_matches('v');
    let latest = semver::Version::parse(tag).or_else(|_| semver::Version::parse(&format!("{tag}.0")))
        .map_err(|error| error.to_string())?;
    let current = semver::Version::parse(installed).map_err(|error| error.to_string())?;
    Ok(UpdateInfo {
        installed, available: latest > current, latest: latest.to_string(),
        notes: release.body.unwrap_or_default().chars().take(6_000).collect(),
    })
}

#[tauri::command]
pub fn open_releases() -> Result<(), String> {
    tauri_plugin_opener::open_url(REPOSITORY, None::<&str>).map_err(|error| error.to_string())
}
