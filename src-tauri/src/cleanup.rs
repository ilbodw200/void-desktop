#[cfg(target_os = "linux")]
mod linux {
    use std::{fs, path::Path};
    use tokio::{io::AsyncWriteExt, process::Command};

    const TABLE: &str = "void_desktop";
    const JOURNAL: &str = "owned-nftables";
    const RULES: &[u8] = b"table inet void_desktop {
        chain output {
            type filter hook postrouting priority mangle; policy accept;
            meta mark & 0x40000000 == 0 oifname != \"lo\" tcp dport 443 ct original packets 1-12 queue num 21790 bypass
            meta mark & 0x40000000 == 0 oifname != \"lo\" udp dport { 443, 50000-50100 } ct original packets 1-12 queue num 21790 bypass
        }
    }";

    async fn nft(args: &[&str]) -> Result<std::process::Output, String> {
        Command::new("/usr/sbin/nft").args(args).output().await
            .map_err(|error| format!("nftables: {error}"))
    }

    pub async fn remove(root: &Path) -> Result<(), String> {
        let journal = root.join(JOURNAL);
        if !journal.exists() {
            return Ok(());
        }
        let result = nft(&["delete", "table", "inet", TABLE]).await?;
        if !result.status.success() {
            let tables = nft(&["list", "tables"]).await?;
            if !tables.status.success() || String::from_utf8_lossy(&tables.stdout).lines().any(|line| line.trim() == "table inet void_desktop") {
                return Err(String::from_utf8_lossy(&result.stderr).trim().to_owned());
            }
        }
        fs::remove_file(journal).map_err(|error| error.to_string())
    }

    pub async fn add(root: &Path) -> Result<(), String> {
        let current = nft(&["list", "tables"]).await?;
        if !current.status.success() {
            return Err("Zapret needs a privileged Linux backend with nftables access.".into());
        }
        if String::from_utf8_lossy(&current.stdout).lines().any(|line| line.trim() == "table inet void_desktop") {
            return Err("The VOID nftables table is already present.".into());
        }
        let journal = root.join(JOURNAL);
        super::super::bootstrap::write_atomic(&journal, b"inet void_desktop")?;
        let mut process = Command::new("/usr/sbin/nft").args(["-f", "-"])
            .stdin(std::process::Stdio::piped()).stderr(std::process::Stdio::piped())
            .kill_on_drop(true).spawn().map_err(|error| error.to_string())?;
        let mut stdin = process.stdin.take().ok_or("nftables stdin unavailable")?;
        stdin.write_all(RULES).await.map_err(|error| error.to_string())?;
        drop(stdin);
        let result = process.wait_with_output().await.map_err(|error| error.to_string())?;
        if !result.status.success() {
            return Err(String::from_utf8_lossy(&result.stderr).trim().to_owned());
        }
        Ok(())
    }
}

#[cfg(target_os = "linux")]
pub use linux::{add, remove};

#[cfg(not(target_os = "linux"))]
pub async fn remove(_: &std::path::Path) -> Result<(), String> {
    Ok(())
}
