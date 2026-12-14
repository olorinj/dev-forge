use crate::cli::{IdeArgs, IdeProfile};
use crate::terminal::{log_info, log_ok, log_warn};
use crate::vagrant::{get_forge_dir, run_vagrant_streaming};
use anyhow::{Context, Result};
use colored::Colorize;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

pub fn run_ide(args: &IdeArgs) -> Result<()> {
    let tr = crate::i18n::tr();
    let machine = &args.machine;
    log_info(&format!(
        "{} '{}' {} '{}'...",
        tr.ide_starting,
        machine.cyan().bold(),
        tr.ide_with_profile,
        args.profile.to_string().green().bold()
    ));

    // 1. Ensure VM is running
    log_info(&format!("{} '{}'...", tr.ide_checking_vm, machine));
    let forge_dir = get_forge_dir();
    let up_success = run_vagrant_streaming(&["up", machine], &[])?;
    if !up_success {
        anyhow::bail!("{} '{}'", tr.ide_vm_start_failed, machine);
    }

    // 2. Extract SSH configuration from Vagrant
    log_info(tr.ide_extracting_ssh);
    let ssh_out = Command::new("vagrant")
        .current_dir(&forge_dir)
        .args(["ssh-config", machine])
        .output()
        .with_context(|| tr.ide_ssh_exec_failed)?;

    if !ssh_out.status.success() {
        let err_msg = String::from_utf8_lossy(&ssh_out.stderr);
        anyhow::bail!("{}: {}", tr.ide_ssh_failed, err_msg);
    }

    let config_raw = String::from_utf8_lossy(&ssh_out.stdout);
    let (hostname, port, user, key_path) = parse_ssh_config(&config_raw)?;

    // 3. Inject or update block in ~/.ssh/config idempotently
    let host_alias = format!("dev-forge-{}", machine.replace("forge-", ""));
    update_ssh_config(&host_alias, &hostname, &port, &user, &key_path)?;

    // 4. Inject .vscode profile into workspace directory if present
    let workspace_path = args.project.clone().unwrap_or_else(|| PathBuf::from("."));
    if workspace_path.is_dir() {
        inject_vscode_profile(&workspace_path, args.profile)?;
        mount_workspace_for_ide(machine, &workspace_path, &forge_dir);
    }

    // 5. Launch VS Code Remote-SSH or print connection details
    let remote_uri = format!("vscode-remote://ssh-remote+{}/workspace", host_alias);
    if args.no_launch {
        log_ok(&format!(
            "{} ({})",
            tr.ide_ready_to_connect,
            host_alias.bold()
        ));
        log_info(&format!("{}: {}", tr.ide_remote_uri, remote_uri.cyan()));
        return Ok(());
    }

    log_info(&format!(
        "{} '{}' (/workspace)...",
        tr.ide_launching_vscode,
        host_alias.cyan()
    ));

    let code_cmd = find_vscode_executable();
    let launch_res = if let Some(ref bin) = code_cmd {
        Command::new(bin)
            .args(["--folder-uri", &remote_uri])
            .spawn()
    } else {
        Command::new("code")
            .args(["--folder-uri", &remote_uri])
            .spawn()
    };

    match launch_res {
        Ok(_) => {
            log_ok(tr.ide_vscode_launched);
        }
        Err(_) => {
            log_warn(tr.ide_code_not_found);
            log_info(tr.ide_manual_header);
            log_info(tr.ide_manual_step1);
            log_info(&format!("{} '{}'", tr.ide_manual_step2, host_alias.bold()));
            log_info(tr.ide_manual_step3);
        }
    }

    Ok(())
}

