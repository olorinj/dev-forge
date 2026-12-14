use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PythonManager {
    Uv,
    Poetry,
    Pipenv,
    Pip,
}

impl std::fmt::Display for PythonManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Uv => write!(f, "uv"),
            Self::Poetry => write!(f, "poetry"),
            Self::Pipenv => write!(f, "pipenv"),
            Self::Pip => write!(f, "pip / requirements.txt"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PythonDetails {
    pub manager: PythonManager,
    pub is_multipython: bool,
    pub matrix_tool: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EguiProjectDetails {
    pub gui_package: Option<String>,
    pub gui_bin: String,
    pub cli_package: Option<String>,
    pub cli_bin: Option<String>,
    pub is_workspace: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectType {
    RustTauri,
    RustEgui(EguiProjectDetails),
    Rust,
    Python(PythonDetails),
    Java,
    Go,
    Node,
    CCpp,
    Generic,
}

impl std::fmt::Display for ProjectType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::RustTauri => write!(f, "Rust + Tauri (Desktop GUI)"),
            Self::RustEgui(d) => {
                if d.is_workspace {
                    write!(
                        f,
                        "Rust + egui/eframe (Workspace Desktop GUI: {})",
                        d.gui_bin
                    )
                } else {
                    write!(f, "Rust + egui/eframe (Desktop GUI)")
                }
            }
            Self::Rust => write!(f, "Rust (Cargo)"),
            Self::Python(details) => {
                if details.is_multipython {
                    write!(
                        f,
                        "Python (Manager: {}, Multi-Python: {})",
                        details.manager,
                        details.matrix_tool.as_deref().unwrap_or("matrix")
                    )
                } else {
                    write!(f, "Python (Manager: {})", details.manager)
                }
            }
            Self::Java => write!(f, "Java (Gradle / Maven)"),
            Self::Go => write!(f, "Go"),
            Self::Node => write!(f, "Node.js (JavaScript / TypeScript)"),
            Self::CCpp => write!(f, "C / C++ (CMake / Makefile)"),
            Self::Generic => write!(f, "Generic"),
        }
    }
}

pub fn detect_project_type(path: &Path) -> ProjectType {
    // 1. Rust / Tauri / egui
    if path.join("Cargo.toml").is_file() {
        if path.join("src-tauri").is_dir()
            || path.join("src-tauri/tauri.conf.json").is_file()
            || path.join("tauri.conf.json").is_file()
        {
            return ProjectType::RustTauri;
        }
        if let Some(egui_details) = detect_rust_egui(path) {
            return ProjectType::RustEgui(egui_details);
        }
        return ProjectType::Rust;
    }

    // 2. Java (Gradle / Maven)
    if path.join("build.gradle").is_file()
        || path.join("build.gradle.kts").is_file()
        || path.join("gradlew").is_file()
        || path.join("pom.xml").is_file()
    {
        return ProjectType::Java;
    }

    // 3. Python (with uv, poetry, pipenv, requirements, multi-python matrix detection)
    if is_python_project(path) {
        return ProjectType::Python(detect_python_details(path));
    }

    // 4. Go
    if path.join("go.mod").is_file() {
        return ProjectType::Go;
    }

    // 5. Node.js
    if path.join("package.json").is_file() {
        return ProjectType::Node;
    }

    // 6. C / C++
    if path.join("CMakeLists.txt").is_file() || path.join("Makefile").is_file() {
        return ProjectType::CCpp;
    }

    ProjectType::Generic
}

fn has_egui_dep(val: &toml::Value) -> bool {
    let check_table = |tbl: &toml::map::Map<String, toml::Value>| -> bool {
        tbl.contains_key("eframe") || tbl.contains_key("egui")
    };
    if let Some(deps) = val.get("dependencies").and_then(|v| v.as_table()) {
        if check_table(deps) {
            return true;
        }
    }
    if let Some(targets) = val.get("target").and_then(|v| v.as_table()) {
        for t in targets.values() {
            if let Some(deps) = t.get("dependencies").and_then(|v| v.as_table()) {
                if check_table(deps) {
                    return true;
                }
            }
        }
    }
    false
}

