//! Core state, `~/.dev-forge/config.toml` persistence, bounded 500-line FIFO logging,
//! project detector, and non-blocking async CLI runner.

use crate::i18n::Language;
use std::collections::VecDeque;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use sysinfo::Disks;

pub const MAX_LOG_LINES: usize = 500;

/// Bounded FIFO ring buffer guaranteeing O(1) push and maximum 500 lines (`ui-ux.md`).
#[derive(Debug, Default)]
pub struct BoundedLog {
    lines: VecDeque<String>,
}

impl BoundedLog {
    pub fn new() -> Self {
        Self {
            lines: VecDeque::with_capacity(MAX_LOG_LINES),
        }
    }

    pub fn push(&mut self, raw: impl Into<String>) {
        let clean = strip_ansi(&raw.into());
        if self.lines.len() >= MAX_LOG_LINES {
            self.lines.pop_front();
        }
        self.lines.push_back(clean);
    }

    pub fn clear(&mut self) {
        self.lines.clear();
    }

    pub fn len(&self) -> usize {
        self.lines.len()
    }

    pub fn iter(&self) -> impl Iterator<Item = &String> {
        self.lines.iter()
    }
}

/// Strips ANSI terminal escape codes so `dev-forge-cli` output renders cleanly in GUI text widgets.
pub fn strip_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for seq in chars.by_ref() {
                    if seq.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
        } else if c != '\r' {
            out.push(c);
        }
    }
    out
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct GuiPreferences {
    /// `None` = auto-detect OS language; `Some("es"|"en"|"zh"|"de"|"fr")` = explicit override.
    pub language: Option<String>,
    pub dark_mode: bool,
    pub default_target: String,
    pub default_component: String,
    pub default_package: String,
    pub default_profile: String,
    pub keep_vm: bool,
    pub clean_before_build: bool,
    pub box_out_dir: String,
    pub staging_dir: String,
    pub dock_log_open: bool,
}

impl Default for GuiPreferences {
    fn default() -> Self {
        Self {
            language: None,
            dark_mode: true,
            default_target: "all".to_string(),
            default_component: "all".to_string(),
            default_package: "all".to_string(),
            default_profile: "release".to_string(),
            keep_vm: false,
            clean_before_build: false,
            box_out_dir: detect_default_box_dir(),
            staging_dir: String::new(),
            dock_log_open: true,
        }
    }
}

pub fn get_user_config_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("FORGE_USER_CONFIG_DIR") {
        return PathBuf::from(dir);
    }
    if let Some(user_dirs) = directories::UserDirs::new() {
        return user_dirs.home_dir().join(".dev-forge");
    }
    PathBuf::from(".dev-forge")
}

pub fn get_toml_path() -> PathBuf {
    get_user_config_dir().join("config.toml")
}

pub fn get_recent_projects_path() -> PathBuf {
    get_user_config_dir().join("recent_projects.json")
}

fn detect_default_box_dir() -> String {
    // Prefer an already-existing DEV-FORGE.box folder on mounted user media if present
    #[cfg(target_os = "linux")]
    if let Some(user_dirs) = directories::UserDirs::new() {
        if let Some(username) = user_dirs.home_dir().file_name() {
            let run_media = Path::new("/run/media").join(username);
            if let Ok(entries) = std::fs::read_dir(run_media) {
                for entry in entries.flatten() {
                    let candidate = entry.path().join("DEV-FORGE.box");
                    if candidate.is_dir() {
                        return candidate.to_string_lossy().to_string();
                    }
                }
            }
        }
    }
    get_user_config_dir()
        .join("boxes")
        .to_string_lossy()
        .to_string()
}

/// Safely loads `[gui]` preferences from `~/.dev-forge/config.toml` without disturbing host keys.
pub fn load_preferences() -> GuiPreferences {
    let path = get_toml_path();
    if let Ok(content) = std::fs::read_to_string(&path) {
        if let Ok(table) = content.parse::<toml::Table>() {
            if let Some(gui_val) = table.get("gui") {
                if let Ok(prefs) = gui_val.clone().try_into::<GuiPreferences>() {
                    return prefs;
                }
            }
        }
    }
    GuiPreferences::default()
}

