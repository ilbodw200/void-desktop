use sha2::{Digest, Sha256};
use std::{fs, path::{Path, PathBuf}};

pub struct Asset {
    pub name: &'static str,
    pub data: &'static [u8],
    pub sha256: &'static str,
}

include!(concat!(env!("CARGO_MANIFEST_DIR"), "/vendor/assets.rs"));

pub fn verify(bytes: &[u8], expected: &str) -> bool {
    format!("{:x}", Sha256::digest(bytes)) == expected
}

pub fn install(root: &Path) -> Result<PathBuf, String> {
    if ASSETS.is_empty() {
        return Err("The Zapret bundle does not support this platform.".into());
    }
    let dir = root.join("components").join("zapret-v72.13");
    fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    for asset in ASSETS {
        if !verify(asset.data, asset.sha256) {
            return Err(format!("Embedded checksum mismatch: {}", asset.name));
        }
        let path = dir.join(asset.name);
        if !fs::read(&path).is_ok_and(|bytes| verify(&bytes, asset.sha256)) {
            write_atomic(&path, asset.data)?;
        }
        #[cfg(unix)]
        if asset.name == "nfqws" {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o700))
                .map_err(|error| error.to_string())?;
        }
    }
    Ok(dir)
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let parent = path.parent().ok_or("Missing destination directory")?;
    let mut temporary = tempfile::NamedTempFile::new_in(parent).map_err(|error| error.to_string())?;
    temporary.write_all(bytes).map_err(|error| error.to_string())?;
    temporary.as_file().sync_all().map_err(|error| error.to_string())?;
    temporary.persist(path).map_err(|error| error.to_string())?;
    Ok(())
}
