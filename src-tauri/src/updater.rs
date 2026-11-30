use crate::bootstrap::{verify, write_atomic};
use reqwest::{Client, Url};
use std::{io::{Cursor, Read}, path::Path, time::Duration};

const URL: &str = "https://github.com/Flowseal/zapret-discord-youtube/releases/download/2.0.0-rc2/zapret-discord-youtube-2.0.0-rc2.zip";
const DIGEST: &str = "fcb3588a679413db96793e731cea8762bdd509e9991949dee552732b4228e3cc";
const ENTRY: &str = "zapret-discord-youtube-2.0.0-rc2/lists/list-general.txt";
pub const OFFLINE: &str = include_str!("../vendor/domains.txt");
const CACHE_NAME: &str = "verified-flowseal-domains.txt";

pub fn list(root: &Path) -> String {
    std::fs::read(root.join(CACHE_NAME)).ok()
        .filter(|bytes| bytes == OFFLINE.as_bytes())
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .unwrap_or_else(|| OFFLINE.to_owned())
}

pub async fn refresh(root: &Path) -> Result<(), String> {
    const LIMIT: usize = 2 * 1024 * 1024;
    let destination = root.join(CACHE_NAME);
    if std::fs::read(&destination).is_ok_and(|bytes| bytes == OFFLINE.as_bytes()) {
        return Ok(());
    }
    std::fs::create_dir_all(root).map_err(|error| error.to_string())?;
    let client = Client::builder().timeout(Duration::from_secs(25)).redirect(
        reqwest::redirect::Policy::custom(|attempt| {
            if attempt.url().scheme() == "https" && attempt.previous().len() < 5 {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }),
    ).build().map_err(|error| error.to_string())?;
    let mirrors = std::iter::once(URL).chain(option_env!("VOID_FLOWSEAL_MIRROR"));
    for url in mirrors.filter_map(|url| Url::parse(url).ok()).filter(|url| url.scheme() == "https") {
        let Ok(response) = client.get(url).send().await else { continue };
        let Ok(mut response) = response.error_for_status() else { continue };
        let mut bytes = Vec::new();
        loop {
            match response.chunk().await {
                Ok(Some(chunk)) if bytes.len() + chunk.len() <= LIMIT => bytes.extend(chunk),
                Ok(None) if verify(&bytes, DIGEST) => {
                    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|error| error.to_string())?;
                    let entry = archive.by_name(ENTRY).map_err(|error| error.to_string())?;
                    let mut domains = Vec::new();
                    entry.take(OFFLINE.len() as u64 + 1).read_to_end(&mut domains).map_err(|error| error.to_string())?;
                    if domains != OFFLINE.as_bytes() { break; }
                    return write_atomic(&destination, &domains);
                }
                _ => break,
            }
        }
    }
    write_atomic(&destination, OFFLINE.as_bytes())
}