fn extract_crate_pkg_and_bin(crate_dir: &Path, val: &toml::Value) -> Option<(String, String)> {
    let pkg_name = val
        .get("package")
        .and_then(|p| p.get("name"))
        .and_then(|n| n.as_str())?
        .to_string();

    if let Some(bins) = val.get("bin").and_then(|b| b.as_array()) {
        if let Some(bin_name) = bins
            .first()
            .and_then(|b| b.get("name"))
            .and_then(|n| n.as_str())
        {
            return Some((pkg_name, bin_name.to_string()));
        }
    }

    if crate_dir.join("src/main.rs").is_file() {
        return Some((pkg_name.clone(), pkg_name));
    }

    Some((pkg_name.clone(), pkg_name))
}

fn expand_workspace_members(root: &Path, val: &toml::Value) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let Some(members) = val
        .get("workspace")
        .and_then(|w| w.get("members"))
        .and_then(|m| m.as_array())
    else {
        return dirs;
    };

    for m in members.iter().filter_map(|v| v.as_str()) {
        if let Some(prefix) = m.strip_suffix("/*") {
            let base = root.join(prefix);
            if let Ok(entries) = std::fs::read_dir(&base) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.is_dir() && p.join("Cargo.toml").is_file() {
                        dirs.push(p);
                    }
                }
            }
        } else {
            let p = root.join(m);
            if p.is_dir() && p.join("Cargo.toml").is_file() {
                dirs.push(p);
            }
        }
    }
    dirs.sort();
    dirs
}

pub fn detect_rust_egui(path: &Path) -> Option<EguiProjectDetails> {
    let root_toml_str = std::fs::read_to_string(path.join("Cargo.toml")).ok()?;
    let root_val: toml::Value = toml::from_str(&root_toml_str).ok()?;

    // 1. Single-crate egui/eframe project
    if has_egui_dep(&root_val) {
        let (pkg, bin) = extract_crate_pkg_and_bin(path, &root_val)
            .unwrap_or_else(|| (extract_project_name(path), extract_project_name(path)));
        return Some(EguiProjectDetails {
            gui_package: Some(pkg),
            gui_bin: bin,
            cli_package: None,
            cli_bin: None,
            is_workspace: false,
        });
    }

    // 2. Multi-crate Cargo workspace with an egui/eframe GUI member
    let members = expand_workspace_members(path, &root_val);
    if members.is_empty() {
        return None;
    }

    let mut gui_found: Option<(String, String)> = None;
    let mut cli_candidates: Vec<(String, String)> = Vec::new();

    for member_dir in members {
        let Ok(content) = std::fs::read_to_string(member_dir.join("Cargo.toml")) else {
            continue;
        };
        let Ok(val) = toml::from_str::<toml::Value>(&content) else {
            continue;
        };

        if has_egui_dep(&val) {
            if gui_found.is_none() {
                gui_found = extract_crate_pkg_and_bin(&member_dir, &val);
            }
        } else {
            let has_bin = val.get("bin").and_then(|b| b.as_array()).is_some()
                || member_dir.join("src/main.rs").is_file();
            if has_bin {
                if let Some(pair) = extract_crate_pkg_and_bin(&member_dir, &val) {
                    cli_candidates.push(pair);
                }
            }
        }
    }

    let (gui_pkg, gui_bin) = gui_found?;
    let chosen_cli = cli_candidates
        .iter()
        .find(|(pkg, bin)| pkg.ends_with("-cli") || bin.ends_with("-cli"))
        .or_else(|| cli_candidates.first())
        .cloned();

    Some(EguiProjectDetails {
        gui_package: Some(gui_pkg),
        gui_bin,
        cli_package: chosen_cli.as_ref().map(|(p, _)| p.clone()),
        cli_bin: chosen_cli.map(|(_, b)| b),
        is_workspace: true,
    })
}

fn is_python_project(path: &Path) -> bool {
    path.join("uv.lock").is_file()
        || path.join("poetry.lock").is_file()
        || path.join("Pipfile").is_file()
        || path.join("pyproject.toml").is_file()
        || path.join("requirements.txt").is_file()
        || path.join("setup.py").is_file()
        || path.join("tox.ini").is_file()
        || path.join("noxfile.py").is_file()
        || path.join("main.py").is_file()
}