fn parse_ssh_config(raw: &str) -> Result<(String, String, String, String)> {
    let mut hostname = "127.0.0.1".to_string();
    let mut port = "2222".to_string();
    let mut user = "vagrant".to_string();
    let mut key_path = String::new();

    for line in raw.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() >= 2 {
            match parts[0].to_lowercase().as_str() {
                "hostname" => hostname = parts[1].to_string(),
                "port" => port = parts[1].to_string(),
                "user" => user = parts[1].to_string(),
                "identityfile" => key_path = parts[1].trim_matches('"').to_string(),
                _ => {}
            }
        }
    }

    if key_path.is_empty() {
        anyhow::bail!("{}", crate::i18n::tr().ide_no_identity_file);
    }

    Ok((hostname, port, user, key_path))
}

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
        if let Ok(msi_path) = std::env::var("VBOX_MSI_INSTALL_PATH") {
            let cand = PathBuf::from(msi_path).join("VBoxManage.exe");
            if cand.is_file() {
                return cand;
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
    PathBuf::from("VBoxManage")
}

fn mount_workspace_for_ide(machine: &str, host_path: &Path, forge_dir: &Path) {
    let vbox_name = match machine {
        "forge-linux" | "linux" => "FORGE-LINUX",
        "forge-runner" | "runner" => "FORGE-RUNNER",
        _ => return,
    };

    let canonical = host_path
        .canonicalize()
        .unwrap_or_else(|_| host_path.to_path_buf());
    let host_str = canonical.to_string_lossy().to_string();
    let clean_host_path = host_str.strip_prefix(r"\\?\").unwrap_or(&host_str);

    let vbox = find_vboxmanage_binary();
    let _ = Command::new(&vbox)
        .args([
            "sharedfolder",
            "remove",
            vbox_name,
            "--name",
            "workspace",
            "--transient",
        ])
        .output();

    let add_ok = Command::new(&vbox)
        .args([
            "sharedfolder",
            "add",
            vbox_name,
            "--name",
            "workspace",
            "--hostpath",
            clean_host_path,
            "--transient",
        ])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);

    let guest_cmd = if add_ok {
        "sudo mkdir -p /workspace && (sudo umount /workspace 2>/dev/null || true) && (sudo mount -t vboxsf -o uid=1000,gid=1000,dmode=775,fmode=775 workspace /workspace || sudo chown -R vagrant:vagrant /workspace)"
    } else {
        "sudo mkdir -p /workspace && sudo chown -R vagrant:vagrant /workspace"
    };

    let _ = Command::new("vagrant")
        .args(["ssh", machine, "-c", guest_cmd])
        .current_dir(forge_dir)
        .env("VAGRANT_CWD", forge_dir)
        .env("VAGRANT_DOTFILE_PATH", forge_dir.join(".vagrant"))
        .output();
}

fn find_vscode_executable() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        if let Ok(path_var) = std::env::var("PATH") {
            for dir in std::env::split_paths(&path_var) {
                for name in ["code.cmd", "code.exe", "code-insiders.cmd"] {
                    let cand = dir.join(name);
                    if cand.is_file() {
                        return Some(cand);
                    }
                }
            }
        }
        if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
            for rel in [
                r"Programs\Microsoft VS Code\bin\code.cmd",
                r"Programs\Microsoft VS Code Insiders\bin\code-insiders.cmd",
            ] {
                let cand = PathBuf::from(&local_app).join(rel);
                if cand.is_file() {
                    return Some(cand);
                }
            }
        }
        for fixed in [
            r"C:\Program Files\Microsoft VS Code\bin\code.cmd",
            r"C:\Program Files (x86)\Microsoft VS Code\bin\code.cmd",
        ] {
            let cand = PathBuf::from(fixed);
            if cand.is_file() {
                return Some(cand);
            }
        }
        None
    }
    #[cfg(not(windows))]
    {
        if let Ok(path_var) = std::env::var("PATH") {
            for dir in std::env::split_paths(&path_var) {
                for name in ["code", "code-insiders"] {
                    let cand = dir.join(name);
                    if cand.is_file() {
                        return Some(cand);
                    }
                }
            }
        }
        None
    }
}

fn update_ssh_config(
    alias: &str,
    hostname: &str,
    port: &str,
    user: &str,
    key_path: &str,
) -> Result<()> {
    let home = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE"))?;
    let ssh_dir = Path::new(&home).join(".ssh");
    fs::create_dir_all(&ssh_dir)?;

    let config_path = ssh_dir.join("config");
    let existing = if config_path.is_file() {
        fs::read_to_string(&config_path).unwrap_or_default()
    } else {
        String::new()
    };

    let start_tag = format!("# --- dev-forge : {} [auto-generated] ---", alias);
    let end_tag = format!("# --- end dev-forge : {} ---", alias);

    let block = format!(
        "{}\nHost {}\n    HostName {}\n    User {}\n    Port {}\n    IdentityFile {}\n    IdentitiesOnly yes\n    StrictHostKeyChecking no\n    UserKnownHostsFile /dev/null\n    LogLevel ERROR\n{}\n",
        start_tag, alias, hostname, user, port, key_path, end_tag
    );

    let new_content = if existing.contains(&start_tag) && existing.contains(&end_tag) {
        let before = existing.split(&start_tag).next().unwrap_or("");
        let after = existing.split(&end_tag).nth(1).unwrap_or("");
        format!(
            "{}{}{}",
            before.trim_end(),
            if before.is_empty() { "" } else { "\n\n" },
            block
        ) + after.trim_start()
    } else {
        let mut res = existing.trim_end().to_string();
        if !res.is_empty() {
            res.push_str("\n\n");
        }
        res.push_str(&block);
        res
    };

    let mut file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(&config_path)?;
    file.write_all(new_content.as_bytes())?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&config_path, fs::Permissions::from_mode(0o600));
    }

    let tr = crate::i18n::tr();
    log_ok(&format!(
        "{} '{}' {} {}",
        tr.ide_ssh_registered,
        alias.bold(),
        tr.ide_ssh_registered_in,
        config_path.display()
    ));

    Ok(())
}

