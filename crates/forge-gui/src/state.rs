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

pub const MAX_LOG_LINES: usize = 2000;

/// Bounded FIFO ring buffer guaranteeing O(1) push and maximum 2,000 lines in memory,
/// while persisting every line in full to `~/.dev-forge/logs/`.
#[derive(Debug, Default)]
pub struct BoundedLog {
    lines: VecDeque<String>,
    log_file_path: Option<PathBuf>,
    log_file: Option<std::fs::File>,
}

impl BoundedLog {
    pub fn new() -> Self {
        let (log_file_path, log_file) = Self::init_log_file();
        Self {
            lines: VecDeque::with_capacity(MAX_LOG_LINES),
            log_file_path,
            log_file,
        }
    }

    fn init_log_file() -> (Option<PathBuf>, Option<std::fs::File>) {
        let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
            return (None, None);
        };
        let logs_dir = home.join(".dev-forge").join("logs");
        if std::fs::create_dir_all(&logs_dir).is_err() {
            return (None, None);
        }
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let path = logs_dir.join(format!("gui-{ts}.log"));
        let file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .ok();
        (Some(path), file)
    }

    pub fn log_file_path(&self) -> Option<&PathBuf> {
        self.log_file_path.as_ref()
    }

    pub fn push(&mut self, raw: impl Into<String>) {
        use std::io::Write;
        let clean = strip_ansi(&raw.into());
        if let Some(ref mut file) = self.log_file {
            let _ = writeln!(file, "{clean}");
        }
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

fn default_ide_profile() -> String {
    "full".to_string()
}

pub const IDE_PROFILES: [&str; 5] = ["full", "rust", "python", "cpp", "web"];

/// Builds the exact argument list accepted by `dev-forge-cli ide`.
pub fn build_ide_args(
    vm: &str,
    profile: &str,
    project_path: &Path,
    no_launch: bool,
) -> Vec<String> {
    let mut args = vec![
        "ide".to_string(),
        vm.to_string(),
        "--profile".to_string(),
        profile.to_string(),
        "--project".to_string(),
        project_path.to_string_lossy().to_string(),
    ];
    if no_launch {
        args.push("--no-launch".to_string());
    }
    args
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
    #[serde(default = "default_ide_profile")]
    pub ide_profile: String,
    #[serde(default)]
    pub ide_no_launch: bool,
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
            ide_profile: default_ide_profile(),
            ide_no_launch: false,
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

pub fn discover_box_directories() -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut push_unique = |p: PathBuf| {
        if p.is_dir() && !found.contains(&p) {
            found.push(p);
        }
    };

    #[cfg(target_os = "linux")]
    {
        let mut media_roots = Vec::new();
        if let Some(user_dirs) = directories::UserDirs::new() {
            if let Some(username) = user_dirs.home_dir().file_name() {
                media_roots.push(Path::new("/run/media").join(username));
                media_roots.push(Path::new("/media").join(username));
            }
        }
        media_roots.push(PathBuf::from("/mnt"));
        media_roots.push(PathBuf::from("/media"));

        for root in media_roots {
            if let Ok(entries) = std::fs::read_dir(&root) {
                for entry in entries.flatten() {
                    let mount = entry.path();
                    if !mount.is_dir() {
                        continue;
                    }
                    for sub in ["DEV-FORGE.box", "dev-forge.box", "vagrant-boxes", "boxes"] {
                        let cand = mount.join(sub);
                        if cand.is_dir() {
                            push_unique(cand);
                        }
                    }
                }
            }
        }
    }

    let default_local = get_user_config_dir().join("boxes");
    if default_local.is_dir() {
        push_unique(default_local);
    }

    found.sort_by_key(|d| std::cmp::Reverse(has_any_box_file(d)));
    found
}

pub fn has_any_box_file(dir: &Path) -> bool {
    std::fs::read_dir(dir)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .any(|e| {
            e.path()
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("box"))
        })
}

fn detect_default_box_dir() -> String {
    if let Some(first) = discover_box_directories().into_iter().next() {
        return first.to_string_lossy().to_string();
    }
    get_user_config_dir()
        .join("boxes")
        .to_string_lossy()
        .to_string()
}