fn detect_python_details(path: &Path) -> PythonDetails {
    // Multi-python matrix check
    let mut is_multipython = false;
    let mut matrix_tool: Option<String> = None;

    if path.join("tox.ini").is_file() {
        is_multipython = true;
        matrix_tool = Some("tox".to_string());
    } else if path.join("noxfile.py").is_file() {
        is_multipython = true;
        matrix_tool = Some("nox".to_string());
    } else if path.join(".python-version").is_file() {
        if let Ok(content) = std::fs::read_to_string(path.join(".python-version")) {
            let lines: Vec<&str> = content
                .lines()
                .map(|l| l.trim())
                .filter(|l| !l.is_empty())
                .collect();
            if lines.len() > 1 {
                is_multipython = true;
                matrix_tool = Some(format!("pyenv ({} versions)", lines.len()));
            }
        }
    }

    // Manager check
    let manager = if path.join("uv.lock").is_file() {
        PythonManager::Uv
    } else if path.join("poetry.lock").is_file() {
        PythonManager::Poetry
    } else if path.join("Pipfile").is_file() {
        PythonManager::Pipenv
    } else if path.join("pyproject.toml").is_file() {
        let content = std::fs::read_to_string(path.join("pyproject.toml")).unwrap_or_default();
        if content.contains("[tool.uv]") {
            PythonManager::Uv
        } else if content.contains("[tool.poetry]") {
            PythonManager::Poetry
        } else {
            PythonManager::Pip
        }
    } else {
        PythonManager::Pip
    };

    PythonDetails {
        manager,
        is_multipython,
        matrix_tool,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectVersionInfo {
    pub raw: String,
    pub display: String,
    pub wix: String,
    pub branch: String,
    pub commit: String,
}

pub fn extract_project_version(path: &Path) -> ProjectVersionInfo {
    let mut raw_version = None;

    // 1. Cargo.toml
    let cargo_path = path.join("Cargo.toml");
    if cargo_path.is_file() {
        if let Ok(content) = std::fs::read_to_string(&cargo_path) {
            let mut in_package = false;
            for line in content.lines() {
                let trimmed = line.trim();
                if trimmed.starts_with('[') && trimmed.ends_with(']') {
                    in_package = trimmed == "[package]";
                } else if in_package && trimmed.starts_with("version") {
                    if let Some(val) = extract_quoted_value(trimmed) {
                        raw_version = Some(val);
                        break;
                    }
                }
            }
        }
    }

    // 2. pyproject.toml
    if raw_version.is_none() {
        let pyproject_path = path.join("pyproject.toml");
        if pyproject_path.is_file() {
            if let Ok(content) = std::fs::read_to_string(&pyproject_path) {
                for line in content.lines() {
                    let trimmed = line.trim();
                    if trimmed.starts_with("version") {
                        if let Some(val) = extract_quoted_value(trimmed) {
                            raw_version = Some(val);
                            break;
                        }
                    }
                }
            }
        }
    }

    // 3. package.json
    if raw_version.is_none() {
        let pkg_path = path.join("package.json");
        if pkg_path.is_file() {
            if let Ok(content) = std::fs::read_to_string(&pkg_path) {
                for line in content.lines() {
                    if let Some(idx) = line.find("\"version\"") {
                        let rest = &line[idx + 9..];
                        if let Some(colon_idx) = rest.find(':') {
                            if let Some(val) = extract_quoted_value(&rest[colon_idx + 1..]) {
                                raw_version = Some(val);
                                break;
                            }
                        }
                    }
                }
            }
        }
    }

    // 4. CMakeLists.txt
    if raw_version.is_none() {
        let cmake_path = path.join("CMakeLists.txt");
        if cmake_path.is_file() {
            if let Ok(content) = std::fs::read_to_string(&cmake_path) {
                for line in content.lines() {
                    if line.contains("VERSION") && line.contains("project(") {
                        if let Some(idx) = line.find("VERSION") {
                            let rest = line[idx + 7..].trim_start();
                            let ver: String = rest
                                .chars()
                                .take_while(|c| c.is_ascii_digit() || *c == '.')
                                .collect();
                            if !ver.is_empty() {
                                raw_version = Some(ver);
                                break;
                            }
                        }
                    }
                }
            }
        }
    }

    let (branch, commit) = extract_git_info(path);

    let branch_clean = branch
        .trim_start_matches("feature/")
        .trim_start_matches("bugfix/")
        .trim_start_matches("release/")
        .trim_start_matches("hotfix/")
        .trim_start_matches('v');

    let detected_branch_ver = if !branch_clean.is_empty()
        && branch_clean
            .chars()
            .all(|c| c.is_ascii_digit() || c == '.' || c == '-' || c.is_ascii_alphabetic())
        && branch_clean.contains('.')
        && branch_clean
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_digit())
    {
        Some(branch_clean.to_string())
    } else {
        None
    };

    let raw = match (raw_version, detected_branch_ver) {
        (Some(file_ver), Some(branch_ver)) => {
            if file_ver == "0.1.0" {
                branch_ver
            } else {
                file_ver
            }
        }
        (Some(file_ver), None) => file_ver,
        (None, Some(branch_ver)) => branch_ver,
        (None, None) => "0.1.0".to_string(),
    };

    let safe_branch = branch.replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "-");
    let display = if !safe_branch.is_empty() && safe_branch != "HEAD" {
        format!("{}-{}", raw, safe_branch)
    } else {
        raw.clone()
    };

    let wix = sanitize_wix_version(&raw);

    ProjectVersionInfo {
        raw,
        display,
        wix,
        branch,
        commit,
    }
}

