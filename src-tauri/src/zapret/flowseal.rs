use super::{domains, windows, FOCUSED};
use crate::{bootstrap, service::Settings, updater};
use std::{os::windows::process::CommandExt, path::{Path, PathBuf}};
use tokio::process::Command;

include!(concat!(env!("CARGO_MANIFEST_DIR"), "/vendor/flowseal/profiles.rs"));
const USER_EXCLUDE: &str = "--hostlist-exclude=../lists/list-exclude-user.txt";

pub fn command(root: &Path, settings: &Settings, preset: &str) -> Result<(PathBuf, Command), String> {
    let profile = PROFILES.iter().find(|(name, _)| *name == preset)
        .map(|(_, arguments)| *arguments)
        .ok_or_else(|| format!("Unknown Flowseal profile: {preset}"))?;
    // Keep the worker, driver and DLLs outside user-writable application data.
    let protected = bootstrap::program_files()?.join("VOID Runtime");
    let dir = bootstrap::install(&protected)?;
    let legacy_worker = protected.join("components").join("zapret-v72.13").join("winws.exe");
    if legacy_worker.is_file() {
        windows::clear_orphans(&legacy_worker)?;
    }
    let executable = dir.join("bin").join("winws.exe");
    windows::clear_orphans(&executable)?;

    let extra = domains(&settings.domains)?;
    let excluded = domains(&settings.exclusions)?;
    let mut list = String::from(FOCUSED);
    if settings.scope == "broad" {
        list.push_str(&updater::list(root));
    } else {
        for domain in updater::OFFLINE.lines().filter(|domain| domain.contains("discord") || *domain == "dis.gd") {
            list.push_str(domain);
            list.push('\n');
        }
    }
    let lists = dir.join("lists");
    bootstrap::write_atomic(&lists.join("list-general.txt"), list.as_bytes())?;
    // Flowseal reserves placeholders for empty optional lists.
    let user_list = |domains: &[String]| {
        if domains.is_empty() { "domain.example.abc\n".to_owned() } else { domains.join("\n") + "\n" }
    };
    bootstrap::write_atomic(&lists.join("list-general-user.txt"), user_list(&extra).as_bytes())?;
    bootstrap::write_atomic(&lists.join("list-exclude-user.txt"), user_list(&excluded).as_bytes())?;
    bootstrap::write_atomic(&lists.join("ipset-exclude-user.txt"), b"203.0.113.113/32\n")?;

    let mut command = std::process::Command::new(executable);
    command.creation_flags(0x08000000).current_dir(dir.join("bin"));
    command.args(profile_arguments(&dir, profile));
    Ok((dir, command.into()))
}

fn profile_arguments(dir: &Path, profile: &str) -> Vec<String> {
    // winws uses Cygwin file APIs. Resolve every bundled file against the
    // protected component directory, independent of the worker's working directory.
    let directory = dir.to_string_lossy().replace('\\', "/");
    let absolute = |argument: &str| {
        if let Some((option, file)) = argument.split_once('=') {
            if let Some(file) = file.strip_prefix("../lists/") {
                return format!("{option}={directory}/lists/{file}");
            }
            if let Some(file) = file.strip_prefix("./") {
                return format!("{option}={directory}/bin/{file}");
            }
        }
        argument.to_owned()
    };
    let mut arguments = Vec::new();
    for argument in profile.lines() {
        arguments.push(absolute(argument));
        if matches!(argument, "--hostlist=../lists/list-google.txt" | "--hostlist-domains=discord.media") {
            arguments.push(absolute(USER_EXCLUDE));
        }
    }
    arguments
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_profiles_use_absolute_paths_for_lists_and_payloads() {
        let dir = Path::new(r"C:\Program Files\VOID Runtime\components\flowseal-1.10.4");
        for (name, profile) in PROFILES {
            let args = profile_arguments(dir, profile);
            assert!(args.iter().any(|arg| arg == "--ipset-exclude=C:/Program Files/VOID Runtime/components/flowseal-1.10.4/lists/ipset-exclude.txt"), "{name}");
            assert!(args.iter().any(|arg| arg.contains("=C:/Program Files/VOID Runtime/components/flowseal-1.10.4/bin/")), "{name}");
            assert!(args.iter().all(|arg| !arg.contains("=./") && !arg.contains("=../")), "{name}");
        }
    }
}