/// Safely loads `[gui]` preferences from `~/.dev-forge/config.toml`, auto-selecting a mounted
/// `.box` folder if the saved path does not currently contain `.box` files.
pub fn load_preferences() -> GuiPreferences {
    let path = get_toml_path();
    if let Ok(content) = std::fs::read_to_string(&path) {
        if let Ok(table) = content.parse::<toml::Table>() {
            if let Some(gui_val) = table.get("gui") {
                if let Ok(mut prefs) = gui_val.clone().try_into::<GuiPreferences>() {
                    let configured = Path::new(&prefs.box_out_dir);
                    if !has_any_box_file(configured) {
                        if let Some(best) = discover_box_directories()
                            .into_iter()
                            .find(|d| has_any_box_file(d))
                        {
                            prefs.box_out_dir = best.to_string_lossy().to_string();
                        }
                    }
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
    pub gui_targets: Vec<String>,
    pub artifacts: Vec<DistArtifact>,
}

impl DetectedProject {
    pub fn inspect(path: &Path) -> Self {
        let name = path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "project".to_string());

        let gui_targets = detect_multi_gui_targets(path);
        let has_tauri = path.join("src-tauri").is_dir() || path.join("tauri.conf.json").is_file();
        let has_cargo = path.join("Cargo.toml").is_file();
        let has_pyproject = path.join("pyproject.toml").is_file();
        let has_go = path.join("go.mod").is_file();
        let has_cmake = path.join("CMakeLists.txt").is_file();
        let has_pkg_json = path.join("package.json").is_file();

        let has_egui = has_cargo && !has_tauri && detect_rust_egui_stack(path);

        let stack = if !gui_targets.is_empty() {
            if path.join("dev-forge.toml").is_file() {
                "Rust Multi-GUI (dev-forge.toml)".to_string()
            } else {
                "Rust Multi-GUI".to_string()
            }
        } else if has_cargo && has_tauri {
            "Rust + Tauri (Desktop GUI)".to_string()
        } else if has_egui {
            "Rust + egui/eframe (Desktop GUI)".to_string()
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
            gui_targets,
            artifacts,
        }
    }
}

fn detect_multi_gui_targets(path: &Path) -> Vec<String> {
    let manifest_path = path.join("dev-forge.toml");
    if manifest_path.is_file() {
        if let Ok(content) = std::fs::read_to_string(&manifest_path) {
            if let Ok(val) = toml::from_str::<toml::Value>(&content) {
                if let Some(gui_tbl) = val
                    .get("targets")
                    .and_then(|t| t.get("gui"))
                    .and_then(|g| g.as_table())
                {
                    let mut keys: Vec<String> = gui_tbl.keys().cloned().collect();
                    let priority = |k: &str| match k {
                        "tauri" => 0,
                        "egui" => 1,
                        "slint" => 2,
                        _ => 3,
                    };
                    keys.sort_by(|a, b| priority(a).cmp(&priority(b)).then_with(|| a.cmp(b)));
                    if !keys.is_empty() {
                        return keys;
                    }
                }
            }
        }
    }

    if !path.join("Cargo.toml").is_file() {
        return Vec::new();
    }
    let has_tauri = path.join("src-tauri/Cargo.toml").is_file();
    let has_egui = path.join("src-egui/Cargo.toml").is_file();
    let has_slint = path.join("src-slint/Cargo.toml").is_file();
    let count = usize::from(has_tauri) + usize::from(has_egui) + usize::from(has_slint);
    if count < 2 && !has_slint {
        return Vec::new();
    }
    let mut keys = Vec::new();
    if has_tauri {
        keys.push("tauri".to_string());
    }
    if has_egui {
        keys.push("egui".to_string());
    }
    if has_slint {
        keys.push("slint".to_string());
    }
    keys
}

fn detect_rust_egui_stack(path: &Path) -> bool {
    let check_manifest = |manifest: &Path| -> bool {
        let Ok(content) = std::fs::read_to_string(manifest) else {
            return false;
        };
        let Ok(val) = toml::from_str::<toml::Value>(&content) else {
            return false;
        };
        if let Some(deps) = val.get("dependencies").and_then(|v| v.as_table()) {
            if deps.contains_key("eframe") || deps.contains_key("egui") {
                return true;
            }
        }
        false
    };

    let root_manifest = path.join("Cargo.toml");
    if check_manifest(&root_manifest) {
        return true;
    }

    let Ok(content) = std::fs::read_to_string(&root_manifest) else {
        return false;
    };
    let Ok(val) = toml::from_str::<toml::Value>(&content) else {
        return false;
    };
    let Some(members) = val
        .get("workspace")
        .and_then(|w| w.get("members"))
        .and_then(|m| m.as_array())
    else {
        return false;
    };

    for m in members.iter().filter_map(|v| v.as_str()) {
        if let Some(prefix) = m.strip_suffix("/*") {
            if let Ok(entries) = std::fs::read_dir(path.join(prefix)) {
                for entry in entries.flatten() {
                    if check_manifest(&entry.path().join("Cargo.toml")) {
                        return true;
                    }
                }
            }
        } else if check_manifest(&path.join(m).join("Cargo.toml")) {
            return true;
        }
    }
    false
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
pub struct LocalBoxArchive {
    pub file_name: String,
    pub full_path: PathBuf,
    pub size_human: String,
    pub has_sha256: bool,
    pub inferred_machine: Option<String>,
}

pub fn scan_box_archives(dir: &Path) -> Vec<LocalBoxArchive> {
    let mut items = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return items;
    };

    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let is_box = p
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("box"));
        if !is_box {
            continue;
        }
        let file_name = entry.file_name().to_string_lossy().to_string();
        let size_human = entry
            .metadata()
            .map(|m| format_bytes(m.len()))
            .unwrap_or_else(|_| "0 B".to_string());
        let sha_path = PathBuf::from(format!("{}.sha256", p.display()));
        let has_sha256 = sha_path.is_file();
        let lower = file_name.to_lowercase();
        let inferred_machine = if lower.contains("linux") {
            Some("forge-linux".to_string())
        } else if lower.contains("windows") {
            Some("forge-windows".to_string())
        } else if lower.contains("runner") {
            Some("forge-runner".to_string())
        } else {
            None
        };

        items.push(LocalBoxArchive {
            file_name,
            full_path: p,
            size_human,
            has_sha256,
            inferred_machine,
        });
    }
    items.sort_by(|a, b| a.file_name.cmp(&b.file_name));
    items
}

#[derive(Debug, Clone)]
pub struct DiskMountInfo {
    pub mount: String,
    pub fs: String,
    pub free_gb: f64,
    pub total_gb: f64,
    pub is_network: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VmResourceSpec {
    pub cpus: usize,
    pub ram_mb: u64,
}

#[derive(Debug, Clone)]
pub struct HostHardwareLimits {
    pub physical_cores: usize,
    pub logical_cores: usize,
    pub total_ram_gb: u64,
    pub rec_cpus: usize,
    pub rec_ram_mb: u64,
    pub max_ram_mb: u64,
}

impl Default for HostHardwareLimits {
    fn default() -> Self {
        Self {
            physical_cores: 4,
            logical_cores: 8,
            total_ram_gb: 16,
            rec_cpus: 2,
            rec_ram_mb: 4096,
            max_ram_mb: 12288,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VmResourceConfig {
    pub linux: VmResourceSpec,
    pub windows: VmResourceSpec,
    pub runner: VmResourceSpec,
}

impl VmResourceConfig {
    pub fn from_recommended(limits: &HostHardwareLimits) -> Self {
        let rec = VmResourceSpec {
            cpus: limits.rec_cpus,
            ram_mb: limits.rec_ram_mb,
        };
        Self {
            linux: rec,
            windows: rec,
            runner: rec,
        }
    }

    pub fn get(&self, slug: &str) -> VmResourceSpec {
        match slug {
            "forge-linux" => self.linux,
            "forge-windows" => self.windows,
            "forge-runner" => self.runner,
            _ => self.linux,
        }
    }

    pub fn get_mut(&mut self, slug: &str) -> Option<&mut VmResourceSpec> {
        match slug {
            "forge-linux" => Some(&mut self.linux),
            "forge-windows" => Some(&mut self.windows),
            "forge-runner" => Some(&mut self.runner),
            _ => None,
        }
    }
}

pub fn probe_host_hardware_limits() -> HostHardwareLimits {
    let mut sys = sysinfo::System::new();
    sys.refresh_cpu_all();
    sys.refresh_memory();

    let physical_cores = sys.physical_core_count().unwrap_or(2).max(1);
    let logical_cores = sys.cpus().len().max(physical_cores);
    let total_ram_gb = ((sys.total_memory() as f64) / (1024.0 * 1024.0 * 1024.0))
        .round()
        .max(4.0) as u64;

    let rec_cpus = std::cmp::max(2, physical_cores / 2).min(logical_cores);
    let rec_ram_mb = match total_ram_gb {
        0..=8 => 3072,
        9..=20 => 4096,
        21..=40 => 8192,
        41..=80 => 16384,
        _ => ((total_ram_gb * 1024) / 3 / 512) * 512,
    };
    let max_ram_mb = (((total_ram_gb * 1024) * 3 / 4) / 512 * 512).max(2048);

    HostHardwareLimits {
        physical_cores,
        logical_cores,
        total_ram_gb,
        rec_cpus,
        rec_ram_mb,
        max_ram_mb,
    }
}

pub fn load_vm_resource_config(limits: &HostHardwareLimits) -> VmResourceConfig {
    let mut cfg = VmResourceConfig::from_recommended(limits);
    let toml_path = get_toml_path();
    if let Ok(content) = std::fs::read_to_string(&toml_path) {
        if let Ok(table) = content.parse::<toml::Table>() {
            let get_usize = |k: &str| {
                table
                    .get(k)
                    .and_then(|v| v.as_integer())
                    .map(|n| n.max(1) as usize)
            };
            let get_u64 = |k: &str| {
                table
                    .get(k)
                    .and_then(|v| v.as_integer())
                    .map(|n| n.max(1024) as u64)
            };

            if let Some(c) = get_usize("linux_cpus") {
                cfg.linux.cpus = c;
            }
            if let Some(m) = get_u64("linux_mem_mb") {
                cfg.linux.ram_mb = m;
            }
            if let Some(c) = get_usize("windows_cpus") {
                cfg.windows.cpus = c;
            }
            if let Some(m) = get_u64("windows_mem_mb") {
                cfg.windows.ram_mb = m;
            }
            if let Some(c) = get_usize("runner_cpus") {
                cfg.runner.cpus = c;
            }
            if let Some(m) = get_u64("runner_mem_mb") {
                cfg.runner.ram_mb = m;
            }
            return cfg;
        }
    }

    let env_path = get_user_config_dir().join("forge-host.env");
    if let Ok(content) = std::fs::read_to_string(&env_path) {
        for line in content.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                let v = v.trim().trim_matches('"').trim_matches('\'');
                match k.trim() {
                    "FORGE_LINUX_CPUS" => {
                        if let Ok(n) = v.parse::<usize>() {
                            cfg.linux.cpus = n.max(1);
                        }
                    }
                    "FORGE_LINUX_MEM" => {
                        if let Ok(n) = v.parse::<u64>() {
                            cfg.linux.ram_mb = n.max(1024);
                        }
                    }
                    "FORGE_WIN_CPUS" => {
                        if let Ok(n) = v.parse::<usize>() {
                            cfg.windows.cpus = n.max(1);
                        }
                    }
                    "FORGE_WIN_MEM" => {
                        if let Ok(n) = v.parse::<u64>() {
                            cfg.windows.ram_mb = n.max(1024);
                        }
                    }
                    "FORGE_RUNNER_CPUS" => {
                        if let Ok(n) = v.parse::<usize>() {
                            cfg.runner.cpus = n.max(1);
                        }
                    }
                    "FORGE_RUNNER_MEM" => {
                        if let Ok(n) = v.parse::<u64>() {
                            cfg.runner.ram_mb = n.max(1024);
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    cfg
}

#[derive(Debug, Clone, Default)]
pub struct EnvironmentSnapshot {
    pub vms: Vec<VmStatusCard>,
    pub boxes: Vec<String>,
    pub detected_box_dirs: Vec<PathBuf>,
    pub disks: Vec<DiskMountInfo>,
    pub host_limits: HostHardwareLimits,
    pub vm_resources: Option<VmResourceConfig>,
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
    let detected_box_dirs = discover_box_directories();
    let disks = probe_local_disks();
    let host_limits = probe_host_hardware_limits();
    let vm_resources = Some(load_vm_resource_config(&host_limits));

    EnvironmentSnapshot {
        vms,
        boxes,
        detected_box_dirs,
        disks,
        host_limits,
        vm_resources,
    }
}

#[cfg(windows)]
fn hide_console_window(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn hide_console_window(_cmd: &mut Command) {}

fn find_vboxmanage_binary() -> PathBuf {
    #[cfg(windows)]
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
        for fixed in [
            r"C:\Program Files\Oracle\VirtualBox\VBoxManage.exe",
            r"C:\Program Files (x86)\Oracle\VirtualBox\VBoxManage.exe",
        ] {
            let cand = PathBuf::from(fixed);
            if cand.is_file() {
                return cand;
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        let mac = PathBuf::from("/Applications/VirtualBox.app/Contents/MacOS/VBoxManage");
        if mac.is_file() {
            return mac;
        }
    }
    PathBuf::from("VBoxManage")
}

fn run_vbox_list(sub: &str) -> Vec<String> {
    let vbox = find_vboxmanage_binary();
    let mut cmd = if cfg!(unix) {
        let mut c = Command::new("timeout");
        c.args(["2", "VBoxManage", "list", sub]);
        c
    } else {
        let mut c = Command::new(&vbox);
        c.args(["list", sub]);
        c
    };
    hide_console_window(&mut cmd);
    let out = cmd.output();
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
    let mut results = Vec::new();
    let mut cmd = if cfg!(unix) {
        let mut c = Command::new("timeout");
        c.args(["3", "vagrant", "box", "list"]);
        c
    } else {
        let mut c = Command::new("vagrant");
        c.args(["box", "list"]);
        c
    };
    hide_console_window(&mut cmd);
    let out = cmd.output();
    if let Ok(o) = out {
        if o.status.success() {
            for line in String::from_utf8_lossy(&o.stdout).lines() {
                let t = line.trim();
                if !t.is_empty() && !t.contains("There are no installed boxes") {
                    results.push(t.to_string());
                }
            }
        }
    }

    let mut box_homes = Vec::new();
    if let Ok(vh) = std::env::var("VAGRANT_HOME") {
        box_homes.push(PathBuf::from(vh).join("boxes"));
    }
    if let Some(ud) = directories::UserDirs::new() {
        box_homes.push(ud.home_dir().join(".vagrant.d").join("boxes"));
    }
    box_homes.push(PathBuf::from("/mnt/data/vagrant/boxes"));

    for bh in box_homes {
        if let Ok(rd) = std::fs::read_dir(&bh) {
            for entry in rd.flatten() {
                if entry.path().is_dir() {
                    let slug = entry
                        .file_name()
                        .to_string_lossy()
                        .replace("-VAGRANTSLASH-", "/");
                    if !slug.starts_with('.') && !results.iter().any(|r| r.starts_with(&slug)) {
                        results.push(format!("{slug} ({})", bh.display()));
                    }
                }
            }
        }
    }
    results.sort();
    results
}

fn probe_local_disks() -> Vec<DiskMountInfo> {
    let raw_disks = Disks::new_with_refreshed_list();
    let mut out = Vec::new();
    let mut seen = Vec::new();
    let net_fs = [
        "cifs",
        "smbfs",
        "nfs",
        "nfs4",
        "sshfs",
        "fuse.sshfs",
        "davfs",
    ];
    for d in raw_disks.list() {
        let mount = d.mount_point().to_string_lossy().to_string();
        let fs = String::from_utf8_lossy(d.file_system().as_encoded_bytes()).to_string();
        let fs_lower = fs.to_lowercase();
        if mount.starts_with("/sys")
            || mount.starts_with("/proc")
            || mount.starts_with("/dev")
            || (mount.starts_with("/run") && !mount.starts_with("/run/media"))
            || mount.starts_with("/boot")
            || fs_lower == "tmpfs"
            || fs_lower == "efivarfs"
        {
            continue;
        }
        if seen.contains(&mount) || d.total_space() == 0 {
            continue;
        }
        seen.push(mount.clone());
        let is_network = net_fs.iter().any(|n| fs_lower.contains(n));
        out.push(DiskMountInfo {
            mount,
            fs,
            free_gb: (d.available_space() as f64) / (1024.0 * 1024.0 * 1024.0),
            total_gb: (d.total_space() as f64) / (1024.0 * 1024.0 * 1024.0),
            is_network,
        });
    }
    out.sort_by(|a, b| {
        a.is_network.cmp(&b.is_network).then_with(|| {
            b.free_gb
                .partial_cmp(&a.free_gb)
                .unwrap_or(std::cmp::Ordering::Equal)
        })
    });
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
        lang_code: &str,
        ctx: eframe::egui::Context,
    ) -> Result<Self, String> {
        let cli_bin = find_cli_binary().ok_or_else(|| {
            "Could not find 'dev-forge-cli' binary next to the GUI or in PATH.".to_string()
        })?;

        let mut cmd = Command::new(&cli_bin);
        hide_console_window(&mut cmd);
        cmd.args(&args)
            .env("DEV_FORGE_LANG", lang_code)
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
        for i in 0..(MAX_LOG_LINES + 150) {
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

    #[test]
    fn test_scan_box_archives_with_spaces_and_sha256() {
        let tmp = std::env::temp_dir().join("dev_forge_gui_box_scan_test");
        let _ = std::fs::remove_dir_all(&tmp);
        let dir_with_space = tmp.join("WD Elements AE").join("DEV-FORGE.box");
        std::fs::create_dir_all(&dir_with_space).unwrap();
        std::fs::write(
            dir_with_space.join("dev-forge-forge-linux-v1.0.0.box"),
            b"dummybox",
        )
        .unwrap();
        std::fs::write(
            dir_with_space.join("dev-forge-forge-linux-v1.0.0.box.sha256"),
            b"abc123",
        )
        .unwrap();
        std::fs::write(
            dir_with_space.join("dev-forge-forge-windows-v1.0.0.box"),
            b"dummywin",
        )
        .unwrap();

        let archives = scan_box_archives(&dir_with_space);
        assert_eq!(archives.len(), 2);
        assert_eq!(archives[0].file_name, "dev-forge-forge-linux-v1.0.0.box");
        assert!(archives[0].has_sha256);
        assert_eq!(archives[0].inferred_machine.as_deref(), Some("forge-linux"));
        assert_eq!(archives[1].file_name, "dev-forge-forge-windows-v1.0.0.box");
        assert!(!archives[1].has_sha256);
        assert_eq!(
            archives[1].inferred_machine.as_deref(),
            Some("forge-windows")
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_build_ide_args_with_and_without_no_launch() {
        let proj = Path::new("/workspace/demo");
        let args = build_ide_args("forge-linux", "rust", proj, false);
        assert_eq!(
            args,
            vec![
                "ide",
                "forge-linux",
                "--profile",
                "rust",
                "--project",
                "/workspace/demo"
            ]
        );

        let args_no_launch = build_ide_args("forge-linux", "full", proj, true);
        assert_eq!(
            args_no_launch,
            vec![
                "ide",
                "forge-linux",
                "--profile",
                "full",
                "--project",
                "/workspace/demo",
                "--no-launch"
            ]
        );
    }
}