/// Merges `[gui]` preferences into `~/.dev-forge/config.toml` preserving all existing keys.
pub fn save_preferences(prefs: &GuiPreferences) -> Result<(), String> {
    let dir = get_user_config_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
    }

    let path = get_toml_path();
    let mut root_table = if let Ok(existing) = std::fs::read_to_string(&path) {
        existing.parse::<toml::Table>().unwrap_or_default()
    } else {
        toml::Table::new()
    };

    let gui_val = toml::Value::try_from(prefs).map_err(|e| e.to_string())?;
    root_table.insert("gui".to_string(), gui_val);

    let serialized = toml::to_string_pretty(&root_table).map_err(|e| e.to_string())?;
    std::fs::write(&path, serialized).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

pub fn reset_preferences() -> GuiPreferences {
    let defaults = GuiPreferences::default();
    let _ = save_preferences(&defaults);
    defaults
}

pub fn resolve_active_language(prefs: &GuiPreferences) -> Language {
    if let Some(ref code) = prefs.language {
        if let Some(lang) = Language::from_code(code) {
            return lang;
        }
    }
    Language::detect_os_language()
}

pub fn load_recent_projects() -> Vec<PathBuf> {
    let p = get_recent_projects_path();
    let mut projects = Vec::new();
    if let Ok(content) = std::fs::read_to_string(&p) {
        if let Ok(list) = serde_json::from_str::<Vec<String>>(&content) {
            for item in list {
                let pb = PathBuf::from(item);
                if pb.is_dir() && !projects.contains(&pb) {
                    projects.push(pb);
                }
            }
        }
    }
    if projects.is_empty() {
        if let Ok(cwd) = std::env::current_dir() {
            projects.push(cwd);
        }
    }
    projects
}

pub fn save_recent_project(path: &Path) -> Vec<PathBuf> {
    let canonical = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let mut recents = load_recent_projects();
    recents.retain(|p| p != &canonical);
    recents.insert(0, canonical);
    recents.truncate(8);

    let dir = get_user_config_dir();
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(json) = serde_json::to_string_pretty(
        &recents
            .iter()
            .map(|p| p.to_string_lossy().to_string())
            .collect::<Vec<_>>(),
    ) {
        let _ = std::fs::write(get_recent_projects_path(), json);
    }
    recents
}

#[derive(Debug, Clone)]
pub struct DistArtifact {
    pub name: String,
    pub size_human: String,
}

#[derive(Debug, Clone)]
pub struct DetectedProject {
    pub path: PathBuf,
    pub name: String,
    pub stack: String,
    pub version: String,
    pub artifacts: Vec<DistArtifact>,
}

impl DetectedProject {
    pub fn inspect(path: &Path) -> Self {
        let name = path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "project".to_string());

        let has_tauri = path.join("src-tauri").is_dir() || path.join("tauri.conf.json").is_file();
        let has_cargo = path.join("Cargo.toml").is_file();
        let has_pyproject = path.join("pyproject.toml").is_file();
        let has_go = path.join("go.mod").is_file();
        let has_cmake = path.join("CMakeLists.txt").is_file();
        let has_pkg_json = path.join("package.json").is_file();

        let stack = if has_cargo && has_tauri {
            "Rust + Tauri (Desktop GUI)".to_string()
        } else if has_cargo {
            "Rust (Cargo)".to_string()
        } else if has_pyproject {
            "Python (pyproject.toml / uv)".to_string()
        } else if has_go {
            "Go (Modules)".to_string()
        } else if has_cmake {
            "C / C++ (CMake)".to_string()
        } else if has_pkg_json {
            "Node.js / TypeScript".to_string()
        } else {
            "Multi-language Workspace".to_string()
        };

        let version = extract_version(path).unwrap_or_else(|| "0.1.0".to_string());
        let artifacts = scan_dist_artifacts(&path.join("dist"));

        Self {
            path: path.to_path_buf(),
            name,
            stack,
            version,
            artifacts,
        }
    }
}

fn extract_version(path: &Path) -> Option<String> {
    for manifest in ["Cargo.toml", "pyproject.toml"] {
        let p = path.join(manifest);
        if let Ok(text) = std::fs::read_to_string(p) {
            for line in text.lines() {
                let t = line.trim();
                if let Some(rest) = t.strip_prefix("version") {
                    let rest = rest.trim_start();
                    if let Some(val) = rest.strip_prefix('=') {
                        let clean = val.trim().trim_matches('"').trim_matches('\'');
                        if !clean.is_empty()
                            && clean.chars().next().is_some_and(|c| c.is_ascii_digit())
                        {
                            return Some(clean.to_string());
                        }
                    }
                }
            }
        }
    }
    None
}