pub fn extract_project_name(path: &Path) -> String {
    // 1. Cargo.toml
    let cargo_path = path.join("Cargo.toml");
    if cargo_path.is_file() {
        if let Ok(content) = std::fs::read_to_string(&cargo_path) {
            let mut in_package = false;
            for line in content.lines() {
                let trimmed = line.trim();
                if trimmed.starts_with('[') && trimmed.ends_with(']') {
                    in_package = trimmed == "[package]";
                } else if in_package && trimmed.starts_with("name") {
                    if let Some(val) = extract_quoted_value(trimmed) {
                        return val;
                    }
                }
            }
        }
    }

    // 2. pyproject.toml
    let pyproject_path = path.join("pyproject.toml");
    if pyproject_path.is_file() {
        if let Ok(content) = std::fs::read_to_string(&pyproject_path) {
            for line in content.lines() {
                let trimmed = line.trim();
                if trimmed.starts_with("name") {
                    if let Some(val) = extract_quoted_value(trimmed) {
                        return val;
                    }
                }
            }
        }
    }

    // 3. package.json
    let pkg_path = path.join("package.json");
    if pkg_path.is_file() {
        if let Ok(content) = std::fs::read_to_string(&pkg_path) {
            for line in content.lines() {
                if let Some(idx) = line.find("\"name\"") {
                    let rest = &line[idx + 6..];
                    if let Some(colon_idx) = rest.find(':') {
                        if let Some(val) = extract_quoted_value(&rest[colon_idx + 1..]) {
                            let name = val.rsplit('/').next().unwrap_or(&val);
                            return name.to_string();
                        }
                    }
                }
            }
        }
    }

    // 4. CMakeLists.txt
    let cmake_path = path.join("CMakeLists.txt");
    if cmake_path.is_file() {
        if let Ok(content) = std::fs::read_to_string(&cmake_path) {
            for line in content.lines() {
                let trimmed = line.trim();
                if trimmed.starts_with("project(") {
                    let rest = trimmed.trim_start_matches("project(").trim_start();
                    let name: String = rest
                        .chars()
                        .take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '-')
                        .collect();
                    if !name.is_empty() {
                        return name;
                    }
                }
            }
        }
    }

    path.file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "app".to_string())
}

