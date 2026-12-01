use crate::{bootstrap, cleanup, dns, probe, updater, warp, zapret};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{path::PathBuf, time::{Duration, SystemTime, UNIX_EPOCH}};

#[derive(Deserialize, Serialize)]
struct CachedStrategy {
    routing: String,
    preset: String,
    latency_ms: u64,
    checked_at: u64,
}

fn unix_seconds() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub scope: String,
    pub domains: String,
    pub exclusions: String,
    pub strategy: String,
    pub mode: String,
    pub autostart: bool,
    pub updates: bool,
    pub language: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            scope: "focused".into(), domains: String::new(), exclusions: String::new(),
            strategy: "auto".into(), mode: "doh".into(), autostart: false, updates: true,
            language: "en".into(),
        }
    }
}

impl Settings {
    pub fn validate(&self) -> Result<(), String> {
        if !["focused", "broad"].contains(&self.scope.as_str())
            || !["doh", "warp"].contains(&self.mode.as_str())
            || !["en", "ru"].contains(&self.language.as_str())
            || !(self.strategy == "auto" || zapret::presets().any(|name| name == self.strategy))
        {
            return Err("Invalid settings value".into());
        }
        zapret::domains(&self.domains)?;
        zapret::domains(&self.exclusions)?;
        Ok(())
    }
}

#[derive(Clone, Serialize)]
pub struct Status {
    pub dpi: bool,
    pub strategy_checked_at: Option<u64>,
    pub dns: bool,
    pub dns_address: Option<String>,
    pub warp: warp::State,
    pub warp_supported: bool,
    pub latency: Option<u64>,
    pub preset: Option<String>,
    pub presets: Vec<&'static str>,
    pub settings: Settings,
    pub error: Option<String>,
}

pub struct Core {
    pub root: PathBuf,
    pub settings: Settings,
    child: Option<zapret::Worker>,
    resolver: Option<dns::Resolver>,
    warp: warp::State,
    selected: Option<(String, Option<u64>)>,
    pub error: Option<String>,
}