fn scan_dist_artifacts(dist_dir: &Path) -> Vec<DistArtifact> {
    let mut items = Vec::new();
    if let Ok(entries) = std::fs::read_dir(dist_dir) {
        for entry in entries.flatten() {
            if let Ok(meta) = entry.metadata() {
                if meta.is_file() {
                    items.push(DistArtifact {
                        name: entry.file_name().to_string_lossy().to_string(),
                        size_human: format_bytes(meta.len()),
                    });
                }
            }
        }
    }
    items.sort_by(|a, b| a.name.cmp(&b.name));
    items
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VmState {
    Running,
    Stopped,
    NotCreated,
}

#[derive(Debug, Clone)]
pub struct VmStatusCard {
    pub slug: &'static str,
    pub display_name: &'static str,
    pub role: &'static str,
    pub state: VmState,
}

#[derive(Debug, Clone)]
pub struct DiskMountInfo {
    pub mount: String,
    pub fs: String,
    pub free_gb: f64,
    pub total_gb: f64,
}

#[derive(Debug, Clone, Default)]
pub struct EnvironmentSnapshot {
    pub vms: Vec<VmStatusCard>,
    pub boxes: Vec<String>,
    pub disks: Vec<DiskMountInfo>,
}

pub fn probe_environment_snapshot() -> EnvironmentSnapshot {
    let registered = run_vbox_list("vms");
    let running = run_vbox_list("runningvms");

    let specs = [
        (
            "forge-linux",
            "FORGE-LINUX",
            "Debian 12 • Rust / Go / Python / C++",
        ),
        (
            "forge-windows",
            "FORGE-WINDOWS",
            "Windows Server Core • MSVC / WiX / Tauri",
        ),
        (
            "forge-runner",
            "FORGE-RUNNER",
            "Debian 12 • Docker & CI/CD Runner",
        ),
    ];

    let mut vms = Vec::with_capacity(specs.len());
    for (slug, vbox_name, role) in specs {
        let is_running = running
            .iter()
            .any(|l| l.contains(slug) || l.contains(vbox_name));
        let is_reg = registered
            .iter()
            .any(|l| l.contains(slug) || l.contains(vbox_name));
        let state = if is_running {
            VmState::Running
        } else if is_reg {
            VmState::Stopped
        } else {
            VmState::NotCreated
        };
        vms.push(VmStatusCard {
            slug,
            display_name: vbox_name,
            role,
            state,
        });
    }

    let boxes = probe_vagrant_boxes();
    let disks = probe_local_disks();

    EnvironmentSnapshot { vms, boxes, disks }
}

fn run_vbox_list(sub: &str) -> Vec<String> {
    let out = if cfg!(unix) {
        Command::new("timeout")
            .args(["2", "VBoxManage", "list", sub])
            .output()
    } else {
        Command::new("VBoxManage").args(["list", sub]).output()
    };
    if let Ok(o) = out {
        if o.status.success() {
            return String::from_utf8_lossy(&o.stdout)
                .lines()
                .map(|s| s.to_string())
                .collect();
        }
    }
    Vec::new()
}

fn probe_vagrant_boxes() -> Vec<String> {
    let out = if cfg!(unix) {
        Command::new("timeout")
            .args(["3", "vagrant", "box", "list"])
            .output()
    } else {
        Command::new("vagrant").args(["box", "list"]).output()
    };
    if let Ok(o) = out {
        if o.status.success() {
            return String::from_utf8_lossy(&o.stdout)
                .lines()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
        }
    }
    Vec::new()
}

fn probe_local_disks() -> Vec<DiskMountInfo> {
    let raw_disks = Disks::new_with_refreshed_list();
    let mut out = Vec::new();
    let mut seen = Vec::new();
    for d in raw_disks.list() {
        let mount = d.mount_point().to_string_lossy().to_string();
        let fs = String::from_utf8_lossy(d.file_system().as_encoded_bytes()).to_string();
        if mount.starts_with("/sys")
            || mount.starts_with("/proc")
            || mount.starts_with("/dev")
            || (mount.starts_with("/run") && !mount.starts_with("/run/media"))
            || mount.starts_with("/boot")
            || fs == "tmpfs"
            || fs == "efivarfs"
        {
            continue;
        }
        if seen.contains(&mount) || d.total_space() == 0 {
            continue;
        }
        seen.push(mount.clone());
        out.push(DiskMountInfo {
            mount,
            fs,
            free_gb: (d.available_space() as f64) / (1024.0 * 1024.0 * 1024.0),
            total_gb: (d.total_space() as f64) / (1024.0 * 1024.0 * 1024.0),
        });
    }
    out
}

pub enum TaskEvent {
    Line(String),
    Finished(bool),
}

/// Validates external CLI arguments against control characters and flag injection (`security.md`).
pub fn is_safe_path_arg(arg: &str) -> bool {
    !arg.is_empty()
        && !arg.contains('\0')
        && !arg.contains('\n')
        && !arg.contains('\r')
        && !arg.starts_with('-')
}

pub fn find_cli_binary() -> Option<PathBuf> {
    let bin_name = format!("dev-forge-cli{}", std::env::consts::EXE_SUFFIX);
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let cand = dir.join(&bin_name);
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        for prof in ["release", "debug"] {
            let cand = cwd.join("target").join(prof).join(&bin_name);
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let cand = dir.join(&bin_name);
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    None
}

pub struct RunningTask {
    pub label: String,
    pub rx: Receiver<TaskEvent>,
    child: Arc<Mutex<Option<Child>>>,
}

impl RunningTask {
    pub fn spawn(
        label: String,
        args: Vec<String>,
        ctx: eframe::egui::Context,
    ) -> Result<Self, String> {
        let cli_bin = find_cli_binary().ok_or_else(|| {
            "No se encontró el binario 'dev-forge-cli' junto a la GUI ni en el PATH.".to_string()
        })?;

        let mut cmd = Command::new(&cli_bin);
        cmd.args(&args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Error al lanzar {}: {}", cli_bin.display(), e))?;

        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let shared_child = Arc::new(Mutex::new(Some(child)));
        let (tx, rx) = mpsc::channel();

        if let Some(out) = stdout {
            let tx_out = tx.clone();
            let ctx_out = ctx.clone();
            std::thread::spawn(move || {
                let reader = BufReader::new(out);
                for line in reader.lines().map_while(Result::ok) {
                    let _ = tx_out.send(TaskEvent::Line(line));
                    ctx_out.request_repaint();
                }
            });
        }

        if let Some(err) = stderr {
            let tx_err = tx.clone();
            let ctx_err = ctx.clone();
            std::thread::spawn(move || {
                let reader = BufReader::new(err);
                for line in reader.lines().map_while(Result::ok) {
                    let _ = tx_err.send(TaskEvent::Line(line));
                    ctx_err.request_repaint();
                }
            });
        }

        let wait_child = Arc::clone(&shared_child);
        std::thread::spawn(move || {
            let ok = loop {
                let maybe_status = {
                    let mut guard = wait_child.lock().unwrap();
                    if let Some(ref mut c) = *guard {
                        c.try_wait().ok().flatten()
                    } else {
                        break false;
                    }
                };
                if let Some(status) = maybe_status {
                    break status.success();
                }
                std::thread::sleep(std::time::Duration::from_millis(80));
            };
            let _ = tx.send(TaskEvent::Finished(ok));
            ctx.request_repaint();
        });

        Ok(Self {
            label,
            rx,
            child: shared_child,
        })
    }

    pub fn cancel(&self) {
        if let Ok(mut guard) = self.child.lock() {
            if let Some(mut c) = guard.take() {
                let _ = c.kill();
                let _ = c.wait();
            }
        }
    }
}

pub fn open_in_file_manager(dir: &Path) {
    let s = dir.to_string_lossy().to_string();
    if !is_safe_path_arg(&s) {
        return;
    }
    #[cfg(target_os = "linux")]
    let _ = Command::new("xdg-open").arg("--").arg(dir).spawn();
    #[cfg(target_os = "macos")]
    let _ = Command::new("open").arg("--").arg(dir).spawn();
    #[cfg(target_os = "windows")]
    let _ = Command::new("explorer.exe").arg(dir).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_bounded_log_fifo_cap() {
        let mut log = BoundedLog::new();
        for i in 0..650 {
            log.push(format!("\x1b[1;36m[line {i}]\x1b[0m message"));
        }
        assert_eq!(log.len(), MAX_LOG_LINES);
        let first = log.iter().next().unwrap();
        assert_eq!(first, "[line 150] message");
    }

    #[test]
    fn test_safe_path_validation() {
        assert!(is_safe_path_arg("/home/user/project"));
        assert!(!is_safe_path_arg("--malicious-flag"));
        assert!(!is_safe_path_arg("bad\npath"));
        assert!(!is_safe_path_arg(""));
    }
}