fn inject_vscode_profile(workspace: &Path, profile: IdeProfile) -> Result<()> {
    let vscode_dir = workspace.join(".vscode");
    fs::create_dir_all(&vscode_dir)?;

    let (extensions, settings) = get_profile_data(profile);

    let ext_file = vscode_dir.join("extensions.json");
    if !ext_file.exists() {
        let json_ext = format!(
            "{{\n  \"recommendations\": [\n{}\n  ]\n}}\n",
            extensions
                .iter()
                .map(|e| format!("    \"{}\"", e))
                .collect::<Vec<_>>()
                .join(",\n")
        );
        fs::write(&ext_file, json_ext)?;
    }

    let set_file = vscode_dir.join("settings.json");
    if !set_file.exists() {
        let json_set = format!(
            "{{\n{}\n}}\n",
            settings
                .iter()
                .map(|(k, v)| format!("  \"{}\": {}", k, v))
                .collect::<Vec<_>>()
                .join(",\n")
        );
        fs::write(&set_file, json_set)?;
    }

    log_ok(&format!(
        "Perfil '{}' configurado en {}",
        profile.to_string().cyan(),
        vscode_dir.display()
    ));

    Ok(())
}

fn get_profile_data(profile: IdeProfile) -> (Vec<&'static str>, Vec<(&'static str, &'static str)>) {
    let mut exts = Vec::new();
    let mut settings = Vec::new();

    match profile {
        IdeProfile::Rust => {
            exts.extend_from_slice(&[
                "rust-lang.rust-analyzer",
                "tamasfe.even-better-toml",
                "vadimcn.vscode-lldb",
                "tauri-apps.tauri-vscode",
            ]);
            settings.push(("rust-analyzer.check.command", "\"clippy\""));
        }
        IdeProfile::Python => {
            exts.extend_from_slice(&[
                "ms-python.python",
                "charliermarsh.ruff",
                "ms-python.black-formatter",
                "ms-python.flake8",
            ]);
            settings.push(("python.formatting.provider", "\"black\""));
        }
        IdeProfile::Cpp => {
            exts.extend_from_slice(&["ms-vscode.cpptools", "twxs.cmake", "vadimcn.vscode-lldb"]);
        }
        IdeProfile::Web => {
            exts.extend_from_slice(&[
                "dbaeumer.vscode-eslint",
                "esbenp.prettier-vscode",
                "bradlc.vscode-tailwindcss",
            ]);
        }
        IdeProfile::Full => {
            exts.extend_from_slice(&[
                "rust-lang.rust-analyzer",
                "tamasfe.even-better-toml",
                "vadimcn.vscode-lldb",
                "tauri-apps.tauri-vscode",
                "ms-python.python",
                "charliermarsh.ruff",
                "ms-python.black-formatter",
                "ms-vscode.cpptools",
                "twxs.cmake",
            ]);
            settings.push(("rust-analyzer.check.command", "\"clippy\""));
            settings.push(("python.formatting.provider", "\"black\""));
        }
    }

    (exts, settings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_ssh_config() {
        let sample = "Host forge-linux\n  HostName 127.0.0.1\n  User vagrant\n  Port 2200\n  IdentityFile \"/home/user/.vagrant.d/insecure_private_key\"\n";
        let (host, port, user, key) = parse_ssh_config(sample).unwrap();
        assert_eq!(host, "127.0.0.1");
        assert_eq!(port, "2200");
        assert_eq!(user, "vagrant");
        assert_eq!(key, "/home/user/.vagrant.d/insecure_private_key");
    }
}
