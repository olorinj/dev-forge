//! Unified VirtualBox (`VBoxManage`) facade.
//!
//! Centralizes cross-platform binary discovery (cached once via `OnceLock`),
//! timeout-guarded execution on Linux to prevent `VBoxSVC` IPC deadlocks,
//! and structured queries (version, default machine folder).

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::OnceLock;

static VBOXMANAGE_PATH: OnceLock<PathBuf> = OnceLock::new();

/// Resolves and caches the `VBoxManage` executable path across Windows, macOS, and Linux.
pub fn find_vboxmanage_binary() -> &'static Path {
    VBOXMANAGE_PATH
        .get_or_init(resolve_vboxmanage_uncached)
        .as_path()
}

fn resolve_vboxmanage_uncached() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Ok(path_var) = std::env::var("PATH") {
            for dir in std::env::split_paths(&path_var) {
                let cand = dir.join("VBoxManage.exe");
                if cand.is_file() {
                    return cand;
                }
            }
        }
        for env_var in ["VBOX_MSI_INSTALL_PATH", "VBOX_INSTALL_PATH"] {
            if let Ok(base) = std::env::var(env_var) {
                let cand = PathBuf::from(base).join("VBoxManage.exe");
                if cand.is_file() {
                    return cand;
                }
            }
        }
        for candidate in [
            r"C:\Program Files\Oracle\VirtualBox\VBoxManage.exe",
            r"C:\Program Files (x86)\Oracle\VirtualBox\VBoxManage.exe",
        ] {
            let p = PathBuf::from(candidate);
            if p.is_file() {
                return p;
            }
        }
        PathBuf::from("VBoxManage.exe")
    }

    #[cfg(target_os = "macos")]
    {
        for candidate in [
            "/Applications/VirtualBox.app/Contents/MacOS/VBoxManage",
            "/usr/local/bin/VBoxManage",
            "/usr/bin/VBoxManage",
        ] {
            let p = PathBuf::from(candidate);
            if p.is_file() {
                return p;
            }
        }
        PathBuf::from("VBoxManage")
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        for candidate in ["/usr/bin/VBoxManage", "/usr/local/bin/VBoxManage"] {
            let p = PathBuf::from(candidate);
            if p.is_file() {
                return p;
            }
        }
        PathBuf::from("VBoxManage")
    }
}

/// Builds a `Command` targeting the resolved `VBoxManage` binary.
pub fn vbox_command() -> Command {
    Command::new(find_vboxmanage_binary())
}

/// Executes `VBoxManage <args...>` capturing stdout/stderr, wrapped with `timeout <secs>`
/// on Linux to guard against `VBoxSVC` IPC deadlocks.
pub fn run_vbox_output(args: &[&str], timeout_secs: u64) -> std::io::Result<Output> {
    let vbox = find_vboxmanage_binary();
    #[cfg(target_os = "linux")]
    {
        let mut cmd = Command::new("timeout");
        cmd.arg(timeout_secs.to_string()).arg(vbox).args(args);
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
        cmd.output()
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = timeout_secs;
        let mut cmd = Command::new(vbox);
        cmd.args(args);
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
        cmd.output()
    }
}

/// Parses a `VBoxManage --version` string into `(trimmed_version, is_major_ge_7)`.
pub fn parse_vbox_version(raw: &str) -> Option<(String, bool)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let is_ge_7 = trimmed
        .split(|c: char| !c.is_ascii_digit())
        .next()
        .and_then(|major| major.parse::<u32>().ok())
        .map(|major| major >= 7)
        .unwrap_or(false);
    Some((trimmed.to_string(), is_ge_7))
}

/// Queries the installed VirtualBox version and whether it is >= 7.x.
pub fn get_vbox_version() -> Option<(String, bool)> {
    let output = run_vbox_output(&["--version"], 3).ok()?;
    if !output.status.success() {
        return None;
    }
    parse_vbox_version(&String::from_utf8_lossy(&output.stdout))
}

/// Parses `Default machine folder:` from `VBoxManage list systemproperties` output.
pub fn parse_default_machine_folder(stdout: &str) -> Option<PathBuf> {
    for line in stdout.lines() {
        if let Some(rest) = line.trim().strip_prefix("Default machine folder:") {
            let trimmed = rest.trim();
            if !trimmed.is_empty() {
                return Some(PathBuf::from(trimmed));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_find_vboxmanage_binary_non_empty() {
        let p = find_vboxmanage_binary();
        assert!(!p.as_os_str().is_empty());
    }

    #[test]
    fn test_parse_vbox_version() {
        assert_eq!(
            parse_vbox_version("7.1.4r165100\n"),
            Some(("7.1.4r165100".to_string(), true))
        );
        assert_eq!(
            parse_vbox_version("6.1.50r161033"),
            Some(("6.1.50r161033".to_string(), false))
        );
        assert_eq!(parse_vbox_version("   "), None);
    }

    #[test]
    fn test_parse_default_machine_folder() {
        let sample = "API version:                     7_1\nDefault machine folder:          /home/user/VirtualBox VMs\nVRDE auth library:               VBoxAuth\n";
        assert_eq!(
            parse_default_machine_folder(sample),
            Some(PathBuf::from("/home/user/VirtualBox VMs"))
        );
        assert_eq!(parse_default_machine_folder("no match here"), None);
    }
}