fn extract_quoted_value(line: &str) -> Option<String> {
    let parts: Vec<&str> = line.split('"').collect();
    if parts.len() >= 3 {
        return Some(parts[1].to_string());
    }
    let parts_sq: Vec<&str> = line.split('\'').collect();
    if parts_sq.len() >= 3 {
        return Some(parts_sq[1].to_string());
    }
    None
}

fn extract_git_info(path: &Path) -> (String, String) {
    let mut branch = String::new();
    let mut commit = String::new();

    if let Ok(out) = std::process::Command::new("git")
        .args([
            "-C",
            &path.to_string_lossy(),
            "rev-parse",
            "--abbrev-ref",
            "HEAD",
        ])
        .output()
    {
        if out.status.success() {
            let b = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !b.is_empty() && b != "HEAD" {
                branch = b;
            }
        }
    }

    if let Ok(out) = std::process::Command::new("git")
        .args([
            "-C",
            &path.to_string_lossy(),
            "rev-parse",
            "--short",
            "HEAD",
        ])
        .output()
    {
        if out.status.success() {
            commit = String::from_utf8_lossy(&out.stdout).trim().to_string();
        }
    }

    (branch, commit)
}

fn sanitize_wix_version(raw: &str) -> String {
    let clean = raw.split('-').next().unwrap_or(raw);
    let parts: Vec<&str> = clean.split('.').collect();
    let mut nums = Vec::new();
    for part in parts {
        let digits: String = part.chars().take_while(|c| c.is_ascii_digit()).collect();
        if !digits.is_empty() {
            nums.push(digits);
        } else {
            break;
        }
    }

    while nums.len() < 3 {
        nums.push("0".to_string());
    }

    format!("{}.{}.{}", nums[0], nums[1], nums[2])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn test_detect_rust_and_tauri() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join("Cargo.toml"), "[package]\nname = \"demo\"").unwrap();
        assert_eq!(detect_project_type(tmp.path()), ProjectType::Rust);

        fs::create_dir_all(tmp.path().join("src-tauri")).unwrap();
        assert_eq!(detect_project_type(tmp.path()), ProjectType::RustTauri);
    }

    #[test]
    fn test_detect_rust_egui_single_crate() {
        let tmp = tempfile::tempdir().unwrap();
        fs::create_dir_all(tmp.path().join("src")).unwrap();
        fs::write(tmp.path().join("src/main.rs"), "fn main() {}").unwrap();
        fs::write(
            tmp.path().join("Cargo.toml"),
            "[package]\nname = \"my-egui-app\"\nversion = \"0.1.0\"\n[dependencies]\neframe = \"0.31\"\n",
        )
        .unwrap();
        match detect_project_type(tmp.path()) {
            ProjectType::RustEgui(d) => {
                assert!(!d.is_workspace);
                assert_eq!(d.gui_package.as_deref(), Some("my-egui-app"));
                assert_eq!(d.gui_bin, "my-egui-app");
                assert!(d.cli_package.is_none());
            }
            other => panic!("Expected RustEgui, got {:?}", other),
        }
    }

    #[test]
    fn test_detect_rust_egui_workspace() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(
            tmp.path().join("Cargo.toml"),
            "[workspace]\nmembers = [\"crates/*\"]\n",
        )
        .unwrap();

        let cli_dir = tmp.path().join("crates/app-cli");
        fs::create_dir_all(cli_dir.join("src")).unwrap();
        fs::write(cli_dir.join("src/main.rs"), "fn main() {}").unwrap();
        fs::write(
            cli_dir.join("Cargo.toml"),
            "[package]\nname = \"demo-cli\"\nversion = \"1.0.0\"\n",
        )
        .unwrap();

        let gui_dir = tmp.path().join("crates/app-gui");
        fs::create_dir_all(gui_dir.join("src")).unwrap();
        fs::write(gui_dir.join("src/main.rs"), "fn main() {}").unwrap();
        fs::write(
            gui_dir.join("Cargo.toml"),
            "[package]\nname = \"demo-gui\"\nversion = \"1.0.0\"\n[dependencies]\neframe = \"0.31\"\n",
        )
        .unwrap();

        match detect_project_type(tmp.path()) {
            ProjectType::RustEgui(d) => {
                assert!(d.is_workspace);
                assert_eq!(d.gui_package.as_deref(), Some("demo-gui"));
                assert_eq!(d.gui_bin, "demo-gui");
                assert_eq!(d.cli_package.as_deref(), Some("demo-cli"));
                assert_eq!(d.cli_bin.as_deref(), Some("demo-cli"));
            }
            other => panic!("Expected RustEgui workspace, got {:?}", other),
        }
    }

    #[test]
    fn test_detect_python_uv() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join("uv.lock"), "# uv lockfile").unwrap();
        let pt = detect_project_type(tmp.path());
        match pt {
            ProjectType::Python(d) => {
                assert_eq!(d.manager, PythonManager::Uv);
                assert!(!d.is_multipython);
            }
            _ => panic!("Expected Python project"),
        }
    }

    #[test]
    fn test_detect_python_poetry() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join("poetry.lock"), "# poetry lockfile").unwrap();
        let pt = detect_project_type(tmp.path());
        match pt {
            ProjectType::Python(d) => {
                assert_eq!(d.manager, PythonManager::Poetry);
            }
            _ => panic!("Expected Python project"),
        }
    }

    #[test]
    fn test_detect_python_multipython_tox() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join("requirements.txt"), "pytest").unwrap();
        fs::write(
            tmp.path().join("tox.ini"),
            "[tox]\nenvlist = py310,py311,py312",
        )
        .unwrap();
        let pt = detect_project_type(tmp.path());
        match pt {
            ProjectType::Python(d) => {
                assert_eq!(d.manager, PythonManager::Pip);
                assert!(d.is_multipython);
                assert_eq!(d.matrix_tool.as_deref(), Some("tox"));
            }
            _ => panic!("Expected Python project"),
        }
    }

    #[test]
    fn test_extract_project_version_cargo() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(
            tmp.path().join("Cargo.toml"),
            "[package]\nname = \"demo\"\nversion = \"1.2.3-rc1\"\n",
        )
        .unwrap();
        let ver = extract_project_version(tmp.path());
        assert_eq!(ver.raw, "1.2.3-rc1");
        assert_eq!(ver.wix, "1.2.3");
    }

    #[test]
    fn test_extract_project_version_pyproject() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(
            tmp.path().join("pyproject.toml"),
            "[project]\nname = \"demo-py\"\nversion = \"0.4.2\"\n",
        )
        .unwrap();
        let ver = extract_project_version(tmp.path());
        assert_eq!(ver.raw, "0.4.2");
        assert_eq!(ver.wix, "0.4.2");
    }

    #[test]
    fn test_extract_project_version_default_fallback() {
        let tmp = tempfile::tempdir().unwrap();
        let ver = extract_project_version(tmp.path());
        assert_eq!(ver.raw, "0.1.0");
        assert_eq!(ver.wix, "0.1.0");
    }

    #[test]
    fn test_sanitize_wix_version() {
        assert_eq!(sanitize_wix_version("1.2.3"), "1.2.3");
        assert_eq!(sanitize_wix_version("2.0.0-beta.1"), "2.0.0");
        assert_eq!(sanitize_wix_version("42"), "42.0.0");
        assert_eq!(sanitize_wix_version("0.1"), "0.1.0");
    }

    #[test]
    fn test_extract_project_name() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(
            tmp.path().join("Cargo.toml"),
            "[package]\nname = \"lexishield\"\nversion = \"2.0.1\"\n",
        )
        .unwrap();
        assert_eq!(extract_project_name(tmp.path()), "lexishield");

        let tmp_py = tempfile::tempdir().unwrap();
        fs::write(
            tmp_py.path().join("pyproject.toml"),
            "[project]\nname = \"hashforge-py\"\n",
        )
        .unwrap();
        assert_eq!(extract_project_name(tmp_py.path()), "hashforge-py");

        let tmp_pkg = tempfile::tempdir().unwrap();
        fs::write(
            tmp_pkg.path().join("package.json"),
            "{\"name\": \"@org/web-app\"}",
        )
        .unwrap();
        assert_eq!(extract_project_name(tmp_pkg.path()), "web-app");
    }
}