impl Core {
    pub fn new(root: PathBuf) -> Self {
        let config = root.join("settings.json");
        let (settings, error) = match std::fs::read(config) {
            Ok(raw) => match serde_json::from_slice::<Settings>(&raw).map(|mut settings| {
                if cfg!(windows) {
                    if let Some(name) = match settings.strategy.as_str() {
                        "v4-general" => Some("General"),
                        "v4-split" => Some("General (ALT4)"),
                        _ => None,
                    } {
                        settings.strategy = name.to_owned();
                    }
                }
                settings
            }) {
                Ok(settings) if settings.validate().is_ok() => (settings, None),
                _ => (Settings::default(), Some("Could not read settings. Defaults are in use.".into())),
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => (Settings::default(), None),
            Err(error) => (Settings::default(), Some(error.to_string())),
        };
        Self { root, settings, child: None, resolver: None, warp: warp::State::Off, selected: None, error }
    }

    pub fn status(&self) -> Status {
        let resolver = self.resolver.as_ref().filter(|resolver| resolver.running());
        let cache = self.cached_strategy();
        Status {
            dpi: self.child.is_some(),
            strategy_checked_at: cache.as_ref()
                .filter(|cache| self.selected.as_ref().is_none_or(|(preset, _)| *preset == cache.preset))
                .map(|cache| cache.checked_at),
            dns: if self.settings.mode == "warp" { self.warp != warp::State::Off } else { resolver.is_some() },
            dns_address: resolver.map(|resolver| resolver.address.to_string()),
            warp: self.warp,
            warp_supported: cfg!(windows),
            latency: self.selected.as_ref().and_then(|item| item.1)
                .or_else(|| resolver.map(|resolver| resolver.latency)),
            preset: self.selected.as_ref().map(|item| item.0.clone()),
            presets: zapret::presets().collect(),
            settings: self.settings.clone(),
            error: self.error.clone(),
        }
    }

    pub fn persist(&self, settings: &Settings) -> Result<(), String> {
        std::fs::create_dir_all(&self.root).map_err(|error| error.to_string())?;
        let data = serde_json::to_vec_pretty(settings).map_err(|error| error.to_string())?;
        bootstrap::write_atomic(&self.root.join("settings.json"), &data)
    }

    fn routing_key(&self) -> String {
        let settings = &self.settings;
        let inputs = (&settings.scope, &settings.domains, &settings.exclusions, self.warp == warp::State::Connected);
        let mut digest = Sha256::new();
        digest.update(env!("CARGO_PKG_VERSION").as_bytes());
        digest.update(serde_json::to_vec(&inputs).expect("routing settings serialize"));
        if settings.scope == "broad" {
            digest.update(updater::list(&self.root).as_bytes());
        }
        format!("{:x}", digest.finalize())
    }

    fn cached_strategy(&self) -> Option<CachedStrategy> {
        if self.settings.strategy != "auto" { return None; }
        let bytes = std::fs::read(self.root.join("strategy-cache.json")).ok()?;
        let cache: CachedStrategy = serde_json::from_slice(&bytes).ok()?;
        let age = unix_seconds().checked_sub(cache.checked_at)?;
        (age < 24 * 60 * 60 && cache.routing == self.routing_key()
            && zapret::presets().any(|name| name == cache.preset)).then_some(cache)
    }

    pub async fn toggle(&mut self, feature: &str, enabled: bool) -> Result<(), String> {
        match (feature, enabled) {
            ("dns", enabled) if self.settings.mode == "warp" => {
                warp::set_enabled(enabled).await?;
                self.warp = if enabled { warp::wait_until_connected().await } else { warp::State::Off };
                if enabled && self.warp != warp::State::Connected {
                    return Err("WARP_NOT_CONNECTED".into());
                }
            }
            ("dns", true) if !self.status().dns => { self.resolver = Some(dns::start().await?); }
            ("dns", false) => { self.resolver = None; }
            ("dpi", true) if self.child.is_none() => { self.rescan().await?; }
            ("dpi", false) => { self.stop_dpi().await?; }
            ("dpi" | "dns", true) => {}
            _ => return Err("Unknown feature".into()),
        }
        self.error = None;
        Ok(())
    }

    async fn stop_dpi(&mut self) -> Result<(), String> {
        self.selected = None;
        zapret::stop(&self.root, &mut self.child).await
    }

    pub async fn rescan(&mut self) -> Result<(), String> {
        let recovery = self.selected.clone();
        let result = self.scan().await;
        if let (Err(_), Some((preset, latency))) = (&result, recovery) {
            if self.child.is_none() {
                if let Ok(child) = zapret::start(&self.root, &self.settings, &preset).await {
                    self.child = Some(child);
                    self.selected = Some((preset, latency));
                }
            }
        }
        result
    }

    async fn scan(&mut self) -> Result<(), String> {
        self.stop_dpi().await?;
        if self.settings.strategy != "auto" {
            let strategy = self.settings.strategy.clone();
            self.child = Some(zapret::start(&self.root, &self.settings, &strategy).await?);
            self.selected = Some((strategy, None));
            return Ok(());
        }
        let mut winner = None;
        let mut errors = Vec::new();
        let mut pending: Vec<_> = zapret::presets().collect();
        for limit in [Duration::from_millis(1500), Duration::from_secs(3)] {
            for preset in std::mem::take(&mut pending) {
                match zapret::start(&self.root, &self.settings, preset).await {
                    Ok(child) => self.child = Some(child),
                    Err(error) => {
                        cleanup::remove(&self.root).await?;
                        errors.push(format!("{preset}: {error}"));
                        continue;
                    }
                }
                let deadline = winner.map_or(limit, |(_, quickest): (&str, Duration)| quickest.min(limit));
                let speed = probe::connection(deadline).await;
                let still_running = self.child.as_mut()
                    .is_some_and(|child| matches!(child.try_wait(), Ok(None)));
                let speed = if still_running { speed } else { Err("Zapret stopped during the scan".into()) };
                self.stop_dpi().await?;
                match speed {
                    Ok(Some(elapsed)) if winner.is_none_or(|(_, quickest)| elapsed < quickest) => {
                        winner = Some((preset, elapsed));
                    }
                    Ok(Some(_)) => {}
                    Ok(None) => pending.push(preset),
                    Err(error) => errors.push(format!("{preset}: {error}")),
                }
            }
            if winner.is_some() || pending.is_empty() {
                break;
            }
        }
        errors.extend(pending.into_iter().map(|preset| format!("{preset}: HTTPS check timed out")));
        let (preset, latency) = winner.ok_or_else(|| errors.join(" · "))?;
        self.child = Some(zapret::start(&self.root, &self.settings, preset).await?);
        let latency_ms = latency.as_millis() as u64;
        let cache = CachedStrategy {
            routing: self.routing_key(), preset: preset.into(), latency_ms, checked_at: unix_seconds(),
        };
        if let Ok(bytes) = serde_json::to_vec(&cache) {
            let _ = bootstrap::write_atomic(&self.root.join("strategy-cache.json"), &bytes);
        }
        self.selected = Some((cache.preset, Some(latency_ms)));
        Ok(())
    }

    pub async fn recover(&mut self) {
        if self.settings.mode == "warp" {
            self.warp = warp::state().await;
        }
        let dpi_stopped = self.child.as_mut().is_some_and(|child| !matches!(child.try_wait(), Ok(None)));
        if dpi_stopped {
            let previous = self.selected.clone();
            let result = async {
                self.stop_dpi().await?;
                if let Some((preset, latency)) = previous {
                    self.child = Some(zapret::start(&self.root, &self.settings, &preset).await?);
                    self.selected = Some((preset, latency));
                }
                Ok::<(), String>(())
            }.await;
            if let Err(error) = result { self.error = Some(error); }
        }
        if self.resolver.as_ref().is_some_and(|resolver| !resolver.running()) {
            self.resolver = None;
            if let Err(error) = self.toggle("dns", true).await { self.error = Some(error); }
        }
    }

    pub async fn shutdown(&mut self) -> Result<(), String> {
        self.resolver = None;
        self.stop_dpi().await
    }
}
