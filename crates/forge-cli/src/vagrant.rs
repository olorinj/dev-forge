use crate::cli::{
    BuildArgs, BuildComponent, BuildPackage, BuildProfile, PythonCompiler, TargetPlatform,
};
use crate::project::{
    detect_project_type, extract_project_name, extract_project_version, ProjectType, PythonManager,
};
use crate::terminal::{log_err, log_info, log_ok, log_warn};
use anyhow::{Context, Result};
use colored::Colorize;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub fn join_bash_commands(commands: &[&str]) -> String {
    let mut valid_blocks = Vec::new();
    for cmd in commands {
        let mut cleaned = cmd.trim();
        while cleaned.ends_with(';') || cleaned.ends_with('&') {
            cleaned = cleaned[..cleaned.len() - 1].trim();
        }
        if !cleaned.is_empty() {
            valid_blocks.push(cleaned);
        }
    }
    valid_blocks.join("\n")
}

pub fn validate_bash_syntax_failfast(script: &str, context_label: &str) -> Result<()> {
    let mut child = Command::new("bash")
        .arg("-n")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| "No se pudo invocar 'bash' para verificar la sintaxis del script")?;

    if let Some(mut stdin) = child.stdin.take() {
        use std::io::Write;
        let _ = stdin.write_all(script.as_bytes());
    }

    let output = child.wait_with_output()?;
    if !output.status.success() {
        let err_msg = String::from_utf8_lossy(&output.stderr);
        log_err(&format!(
            "Error sintáctico detectado en el script generado para {context_label}:\n{}",
            err_msg.trim()
        ));
        anyhow::bail!("Sintaxis de bash inválida en script para {}", context_label);
    }
    Ok(())
}

pub fn join_powershell_commands(commands: &[&str]) -> String {
    let mut valid_blocks = Vec::new();
    for cmd in commands {
        let mut cleaned = cmd.trim();
        while cleaned.ends_with(';') {
            cleaned = cleaned[..cleaned.len() - 1].trim();
        }
        if !cleaned.is_empty() {
            valid_blocks.push(cleaned);
        }
    }
    let combined = valid_blocks.join("\n");

    for (open_char, close_char, name) in [
        ('{', '}', "llaves"),
        ('(', ')', "paréntesis"),
        ('[', ']', "corchetes"),
    ] {
        let count_open = combined.chars().filter(|&c| c == open_char).count();
        let count_close = combined.chars().filter(|&c| c == close_char).count();
        if count_open != count_close {
            log_warn(&format!(
                "[dev-forge : Windows] Desbalance estructural detectado en script PowerShell: {} '{}' ({}) != '{}' ({}).",
                name, open_char, count_open, close_char, count_close
            ));
        }
    }

    combined
}

const EMBEDDED_VAGRANTFILE: &str = include_str!("../../../Vagrantfile");

fn ensure_runtime_forge_dir() -> PathBuf {
    let runtime_dir = crate::config::get_user_config_dir().join("runtime");
    let _ = std::fs::create_dir_all(&runtime_dir);
    let vf_path = runtime_dir.join("Vagrantfile");
    let needs_write = match std::fs::read_to_string(&vf_path) {
        Ok(existing) => existing != EMBEDDED_VAGRANTFILE,
        Err(_) => true,
    };
    if needs_write {
        let _ = std::fs::write(&vf_path, EMBEDDED_VAGRANTFILE);
    }
    runtime_dir
}

pub fn is_dev_forge_root(p: &Path) -> bool {
    p.join("Vagrantfile").is_file()
        && (p.join("provision/ansible/linux.yml").is_file()
            || p.join("provision/ansible").is_dir()
            || p.join("provision/linux").is_dir())
}

pub fn get_forge_dir() -> PathBuf {
    // 1. Explicit FORGE_DIR env var
    if let Ok(dir_str) = std::env::var("FORGE_DIR") {
        let p = PathBuf::from(dir_str);
        if is_dev_forge_root(&p) {
            return p;
        }
    }

    // 2. Binary location ancestors (resolving symlinks with canonicalize)
    if let Ok(exe) = std::env::current_exe() {
        let real_exe = exe.canonicalize().unwrap_or(exe);
        if let Some(parent) = real_exe.parent() {
            for ancestor in parent.ancestors() {
                if is_dev_forge_root(ancestor) {
                    return ancestor.to_path_buf();
                }
            }
        }
    }

    // 3. Persisted forge root in ~/.dev-forge/forge-root.path
    let root_file = crate::config::get_user_config_dir().join("forge-root.path");
    if let Ok(content) = std::fs::read_to_string(&root_file) {
        let p = PathBuf::from(content.trim());
        if is_dev_forge_root(&p) {
            return p;
        }
    }

    // 4. Current working directory only if strictly verified as dev-forge
    if let Ok(cwd) = std::env::current_dir() {
        if is_dev_forge_root(&cwd) {
            return cwd;
        }
    }

    // 5. Standalone runtime directory with embedded Vagrantfile (~/.dev-forge/runtime)
    ensure_runtime_forge_dir()
}

pub fn run_vagrant_streaming(args: &[&str], envs: &[(&str, &str)]) -> Result<bool> {
    let forge_dir = get_forge_dir();
    let mut cmd = Command::new("vagrant");
    cmd.args(args).current_dir(&forge_dir);
    cmd.env("VAGRANT_CWD", &forge_dir);
    cmd.env("VAGRANT_DOTFILE_PATH", forge_dir.join(".vagrant"));

    for (k, v) in envs {
        cmd.env(k, v);
    }

    cmd.stdout(Stdio::inherit());
    cmd.stderr(Stdio::inherit());

    let status = cmd
        .status()
        .with_context(|| format!("Failed to execute 'vagrant {}'", args.join(" ")))?;

    Ok(status.success())
}

pub fn cmd_status() -> Result<()> {
    crate::config::load_host_profile()?;
    run_vagrant_streaming(&["status"], &[])?;
    Ok(())
}

pub fn ensure_mutual_exclusion(target_machine: &str) -> Result<()> {
    let profile = crate::config::load_host_profile()?;
    // Only enforce strict mutual exclusion on hosts with <= 16 GB RAM
    if profile.total_ram_gb > 16 {
        return Ok(());
    }

    let sibling = match target_machine {
        "forge-linux" => "forge-windows",
        "forge-windows" => "forge-linux",
        _ => return Ok(()),
    };

    let sibling_vbox_name = if sibling == "forge-linux" {
        "FORGE-LINUX"
    } else {
        "FORGE-WINDOWS"
    };

    let out_res = crate::vbox::run_vbox_output(&["list", "runningvms"], 2);

    if let Ok(out) = out_res {
        let stdout = String::from_utf8_lossy(&out.stdout);
        if stdout.contains(sibling_vbox_name) || stdout.contains(sibling) {
            log_warn(&format!(
                "Host con memoria limitada ({} GB): apagando limpiamente '{}' para evitar colision de memoria...",
                profile.total_ram_gb, sibling
            ));
            let _ = run_vagrant_streaming(&["halt", sibling], &[]);
        }
    }

    Ok(())
}

pub fn ensure_vdi_disk_format(machine: &str) -> Result<()> {
    let vbox_name = match crate::compact::get_vbox_name(machine) {
        Some(v) => v,
        None => return Ok(()),
    };

    let (state, disk_path) = crate::compact::query_vm_state_and_disk(vbox_name);
    let disk = match disk_path {
        Some(d) => d,
        None => return Ok(()),
    };

    let ext = disk
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    if ext != "vmdk" {
        return Ok(());
    }

    log_info(&format!(
        "[{}] Detectado disco base en formato VMDK ({}). Migrando automáticamente a formato nativo VDI...",
        machine,
        disk.display()
    ));

    let was_running = state.as_deref() == Some("running");
    if was_running {
        log_info(&format!(
            "[{}] Apagando temporalmente para migración de disco...",
            machine
        ));
        cmd_halt(Some(machine), true)?;
    }

    match crate::compact::convert_vmdk_to_vdi(vbox_name, &disk, None) {
        Ok(new_vdi) => {
            log_ok(&format!(
                "[{}] Disco migrado exitosamente a VDI ({})",
                machine,
                new_vdi.display()
            ));
        }
        Err(e) => {
            log_warn(&format!(
                "[{}] No se pudo completar la migración automática a VDI: {:#}. Se continuará con VMDK.",
                machine, e
            ));
        }
    }

    if was_running {
        log_info(&format!(
            "[{}] Restaurando estado y arrancando máquina virtual...",
            machine
        ));
        let _ = run_vagrant_streaming(&["up", machine], &[]);
    }

    Ok(())
}

fn is_vagrant_box_installed(box_tag: &str) -> bool {
    if let Ok(out) = Command::new("vagrant").args(["box", "list"]).output() {
        if out.status.success() {
            let stdout = String::from_utf8_lossy(&out.stdout);
            return stdout.lines().any(|line| {
                line.split_whitespace()
                    .next()
                    .map(|name| name == box_tag)
                    .unwrap_or(false)
            });
        }
    }
    false
}

fn ensure_machine_box_installed(machine: &str, box_source: &str) -> Result<()> {
    use std::io::{self, IsTerminal, Write};

    let (normalized, canonical_tag) = match machine {
        "linux" | "forge-linux" => ("forge-linux", "olorinj/dev-forge-linux"),
        "windows" | "forge-windows" => ("forge-windows", "olorinj/dev-forge-windows"),
        "runner" | "forge-runner" => ("forge-runner", "olorinj/dev-forge-runner"),
        _ => return Ok(()),
    };

    if is_vagrant_box_installed(canonical_tag) {
        return Ok(());
    }

    let resolved_choice = match box_source.to_lowercase().as_str() {
        "github" | "download" => "github",
        "build" | "local" | "create" => "build",
        _ => {
            if io::stdin().is_terminal() {
                println!();
                log_warn(&format!(
                    "La box '{}' no esta instalada en Vagrant.",
                    canonical_tag.cyan().bold()
                ));
                println!(
                    "  [1] Descargar box precompilada desde GitHub Releases (rapido, recomendado)"
                );
                println!("  [2] Crear y aprovisionar la VM localmente desde cero (mas lento)");
                print!("Elige una opcion [1/2] (por defecto 1): ");
                let _ = io::stdout().flush();
                let mut input = String::new();
                let _ = io::stdin().read_line(&mut input);
                if input.trim() == "2" {
                    "build"
                } else {
                    "github"
                }
            } else {
                log_info(&format!(
                    "La box '{}' no esta instalada en Vagrant (modo no interactivo: descargando desde GitHub Releases)...",
                    canonical_tag.cyan().bold()
                ));
                "github"
            }
        }
    };

    if resolved_choice == "build" {
        let forge_dir = get_forge_dir();
        if !forge_dir.join("provision").is_dir() {
            anyhow::bail!(
                "Para crear y aprovisionar '{}' localmente desde cero se necesita el directorio 'provision/' del repositorio git de dev-forge.\n\
                 Clona el repositorio (git clone https://github.com/olorinj/dev-forge.git) o usa '--box-source github' para descargar la box precompilada.",
                normalized
            );
        }
        log_info(&format!(
            "Creando y aprovisionando '{}' localmente desde la box base upstream...",
            normalized.cyan().bold()
        ));
        return Ok(());
    }

    log_info(&format!(
        "Descargando box '{}' desde GitHub Releases (v1.0.0)...",
        canonical_tag.cyan().bold()
    ));
    let repo = crate::box_mgr::resolve_target_repo(None)?;
    crate::box_mgr::execute_install_from_github(normalized, &repo, "1.0.0")?;
    Ok(())
}

pub fn cmd_up(machine: &str, provision: bool) -> Result<()> {
    cmd_up_with_source(machine, provision, "ask")
}

pub fn cmd_up_with_source(machine: &str, provision: bool, box_source: &str) -> Result<()> {
    crate::config::load_host_profile()?;
    ensure_machine_box_installed(machine, box_source)?;
    ensure_mutual_exclusion(machine)?;
    let mut args = vec!["up", machine];
    if provision {
        args.push("--provision");
    }
    log_info(&format!("Levantando maquina virtual '{}'...", machine));
    let success = run_vagrant_streaming(&args, &[])?;
    if success {
        log_ok(&format!("Maquina '{}' levantada con exito.", machine));
        let _ = ensure_vdi_disk_format(machine);
    } else {
        log_err(&format!("Error al levantar la maquina '{}'.", machine));
        anyhow::bail!("Fallo vagrant up");
    }
    Ok(())
}

pub fn cmd_halt(machine: Option<&str>, force: bool) -> Result<()> {
    crate::config::load_host_profile()?;
    let mut args = vec!["halt"];
    if let Some(m) = machine {
        args.push(m);
    }
    if force {
        args.push("-f");
    }
    log_info("Deteniendo maquinas virtuales para liberar memoria...");
    let success = run_vagrant_streaming(&args, &[])?;
    if success {
        log_ok("Maquinas virtuales detenidas.");
    }
    Ok(())
}

pub fn cmd_destroy(machine: &str, auto_yes: bool) -> Result<()> {
    use std::io::{self, IsTerminal, Write};

    if !auto_yes && io::stdin().is_terminal() {
        log_warn(&format!(
            "Se eliminara la maquina virtual '{}' de VirtualBox y Vagrant.",
            machine
        ));
        print!("Confirmar eliminacion? [s/N]: ");
        let _ = io::stdout().flush();
        let mut ans = String::new();
        let _ = io::stdin().read_line(&mut ans);
        let a = ans.trim().to_lowercase();
        if a != "s" && a != "si" && a != "y" && a != "yes" {
            log_info("Operacion cancelada.");
            return Ok(());
        }
    }

    log_info(&format!("Eliminando maquina virtual '{}'...", machine));
    let success = run_vagrant_streaming(&["destroy", "-f", machine], &[])?;
    if success {
        log_ok(&format!(
            "Maquina virtual '{}' eliminada con exito.",
            machine
        ));
        Ok(())
    } else {
        log_err(&format!("No se pudo eliminar la maquina '{}'.", machine));
        anyhow::bail!("Fallo vagrant destroy")
    }
}

pub fn cmd_provision(machine: Option<&str>) -> Result<()> {
    crate::config::load_host_profile()?;
    let mut args = vec!["provision"];
    if let Some(m) = machine {
        args.push(m);
    }
    log_info("Re-aprovisionando paquetes y herramientas...");
    let success = run_vagrant_streaming(&args, &[])?;
    if success {
        log_ok("Aprovisionamiento finalizado.");
    }
    Ok(())
}

pub fn cmd_ssh(machine: &str, command: Option<&str>) -> Result<()> {
    crate::config::load_host_profile()?;
    let mut args = vec!["ssh", machine];
    if let Some(c) = command {
        args.push("-c");
        args.push(c);
    }
    run_vagrant_streaming(&args, &[])?;
    Ok(())
}

pub fn cmd_test_vm(machine: &str) -> Result<()> {
    crate::config::load_host_profile()?;
    ensure_mutual_exclusion(machine)?;
    log_info(&format!(
        "Iniciando verificacion de salud y pruebas en '{}'...",
        machine
    ));

    if machine == "forge-linux" {
        // 1. Ensure VM is up
        let _ = run_vagrant_streaming(&["up", "forge-linux"], &[]);

        // 2. Run provision/linux/health-check.sh
        println!(
            "\n{}",
            "--- [1/2] Verificando Kernel y Optimizaciones del Guest ---".bold()
        );
        let success = run_vagrant_streaming(
            &[
                "ssh",
                "forge-linux",
                "-c",
                "sudo bash /forge/provision/linux/health-check.sh",
            ],
            &[],
        )?;

        if !success {
            log_err("La verificacion de salud del guest ha detectado inconsistencias.");
            anyhow::bail!("Fallo health-check");
        }

        // 3. Test HashForge multi-language verification if present
        let hashforge_sh = Path::new("examples/hashforge/test.sh");
        if hashforge_sh.is_file() {
            println!(
                "\n{}",
                "--- [2/2] Ejecutando Suite Multi-Lenguaje HashForge (Rust) ---".bold()
            );
            let status = Command::new("bash")
                .args(["examples/hashforge/test.sh", "rust", "linux"])
                .current_dir(get_forge_dir())
                .status();
            if let Ok(st) = status {
                if !st.success() {
                    log_warn("HashForge Rust finalizo con advertencias.");
                }
            }
        }

        log_ok("Todas las verificaciones de 'forge-linux' han finalizado con exito.");
    } else if machine == "forge-windows" {
        // 1. Ensure VM is up
        let _ = run_vagrant_streaming(&["up", "forge-windows"], &[]);

        // 2. Run provision/windows/health-check.ps1
        println!(
            "\n{}",
            "--- [1/2] Verificando Sistema y Toolchains de Windows Server Core ---".bold()
        );
        let success = run_vagrant_streaming(
            &[
                "winrm",
                "forge-windows",
                "-s",
                "powershell",
                "-c",
                "powershell.exe -ExecutionPolicy Bypass -NoProfile -File C:\\forge\\provision\\windows\\health-check.ps1",
            ],
            &[],
        )?;

        if !success {
            log_err("La verificacion de toolchains en Windows ha detectado inconsistencias.");
            anyhow::bail!("Fallo health-check de Windows");
        }

        // 3. Test HashForge multi-language verification on Windows
        let hashforge_sh = Path::new("examples/hashforge/test.sh");
        if hashforge_sh.is_file() {
            println!(
                "\n{}",
                "--- [2/2] Ejecutando Suite Multi-Lenguaje HashForge (Rust -> Windows) ---".bold()
            );
            let status = Command::new("bash")
                .args(["examples/hashforge/test.sh", "rust", "windows"])
                .current_dir(get_forge_dir())
                .status();
            if let Ok(st) = status {
                if !st.success() {
                    log_warn("HashForge Rust Windows finalizo con advertencias.");
                } else {
                    println!(
                        "\n{}",
                        "--- Verificacion In-Guest (C:\\workspace\\dist\\hashforge.exe) ---".bold()
                    );
                    let run_guest = "if (Test-Path C:\\workspace\\dist\\hashforge.exe) { & C:\\workspace\\dist\\hashforge.exe -s 'dev-forge test' -j } else { Write-Host 'No se encontro hashforge.exe' -ForegroundColor Red }";
                    let _ = run_vagrant_streaming(
                        &[
                            "winrm",
                            "forge-windows",
                            "-s",
                            "powershell",
                            "-c",
                            run_guest,
                        ],
                        &[],
                    );
                }
            }
        }

        log_ok("Todas las verificaciones de 'forge-windows' han finalizado con exito.");
    } else {
        log_info(&format!("Consultando estado de '{}'...", machine));
        run_vagrant_streaming(&["status", machine], &[])?;
    }

    Ok(())
}

pub fn cmd_build(args: &mut BuildArgs) -> Result<()> {
    crate::config::load_host_profile()?;

    let is_interactive = args.interactive
        || args.project.is_none()
        || (args.target.is_none()
            && args.component.is_none()
            && args.package.is_none()
            && !args.test);

    if is_interactive {
        let _ = crate::menu::prompt_menu(args);
    }

    let raw_project = args
        .project
        .clone()
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let expanded = crate::config::expand_path(&raw_project.to_string_lossy());
    let project_path = expanded
        .canonicalize()
        .with_context(|| format!("Ruta de proyecto inválida o no encontrada: {:?}", expanded))?;

    crate::config::save_recent_project(&project_path);

    let target = args.target.unwrap_or(TargetPlatform::All);
    let component = args.component.unwrap_or(if args.test {
        BuildComponent::Test
    } else {
        BuildComponent::All
    });
    let package = args.package.unwrap_or(BuildPackage::All);
    let profile = args
        .profile
        .unwrap_or(if args.test || component == BuildComponent::Test {
            BuildProfile::Test
        } else {
            BuildProfile::Release
        });

    let ptype = detect_project_type(&project_path);
    let dist_dir = project_path.join("dist");
    std::fs::create_dir_all(&dist_dir)
        .with_context(|| format!("No se pudo crear carpeta dist en {:?}", dist_dir))?;

    let ver_info = extract_project_version(&project_path);
    let start_instant = std::time::Instant::now();
    let initial_dist_snapshots = snapshot_dist_files(&dist_dir);

    log_info(&format!(
        "Proyecto a compilar:  {}",
        project_path.display().to_string().bold()
    ));
    log_info(&format!(
        "Tipo detectado:       {}",
        ptype.to_string().cyan().bold()
    ));
    log_info(&format!(
        "Versión detectada:    {} (WiX: {})",
        ver_info.display.cyan().bold(),
        ver_info.wix.green()
    ));
    log_info(&format!(
        "Destino solicitado:   {}",
        target.to_string().green().bold()
    ));
    log_info(&format!(
        "Componente / Tipo:    {}",
        component.to_string().cyan().bold()
    ));
    log_info(&format!(
        "Formato / Empaque:    {}",
        package.to_string().cyan().bold()
    ));
    log_info(&format!(
        "Modo / Perfil:        {}",
        profile.to_string().yellow().bold()
    ));

    let project_str = project_path.to_string_lossy().to_string();
    let envs = [("FORGE_WORKSPACE", project_str.as_str())];

    match target {
        TargetPlatform::Linux => {
            build_on_linux(&project_path, &ptype, args, &envs, true, false)?;
        }
        TargetPlatform::Macos => {
            build_on_linux(&project_path, &ptype, args, &envs, false, true)?;
        }
        TargetPlatform::LinuxMacos => {
            build_on_linux(&project_path, &ptype, args, &envs, true, true)?;
        }
        TargetPlatform::Windows => {
            build_on_windows(&project_path, &ptype, args, &envs)?;
        }
        TargetPlatform::All => {
            build_on_linux(&project_path, &ptype, args, &envs, true, true)?;
            build_on_windows(&project_path, &ptype, args, &envs)?;
        }
    }

    let dist_count = std::fs::read_dir(&dist_dir)
        .map(|entries| entries.filter_map(|e| e.ok()).count())
        .unwrap_or(0);

    if dist_count == 0 {
        anyhow::bail!(
            "La compilación finalizó pero no se generó ningún artefacto en '{}'",
            dist_dir.display()
        );
    }

    let elapsed = start_instant.elapsed();
    let summary_opts = BuildSummaryOptions {
        project_path: &project_path,
        ptype: &ptype,
        ver_display: &ver_info.display,
        wix_display: &ver_info.wix,
        target,
        component,
        profile,
        elapsed,
        dist_dir: &dist_dir,
        initial_snapshots: &initial_dist_snapshots,
    };
    print_build_summary(&summary_opts);

    Ok(())
}

fn build_on_linux(
    project_canonical: &Path,
    ptype: &ProjectType,
    args: &BuildArgs,
    envs: &[(&str, &str)],
    build_linux: bool,
    build_macos: bool,
) -> Result<()> {
    ensure_mutual_exclusion("forge-linux")?;
    log_info("Preparando entorno de compilacion en 'forge-linux'...");
    let mut up_args = vec!["up", "forge-linux"];
    if args.update {
        up_args.push("--provision");
    }
    run_vagrant_streaming(&up_args, envs)?;

    // Attach transient shared folder for dynamic workspace mounting
    let _ = run_vagrant_streaming(
        &[
            "ssh",
            "forge-linux",
            "-c",
            "if mountpoint -q /workspace; then sudo umount /workspace 2>/dev/null || sudo umount -l /workspace 2>/dev/null || true; fi",
        ],
        envs,
    );

    let _ = crate::vbox::vbox_command()
        .args([
            "sharedfolder",
            "remove",
            "FORGE-LINUX",
            "--name",
            "workspace",
            "--transient",
        ])
        .output();
    let _ = crate::vbox::vbox_command()
        .args([
            "sharedfolder",
            "add",
            "FORGE-LINUX",
            "--name",
            "workspace",
            "--hostpath",
            &project_canonical.to_string_lossy(),
            "--transient",
        ])
        .output();

    let mount_prefix = "sudo sed -i '/tmpfs \\/tmp tmpfs/d' /etc/fstab 2>/dev/null || true; if mountpoint -q /tmp; then sudo umount -l /tmp 2>/dev/null || true; fi; sudo sed -i 's|:/root/\\.cargo/bin||g' /etc/profile.d/*.sh /etc/profile 2>/dev/null || true; sudo mkdir -p /workspace && sudo mount -t vboxsf -o uid=1000,gid=1000,dmode=775,fmode=775 workspace /workspace 2>/dev/null || true; sudo systemctl daemon-reload 2>/dev/null || true; sudo chmod 666 /dev/fuse 2>/dev/null || true; export APPIMAGE_EXTRACT_AND_RUN=1; export NO_STRIP=1; source /etc/profile 2>/dev/null || true; export PATH=$(echo \"/home/vagrant/.cargo/bin:/usr/local/bin:/home/vagrant/.local/bin:$PATH\" | tr ':' '\\n' | grep -v '^/root' | awk '!seen[$0]++' | paste -sd ':' -); if [ -d /forge-cache ]; then export CARGO_HOME=/forge-cache/cargo GOMODCACHE=/forge-cache/go/pkg/mod PIP_CACHE_DIR=/forge-cache/pip GRADLE_USER_HOME=/forge-cache/gradle; mkdir -p /forge-cache/cargo /forge-cache/go/pkg/mod /forge-cache/pip /forge-cache/gradle; fi; ";

    let clean_cmd = if args.clean {
        "rm -rf /tmp/cargo-target/* /tmp/devforge-target/* /tmp/devforge-frontend-* /tmp/go-cache/* /tmp/build/* 2>/dev/null || true; "
    } else {
        ""
    };

    let ver_info = extract_project_version(project_canonical);
    let app_name = extract_project_name(project_canonical);
    let raw_ver = if !ver_info.raw.is_empty() {
        ver_info.raw.as_str()
    } else {
        "0.1.0"
    };
    let gui_name = if project_canonical.join("src-tauri/Cargo.toml").is_file() {
        extract_project_name(&project_canonical.join("src-tauri"))
    } else {
        format!("{}-gui", app_name)
    };
    let use_nuitka = !args.pyinstaller && args.compiler == PythonCompiler::Nuitka;

    let component = args.component.unwrap_or(if args.test {
        BuildComponent::Test
    } else {
        BuildComponent::All
    });
    let package = args.package.unwrap_or(BuildPackage::All);
    let is_test_mode =
        args.test || component == BuildComponent::Test || args.profile == Some(BuildProfile::Test);

    let linux_script = if is_test_mode {
        match ptype {
            ProjectType::Rust
            | ProjectType::RustTauri
            | ProjectType::RustEgui(_)
            | ProjectType::RustMultiGui(_) => format!(
                "{}mkdir -p /workspace/dist; \
                echo '=== [dev-forge : Linux] Compilando suite de testing para {app_name} ==='; \
                cd /workspace && CARGO_TARGET_DIR=/tmp/cargo-target cargo test --no-run --release; \
                for tb in $(find /tmp/cargo-target/release/deps/ -maxdepth 1 -type f -executable ! -name '*.so' ! -name '*.d' 2>/dev/null); do \
                    tb_base=$(basename \"$tb\"); \
                    if [[ \"$tb_base\" =~ ^{app_name}- ]] || [[ \"$tb_base\" == \"{app_name}\" ]]; then \
                        cp \"$tb\" '/workspace/dist/{app_name}-test-linux.x86_64'; \
                        cp '/workspace/dist/{app_name}-test-linux.x86_64' '/workspace/dist/{app_name}-test-{raw_ver}-linux.x86_64' 2>/dev/null || true; \
                        chmod +x '/workspace/dist/{app_name}-test-'* 2>/dev/null || true; \
                        echo '[dev-forge : Linux] Binario de prueba generado: /workspace/dist/{app_name}-test-linux.x86_64 ({raw_ver})'; \
                        break; \
                    fi; \
                done; \
                if [ ! -f '/workspace/dist/{app_name}-test-linux.x86_64' ]; then \
                    first_test=$(find /tmp/cargo-target/release/deps/ -maxdepth 1 -type f -executable ! -name '*.so' ! -name '*.d' 2>/dev/null | head -n 1); \
                    if [ -n \"$first_test\" ]; then \
                        cp \"$first_test\" '/workspace/dist/{app_name}-test-linux.x86_64'; \
                        cp '/workspace/dist/{app_name}-test-linux.x86_64' '/workspace/dist/{app_name}-test-{raw_ver}-linux.x86_64' 2>/dev/null || true; \
                        chmod +x '/workspace/dist/{app_name}-test-'* 2>/dev/null || true; \
                        echo '[dev-forge : Linux] Binario de prueba generado: /workspace/dist/{app_name}-test-linux.x86_64 ({raw_ver})'; \
                    fi; \
                fi;",
                clean_cmd
            ),
            ProjectType::Go => format!(
                "{}mkdir -p /workspace/dist && cd /workspace; \
                echo '=== [dev-forge : Linux] Compilando suite de testing Go para {app_name} ==='; \
                GOCACHE=/tmp/go-cache go test -c -o '/workspace/dist/{app_name}-test-linux.x86_64' . 2>/dev/null || true; \
                cp '/workspace/dist/{app_name}-test-linux.x86_64' '/workspace/dist/{app_name}-test-{raw_ver}-linux.x86_64' 2>/dev/null || true; \
                chmod +x '/workspace/dist/{app_name}-test-'* 2>/dev/null || true;",
                clean_cmd
            ),
            ProjectType::Python(_) => format!(
                "{}mkdir -p /workspace/dist && cd /workspace; \
                echo '=== [dev-forge : Linux] Verificando tests Python ==='; \
                if command -v pytest >/dev/null 2>&1; then \
                    pytest -q 2>&1 | tee /workspace/dist/test-results-linux.log || true; \
                else \
                    python3 -m unittest discover tests 2>&1 | tee /workspace/dist/test-results-linux.log || true; \
                fi;",
                clean_cmd
            ),
            ProjectType::CCpp => format!(
                "{}mkdir -p /workspace/dist /tmp/build && cd /workspace && cmake -B /tmp/build -S . -G Ninja -DBUILD_TESTING=ON && cmake --build /tmp/build && \
                find /tmp/build -maxdepth 2 -type f -executable \\( -name '*test*' -o -name '*_test' \\) -exec cp {{}} '/workspace/dist/{app_name}-test-linux.x86_64' \\; 2>/dev/null || true; \
                cp '/workspace/dist/{app_name}-test-linux.x86_64' '/workspace/dist/{app_name}-test-{raw_ver}-linux.x86_64' 2>/dev/null || true; \
                chmod +x '/workspace/dist/{app_name}-test-'* 2>/dev/null || true;",
                clean_cmd
            ),
            ProjectType::Java => format!(
                "{}mkdir -p /workspace/dist && cd /workspace; \
                echo '=== [dev-forge : Linux] Compilando tests Java ==='; \
                (gradle testClasses || ./gradlew testClasses || mvn test-compile || true);",
                clean_cmd
            ),
            _ => format!(
                "{}echo '[dev-forge : Linux] Testing no configurado para este tipo de proyecto.';",
                clean_cmd
            ),
        }
    } else {
        match ptype {
            ProjectType::RustMultiGui(details) => {
                let build_cli =
                    component == BuildComponent::All || component == BuildComponent::Cli;
                let build_gui =
                    component == BuildComponent::All || component == BuildComponent::Gui;
                let is_single = package == BuildPackage::Single;
                let target_dir = "/tmp/devforge-target";

                // 1. Verify (or install with --update) linux_apt_deps declared in dev-forge.toml
                let apt_deps = details.all_linux_apt_deps();
                let deps_check = if build_gui && !apt_deps.is_empty() {
                    let pkg_list = apt_deps.join(" ");
                    if args.update {
                        format!(
                            "MISSING_PKGS=''; \
                            for pkg in {pkg_list}; do \
                                dpkg -s \"$pkg\" >/dev/null 2>&1 || MISSING_PKGS=\"$MISSING_PKGS $pkg\"; \
                            done; \
                            if [ -n \"$MISSING_PKGS\" ]; then \
                                echo \"[dev-forge : Linux] Instalando dependencias apt declaradas:$MISSING_PKGS\"; \
                                sudo apt-get update -qq && sudo apt-get install -y -qq --no-install-recommends $MISSING_PKGS; \
                            fi; "
                        )
                    } else {
                        format!(
                            "MISSING_PKGS=''; \
                            for pkg in {pkg_list}; do \
                                dpkg -s \"$pkg\" >/dev/null 2>&1 || MISSING_PKGS=\"$MISSING_PKGS $pkg\"; \
                            done; \
                            if [ -n \"$MISSING_PKGS\" ]; then \
                                echo \"[dev-forge : Linux : AVISO] Faltan paquetes apt en la VM para compilar las GUIs:$MISSING_PKGS\"; \
                                echo \"[dev-forge : Linux : AVISO] Ejecuta 'dev-forge build --update ...' para instalarlos automaticamente.\"; \
                            fi; "
                        )
                    }
                } else {
                    String::new()
                };

                // 2. CLI target build + SHA-256 capture for anti-collision invariant
                let cli_step = if let Some(cli) = details.cli.as_ref() {
                    let cli_bin = &cli.binary;
                    let cli_manifest = &cli.manifest;
                    let cli_suffix = &cli.release_suffix_unix;
                    let canonical_cli_dist =
                        format!("/workspace/dist/{cli_bin}-linux-amd64{cli_suffix}");
                    if build_cli {
                        let cp_canonical = if is_single {
                            String::new()
                        } else {
                            format!("cp '{target_dir}/release/{cli_bin}' '{canonical_cli_dist}'; ")
                        };
                        format!(
                            "echo '=== [dev-forge : Linux] Compilando CLI Rust {cli_bin} ==='; \
                            cd /workspace && CARGO_TARGET_DIR='{target_dir}' cargo build --manifest-path '/workspace/{cli_manifest}' --release || exit 1; \
                            if [ -f '{target_dir}/release/{cli_bin}' ]; then \
                                CLI_HASH=$(sha256sum '{target_dir}/release/{cli_bin}' | awk '{{print $1}}'); \
                                {cp_canonical}\
                                cp '{target_dir}/release/{cli_bin}' '/workspace/dist/{cli_bin}-{raw_ver}-linux-amd64{cli_suffix}' 2>/dev/null || true; \
                                chmod +x '/workspace/dist/{cli_bin}'* 2>/dev/null || true; \
                            else \
                                echo '[dev-forge : Linux : ERROR] No se encontro el binario CLI compilado: {target_dir}/release/{cli_bin}'; \
                                exit 1; \
                            fi; "
                        )
                    } else {
                        format!(
                            "CLI_HASH=''; \
                            if [ -f '{canonical_cli_dist}' ]; then \
                                CLI_HASH=$(sha256sum '{canonical_cli_dist}' | awk '{{print $1}}'); \
                            fi; "
                        )
                    }
                } else {
                    "CLI_HASH=''; ".to_string()
                };

                // 3. Multi-GUI targets (Tauri, egui, Slint, ...)
                let mut gui_steps = String::new();
                if build_gui {
                    for gui in &details.guis {
                        let gui_key = &gui.key;
                        let gui_bin = &gui.binary;
                        let gui_manifest = &gui.manifest;

                        if let (Some(fe_dir), Some(fe_cmd)) =
                            (gui.frontend_dir.as_deref(), gui.frontend_build.as_deref())
                        {
                            let stage_dir = format!("/tmp/devforge-frontend-{gui_key}");
                            gui_steps.push_str(&format!(
                                "echo '=== [dev-forge : Linux] Compilando frontend ({gui_key}) en staging local ==='; \
                                rm -rf '{stage_dir}' && mkdir -p '{stage_dir}' && \
                                tar --exclude=dist -cf - -C '/workspace/{fe_dir}' . | tar -xf - -C '{stage_dir}' && \
                                (cd '{stage_dir}' && \
                                    if [ ! -d node_modules ]; then \
                                        npm ci --no-audit --no-fund || npm install --no-audit --no-fund; \
                                    fi && \
                                    ({fe_cmd} || (rm -rf node_modules && (npm ci --no-audit --no-fund || npm install --no-audit --no-fund) && {fe_cmd})) \
                                ) && \
                                if [ -d '{stage_dir}/dist' ]; then \
                                    rm -rf '/workspace/{fe_dir}/dist' && mkdir -p '/workspace/{fe_dir}/dist' && \
                                    cp -a '{stage_dir}/dist/.' '/workspace/{fe_dir}/dist/'; \
                                fi; "
                            ));
                        }

                        gui_steps.push_str(&format!(
                            "echo '=== [dev-forge : Linux] Compilando GUI {gui_key} ({gui_bin}) ==='; \
                            cd /workspace && CARGO_TARGET_DIR='{target_dir}' cargo build --manifest-path '/workspace/{gui_manifest}' --release || exit 1; \
                            if [ ! -f '{target_dir}/release/{gui_bin}' ]; then \
                                echo '[dev-forge : Linux : ERROR] No se encontro el binario GUI compilado: {target_dir}/release/{gui_bin}'; \
                                exit 1; \
                            fi; \
                            GUI_HASH=$(sha256sum '{target_dir}/release/{gui_bin}' | awk '{{print $1}}'); \
                            if [ -n \"$CLI_HASH\" ] && [ \"$GUI_HASH\" = \"$CLI_HASH\" ]; then \
                                echo '[dev-forge : Linux : ERROR FATAL] Colision SHA-256 detectada entre CLI y GUI {gui_bin}. Abortando recoleccion.'; \
                                exit 1; \
                            fi; \
                            cp '{target_dir}/release/{gui_bin}' '/workspace/dist/{gui_bin}' || exit 1; \
                            chmod +x '/workspace/dist/{gui_bin}'; "
                        ));
                    }
                }

                format!(
                    "{}export APPIMAGE_EXTRACT_AND_RUN=1; export NO_STRIP=1; mkdir -p /workspace/dist; {}{}{}",
                    clean_cmd, deps_check, cli_step, gui_steps
                )
            }
            ProjectType::RustTauri => {
                let build_cli = component == BuildComponent::All || component == BuildComponent::Cli;
                let build_gui = component == BuildComponent::All || component == BuildComponent::Gui;
                let copy_bundles = package == BuildPackage::All || package == BuildPackage::Bundle;
                let is_single = package == BuildPackage::Single;
                let tauri_no_bundle_opt = if package == BuildPackage::Single || package == BuildPackage::Bin { " --no-bundle" } else { "" };

                let cli_step = if build_cli {
                    let cp_canonical = if is_single { String::new() } else { format!("cp '/tmp/cargo-target/release/{app_name}' '/workspace/dist/{app_name}-linux-amd64-cli'; ") };
                    format!(
                        "echo '=== [dev-forge : Linux] Compilando CLI {app_name} ==='; \
                        cd /workspace && CARGO_TARGET_DIR=/tmp/cargo-target cargo build --release; \
                        if [ -f '/tmp/cargo-target/release/{app_name}' ]; then \
                            {cp_canonical}\
                            cp '/tmp/cargo-target/release/{app_name}' '/workspace/dist/{app_name}-{raw_ver}-linux-amd64-cli' 2>/dev/null || true; \
                            chmod +x '/workspace/dist/{app_name}-cli-'* 2>/dev/null || true; \
                        fi; "
                    )
                } else {
                    "".to_string()
                };

                let gui_step = if build_gui {
                    let cp_canonical = if is_single { String::new() } else { format!("cp \"$gb\" '/workspace/dist/{app_name}-gui-portable-linux.x86_64'; ") };
                    let sidecar_prep = if copy_bundles {
                        format!(
                            "if [ -f '/tmp/cargo-target/release/{app_name}' ]; then \
                                mkdir -p src-tauri/bin 2>/dev/null || true; \
                                target_triple=$(rustc -vV | sed -n 's/host: //p'); \
                                cp '/tmp/cargo-target/release/{app_name}' \"src-tauri/bin/{app_name}-$target_triple\" 2>/dev/null || true; \
                            fi; "
                        )
                    } else {
                        "".to_string()
                    };
                    format!(
                        "echo '=== [dev-forge : Linux] Compilando GUI {gui_name} y Bundles ==='; \
                        if ! command -v cargo-tauri >/dev/null 2>&1; then \
                            if command -v cargo-binstall >/dev/null 2>&1; then \
                                cargo-binstall --no-confirm tauri-cli 2>/dev/null || true; \
                            elif command -v npm >/dev/null 2>&1; then \
                                sudo npm install -g @tauri-apps/cli 2>/dev/null || true; \
                            fi; \
                        fi; \
                        {sidecar_prep}\
                        cd /workspace && (if command -v cargo-tauri >/dev/null 2>&1; then cargo tauri build{tauri_no_bundle_opt}; else npx --yes @tauri-apps/cli build{tauri_no_bundle_opt}; fi); \
                        for gb in '/tmp/cargo-target/release/{gui_name}' '/tmp/cargo-target/release/{app_name}-gui' 'src-tauri/target/release/{gui_name}' 'target/release/{gui_name}'; do \
                            if [ -f \"$gb\" ]; then \
                                {cp_canonical}\
                                cp \"$gb\" '/workspace/dist/{app_name}-gui-portable-{raw_ver}-linux.x86_64' 2>/dev/null || true; \
                                chmod +x '/workspace/dist/{app_name}-gui-'* 2>/dev/null || true; \
                                break; \
                            fi; \
                        done; "
                    )
                } else {
                    "".to_string()
                };

                let bundle_step = if build_gui && copy_bundles {
                    format!(
                        "for bf in $(find /tmp/cargo-target/release/bundle/ src-tauri/target/release/bundle/ target/release/bundle/ -type f \\( -name '*.deb' -o -name '*.rpm' -o -name '*.AppImage' \\) 2>/dev/null); do \
                            ext=\"${{bf##*.}}\"; \
                            cp \"$bf\" \"/workspace/dist/{app_name}-{raw_ver}-linux-amd64.$ext\" 2>/dev/null || true; \
                        done"
                    )
                } else {
                    String::new()
                };

                format!(
                    "{}export APPIMAGE_EXTRACT_AND_RUN=1; export NO_STRIP=1; mkdir -p /workspace/dist; {}{}{}",
                    clean_cmd, cli_step, gui_step, bundle_step
                )
            }
            ProjectType::RustEgui(details) => {
                let build_cli = component == BuildComponent::All || component == BuildComponent::Cli;
                let build_gui = component == BuildComponent::All || component == BuildComponent::Gui;
                let is_single = package == BuildPackage::Single;
                let copy_bundles = package != BuildPackage::Single && package != BuildPackage::Bin;
                let gui_bin = &details.gui_bin;
                let gui_pkg_flag = details
                    .gui_package
                    .as_deref()
                    .filter(|_| details.is_workspace)
                    .map(|p| format!(" -p {}", p))
                    .unwrap_or_default();

                let deps_check = if build_gui {
                    "MISSING_PKGS=''; \
                    for pkg in libxkbcommon-dev libwayland-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev libgl1-mesa-dev libegl1-mesa-dev libfontconfig1-dev; do \
                        dpkg -s \"$pkg\" >/dev/null 2>&1 || MISSING_PKGS=\"$MISSING_PKGS $pkg\"; \
                    done; \
                    if [ -n \"$MISSING_PKGS\" ]; then \
                        echo \"[dev-forge : Linux] Instalando dependencias graficas egui faltantes:$MISSING_PKGS\"; \
                        sudo apt-get update -qq && sudo apt-get install -y -qq $MISSING_PKGS; \
                    fi; "
                } else {
                    ""
                };

                let cli_step = if build_cli {
                    if let (Some(cli_pkg), Some(cli_bin)) =
                        (details.cli_package.as_deref(), details.cli_bin.as_deref())
                    {
                        let cp_canonical = if is_single {
                            String::new()
                        } else {
                            format!(
                                "cp '/tmp/cargo-target/release/{cli_bin}' '/workspace/dist/{cli_bin}-linux-amd64-cli'; "
                            )
                        };
                        format!(
                            "echo '=== [dev-forge : Linux] Compilando CLI Rust {cli_bin} ==='; \
                            cd /workspace && CARGO_TARGET_DIR=/tmp/cargo-target cargo build --release -p {cli_pkg} && \
                            if [ -f '/tmp/cargo-target/release/{cli_bin}' ]; then \
                                {cp_canonical}\
                                cp '/tmp/cargo-target/release/{cli_bin}' '/workspace/dist/{cli_bin}-{raw_ver}-linux-amd64-cli' 2>/dev/null || true; \
                                chmod +x '/workspace/dist/{cli_bin}'* 2>/dev/null || true; \
                            fi; "
                        )
                    } else {
                        String::new()
                    }
                } else {
                    String::new()
                };

                let gui_step = if build_gui {
                    let cp_canonical = if is_single {
                        String::new()
                    } else {
                        format!(
                            "cp '/tmp/cargo-target/release/{gui_bin}' '/workspace/dist/{gui_bin}-linux-x86_64'; "
                        )
                    };
                    let bundle_part = if copy_bundles {
                        let deb_pkg_flag = details
                            .gui_package
                            .as_deref()
                            .map(|p| format!(" -p {}", p))
                            .unwrap_or_default();
                        format!(
                            "if command -v cargo-deb >/dev/null 2>&1; then \
                                CARGO_TARGET_DIR=/tmp/cargo-target cargo deb{deb_pkg_flag} --no-build -o '/workspace/dist/{gui_bin}-{raw_ver}-linux-x86_64.deb' 2>/dev/null || true; \
                            fi; \
                            if command -v cargo-generate-rpm >/dev/null 2>&1; then \
                                CARGO_TARGET_DIR=/tmp/cargo-target cargo generate-rpm -o '/workspace/dist/{gui_bin}-{raw_ver}-linux-x86_64.rpm' 2>/dev/null || true; \
                            fi; \
                            if command -v appimagetool >/dev/null 2>&1; then \
                                rm -rf '/tmp/appdir-{gui_bin}' && mkdir -p '/tmp/appdir-{gui_bin}/usr/bin' && \
                                cp '/tmp/cargo-target/release/{gui_bin}' '/tmp/appdir-{gui_bin}/usr/bin/{gui_bin}' && \
                                printf '[Desktop Entry]\\nName={gui_bin}\\nExec={gui_bin}\\nType=Application\\nCategories=Development;\\n' > '/tmp/appdir-{gui_bin}/{gui_bin}.desktop' && \
                                printf '#!/bin/sh\\nexec \"$(dirname \"$0\")/usr/bin/{gui_bin}\" \"$@\"\\n' > '/tmp/appdir-{gui_bin}/AppRun' && \
                                chmod +x '/tmp/appdir-{gui_bin}/AppRun' '/tmp/appdir-{gui_bin}/usr/bin/{gui_bin}' && \
                                APPIMAGE_EXTRACT_AND_RUN=1 ARCH=x86_64 appimagetool '/tmp/appdir-{gui_bin}' '/workspace/dist/{gui_bin}-{raw_ver}-linux-x86_64.AppImage' 2>/dev/null || true; \
                            fi; "
                        )
                    } else {
                        String::new()
                    };
                    format!(
                        "echo '=== [dev-forge : Linux] Compilando GUI Rust egui/eframe ({gui_bin}) ==='; \
                        cd /workspace && CARGO_TARGET_DIR=/tmp/cargo-target cargo build --release{gui_pkg_flag} && \
                        if [ -f '/tmp/cargo-target/release/{gui_bin}' ]; then \
                            {cp_canonical}\
                            cp '/tmp/cargo-target/release/{gui_bin}' '/workspace/dist/{gui_bin}-{raw_ver}-linux-x86_64' 2>/dev/null || true; \
                            chmod +x '/workspace/dist/{gui_bin}'* 2>/dev/null || true; \
                            {bundle_part}\
                        else \
                            echo '[dev-forge : Linux : ERROR] No se encontro el binario GUI compilado: /tmp/cargo-target/release/{gui_bin}'; \
                            exit 1; \
                        fi;"
                    )
                } else {
                    String::new()
                };

                format!(
                    "{}mkdir -p /workspace/dist && {}{}{}",
                    clean_cmd, deps_check, cli_step, gui_step
                )
            }
            ProjectType::Rust => {
                if component == BuildComponent::Gui {
                    format!(
                        "{}echo '[dev-forge : Linux] GUI no aplicable para proyecto Rust estándar.';",
                        clean_cmd
                    )
                } else {
                    let cp_canonical = if package == BuildPackage::Single { String::new() } else { format!("cp '/tmp/cargo-target/release/{app_name}' '/workspace/dist/{app_name}-linux-amd64-cli'; ") };
                    format!(
                        "{}mkdir -p /workspace/dist && cd /workspace && CARGO_TARGET_DIR=/tmp/cargo-target cargo build --release && \
                        if [ -f '/tmp/cargo-target/release/{app_name}' ]; then \
                            {cp_canonical}\
                            cp '/tmp/cargo-target/release/{app_name}' '/workspace/dist/{app_name}-{raw_ver}-linux-amd64-cli' 2>/dev/null || true; \
                            chmod +x '/workspace/dist/{app_name}-cli-'* 2>/dev/null || true; \
                        fi",
                        clean_cmd
                    )
                }
            }
            ProjectType::Python(details) => {
                let py_standalone = if use_nuitka {
                    format!(
                        "if command -v nuitka >/dev/null 2>&1; then nuitka --standalone --onefile --output-dir=/tmp/nuitka-out --product-version={} --assume-yes-for-downloads main.py -o {}-linux-amd64-cli && mkdir -p /workspace/dist && cp /tmp/nuitka-out/{}-linux-amd64-cli /workspace/dist/ && cp /workspace/dist/{}-linux-amd64-cli /workspace/dist/{}-{}-linux-amd64-cli; else pyinstaller --clean -F --name {}-linux-amd64-cli main.py --distpath /workspace/dist/ && cp /workspace/dist/{}-linux-amd64-cli /workspace/dist/{}-{}-linux-amd64-cli; fi",
                        ver_info.wix, app_name, app_name, app_name, app_name, raw_ver, app_name, app_name, app_name, raw_ver
                    )
                } else {
                    format!(
                        "pyinstaller --clean -F --name {}-linux-amd64-cli main.py --distpath /workspace/dist/ && cp /workspace/dist/{}-linux-amd64-cli /workspace/dist/{}-{}-linux-amd64-cli",
                        app_name, app_name, app_name, raw_ver
                    )
                };
                match details.manager {
                    PythonManager::Uv => format!(
                        "{}cd /workspace && if [ -f main.py ]; then {}; else uv build --out-dir /workspace/dist/; fi",
                        clean_cmd, py_standalone
                    ),
                    PythonManager::Poetry => format!(
                        "{}cd /workspace && if [ -f main.py ]; then {}; else poetry build && cp -r dist/* /workspace/dist/; fi",
                        clean_cmd, py_standalone
                    ),
                    PythonManager::Pipenv => format!(
                        "{}cd /workspace && if [ -f main.py ]; then {}; else pipenv run python3 -m build -o /workspace/dist/; fi",
                        clean_cmd, py_standalone
                    ),
                    PythonManager::Pip => {
                        if details.is_multipython {
                            format!("{}cd /workspace && tox", clean_cmd)
                        } else {
                            format!(
                                "{}cd /workspace && if [ -f main.py ]; then {}; else python3 -m build -o /workspace/dist/ 2>/dev/null || python3 -m pip wheel . -w /workspace/dist/; fi",
                                clean_cmd, py_standalone
                            )
                        }
                    }
                }
            }
            ProjectType::Java => format!(
                "{}cd /workspace && chmod +x ./gradlew 2>/dev/null || true; (if [ -f ./gradlew ]; then ./gradlew build; elif [ -f pom.xml ]; then mvn package; else gradle build; fi) && find build/libs/ target/ -name '*.jar' ! -name '*-plain.jar' -exec cp {{}} /workspace/dist/ \\; 2>/dev/null || true",
                clean_cmd
            ),
            ProjectType::Go => format!(
                "{}mkdir -p /workspace/dist && cd /workspace && (GOCACHE=/tmp/go-cache go build -o '/workspace/dist/{app_name}-linux-amd64-cli' . 2>/dev/null || GOCACHE=/tmp/go-cache go build -o '/workspace/dist/{app_name}-linux-amd64-cli' ./...) && cp '/workspace/dist/{app_name}-linux-amd64-cli' '/workspace/dist/{app_name}-{raw_ver}-linux-amd64-cli' 2>/dev/null || true; chmod +x '/workspace/dist/{app_name}-cli-'* 2>/dev/null || true",
                clean_cmd
            ),
            ProjectType::Node => format!(
                "{}cd /workspace && (npm run build || yarn build || pnpm build) && cp -r dist/* build/* /workspace/dist/ 2>/dev/null || true",
                clean_cmd
            ),
            ProjectType::CCpp => format!(
                "{}rm -rf /tmp/build && mkdir -p /tmp/build /workspace/dist && cd /workspace && cmake -B /tmp/build -S . -G Ninja && cmake --build /tmp/build && find /tmp/build -maxdepth 2 -type f -executable ! -name '*.ninja*' ! -name '*.cmake' -exec cp {{}} '/workspace/dist/{app_name}-linux-amd64-cli' \\; 2>/dev/null || true; cp '/workspace/dist/{app_name}-linux-amd64-cli' '/workspace/dist/{app_name}-{raw_ver}-linux-amd64-cli' 2>/dev/null || true; chmod +x '/workspace/dist/{app_name}-cli-'* 2>/dev/null || true",
                clean_cmd
            ),
            ProjectType::Generic => format!(
                "{}cd /workspace && if [ -f ./build.sh ]; then bash ./build.sh; elif [ -f ./Makefile ]; then make; fi",
                clean_cmd
            ),
        }
    };

    let macos_script = if is_test_mode {
        match ptype {
            ProjectType::Rust
            | ProjectType::RustTauri
            | ProjectType::RustEgui(_)
            | ProjectType::RustMultiGui(_) => format!(
                "echo '=== [dev-forge : macOS] Compilando suite de testing macOS para {app_name} ==='; \
                mkdir -p /workspace/dist; \
                cd /workspace; \
                rustup target add x86_64-apple-darwin aarch64-apple-darwin 2>/dev/null || true; \
                CARGO_TARGET_DIR=/tmp/cargo-target cargo test --target x86_64-apple-darwin --no-run --release 2>/dev/null || true; \
                for tb in $(find /tmp/cargo-target/x86_64-apple-darwin/release/deps/ -maxdepth 1 -type f -executable ! -name '*.so' ! -name '*.d' 2>/dev/null); do \
                    tb_base=$(basename \"$tb\"); \
                    if [[ \"$tb_base\" =~ ^{app_name}- ]] || [[ \"$tb_base\" == \"{app_name}\" ]]; then \
                        cp \"$tb\" '/workspace/dist/{app_name}-test-darwin.x86_64'; \
                        cp '/workspace/dist/{app_name}-test-darwin.x86_64' '/workspace/dist/{app_name}-test-{raw_ver}-darwin.x86_64' 2>/dev/null || true; \
                        chmod +x '/workspace/dist/{app_name}-test-'* 2>/dev/null || true; \
                        echo '[dev-forge : macOS] Binario de prueba generado: /workspace/dist/{app_name}-test-darwin.x86_64 ({raw_ver})'; \
                        break; \
                    fi; \
                done;"
            ),
            ProjectType::Go => format!(
                "mkdir -p /workspace/dist && cd /workspace; \
                echo '=== [dev-forge : macOS] Compilando suite de testing Go para Darwin ==='; \
                GOCACHE=/tmp/go-cache GOOS=darwin GOARCH=amd64 go test -c -o '/workspace/dist/{app_name}-test-darwin.x86_64' . 2>/dev/null || true; \
                cp '/workspace/dist/{app_name}-test-darwin.x86_64' '/workspace/dist/{app_name}-test-{raw_ver}-darwin.x86_64' 2>/dev/null || true; \
                chmod +x '/workspace/dist/{app_name}-test-'* 2>/dev/null || true;"
            ),
            _ => "echo '[dev-forge : macOS] Compilación de test para macOS omitida para este proyecto.';".to_string(),
        }
    } else if component == BuildComponent::Gui {
        "echo '[dev-forge : macOS : AVISO] Los paquetes GUI nativos de macOS (.app/.dmg) requieren frameworks de Cocoa/WebKit y un entorno de compilación macOS nativo. Compilación GUI omitida.';".to_string()
    } else {
        match ptype {
            ProjectType::Rust
            | ProjectType::RustTauri
            | ProjectType::RustEgui(_)
            | ProjectType::RustMultiGui(_) => format!(
                "echo '=== [dev-forge : macOS] Compilando binarios Darwin Mach-O para {app_name} ==='; \
                mkdir -p /workspace/dist; \
                if [ -f /workspace/build/Dockerfile.osxcross ]; then \
                    OSXCROSS_DOCKER='/workspace/build/Dockerfile.osxcross'; \
                elif [ -f /workspace/Dockerfile.osxcross ]; then \
                    OSXCROSS_DOCKER='/workspace/Dockerfile.osxcross'; \
                else \
                    mkdir -p /tmp/osxcross-build && cat << 'EOF_DOCKER' > /tmp/osxcross-build/Dockerfile\n\
FROM crazymax/osxcross:latest-ubuntu AS osxcross\n\
FROM rust:latest\n\
RUN apt-get update && apt-get install -y --no-install-recommends clang llvm lld libc6-dev && rm -rf /var/lib/apt/lists/*\n\
COPY --from=osxcross /osxcross /osxcross\n\
RUN rustup target add x86_64-apple-darwin aarch64-apple-darwin\n\
ENV PATH=\"/osxcross/bin:$PATH\" LD_LIBRARY_PATH=\"/osxcross/lib:$LD_LIBRARY_PATH\"\n\
ENV CARGO_TARGET_X86_64_APPLE_DARWIN_LINKER=o64-clang CC_x86_64_apple_darwin=o64-clang CXX_x86_64_apple_darwin=o64-clang++\n\
ENV CARGO_TARGET_AARCH64_APPLE_DARWIN_LINKER=oa64-clang CC_aarch64_apple_darwin=oa64-clang CXX_aarch64_apple_darwin=oa64-clang++\n\
WORKDIR /src\n\
EOF_DOCKER\n\
                    OSXCROSS_DOCKER='/tmp/osxcross-build/Dockerfile'; \
                fi; \
                echo '[dev-forge : macOS] Compilando mediante contenedor osxcross ('\"$OSXCROSS_DOCKER\"')...'; \
                cd /workspace; \
                sudo docker build -t forge-osxcross -f \"$OSXCROSS_DOCKER\" . && \
                sudo docker run --rm -v /workspace:/src -v /tmp/cargo-target:/src/target forge-osxcross cargo build --target x86_64-apple-darwin --release || true; \
                sudo docker run --rm -v /workspace:/src -v /tmp/cargo-target:/src/target forge-osxcross cargo build --target aarch64-apple-darwin --release || true; \
                for f in '/tmp/cargo-target/x86_64-apple-darwin/release/{app_name}' '/workspace/target/x86_64-apple-darwin/release/{app_name}'; do \
                    if [ -f \"$f\" ]; then \
                        cp \"$f\" '/workspace/dist/{app_name}-cli-darwin.x86_64'; \
                        cp '/workspace/dist/{app_name}-cli-darwin.x86_64' '/workspace/dist/{app_name}-cli-{raw_ver}-darwin.x86_64' 2>/dev/null || true; \
                        chmod +x '/workspace/dist/{app_name}-cli-'* 2>/dev/null || true; \
                        echo '[dev-forge : macOS] Generado: /workspace/dist/{app_name}-cli-darwin.x86_64 ({raw_ver})'; \
                        break; \
                    fi; \
                done; \
                for f in '/tmp/cargo-target/aarch64-apple-darwin/release/{app_name}' '/workspace/target/aarch64-apple-darwin/release/{app_name}'; do \
                    if [ -f \"$f\" ]; then \
                        cp \"$f\" '/workspace/dist/{app_name}-cli-darwin.aarch64'; \
                        cp '/workspace/dist/{app_name}-cli-darwin.aarch64' '/workspace/dist/{app_name}-cli-{raw_ver}-darwin.aarch64' 2>/dev/null || true; \
                        chmod +x '/workspace/dist/{app_name}-cli-'* 2>/dev/null || true; \
                        echo '[dev-forge : macOS] Generado: /workspace/dist/{app_name}-cli-darwin.aarch64 ({raw_ver})'; \
                        break; \
                    fi; \
                done; \
                if [ \"{ptype:?}\" = \"RustTauri\" ]; then \
                    echo '[dev-forge : macOS : INFO] Binarios CLI Mach-O compilados para macOS. Los instaladores GUI nativos (.dmg/.app) requieren un entorno macOS nativo con Cocoa/WebKit.'; \
                fi;"
            ),
            ProjectType::Go => format!(
                "echo '=== [dev-forge : macOS] Compilando binarios Go Darwin para {app_name} ==='; \
                mkdir -p /workspace/dist && cd /workspace; \
                GOCACHE=/tmp/go-cache GOOS=darwin GOARCH=amd64 go build -o '/workspace/dist/{app_name}-cli-darwin.x86_64' . 2>/dev/null || true; \
                cp '/workspace/dist/{app_name}-cli-darwin.x86_64' '/workspace/dist/{app_name}-cli-{raw_ver}-darwin.x86_64' 2>/dev/null || true; \
                GOCACHE=/tmp/go-cache GOOS=darwin GOARCH=arm64 go build -o '/workspace/dist/{app_name}-cli-darwin.aarch64' . 2>/dev/null || true; \
                cp '/workspace/dist/{app_name}-cli-darwin.aarch64' '/workspace/dist/{app_name}-cli-{raw_ver}-darwin.aarch64' 2>/dev/null || true; \
                chmod +x /workspace/dist/{app_name}-cli-darwin.* 2>/dev/null || true;"
            ),
            _ => "echo '[dev-forge : macOS] Compilación para macOS omitida para este tipo de proyecto.';".to_string(),
        }
    };

    let mut parts: Vec<&str> = vec![&mount_prefix];
    if build_linux && !linux_script.is_empty() {
        parts.push(&linux_script);
    }
    if build_macos && !macos_script.is_empty() {
        parts.push(&macos_script);
    }

    let full_script = join_bash_commands(&parts);
    validate_bash_syntax_failfast(&full_script, "forge-linux (Linux/macOS)")?;

    log_info("Ejecutando proceso de compilacion remota aislada...");
    let success = run_vagrant_streaming(&["ssh", "forge-linux", "-c", &full_script], envs)?;
    let _ = run_vagrant_streaming(
        &[
            "ssh",
            "forge-linux",
            "-c",
            "if mountpoint -q /workspace; then sudo umount /workspace 2>/dev/null || sudo umount -l /workspace 2>/dev/null || true; fi",
        ],
        envs,
    );

    if !args.keep_vm {
        log_info("Liberando memoria del host (apagando forge-linux)...");
        let _ = run_vagrant_streaming(&["halt", "forge-linux"], envs);
    }

    if !success {
        anyhow::bail!("Fallo en la compilacion en forge-linux");
    }

    Ok(())
}

fn build_on_windows(
    project_canonical: &Path,
    ptype: &ProjectType,
    args: &BuildArgs,
    envs: &[(&str, &str)],
) -> Result<()> {
    ensure_mutual_exclusion("forge-windows")?;
    log_info("Preparando entorno de compilacion en 'forge-windows'...");
    let mut up_args = vec!["up", "forge-windows"];
    if args.update {
        up_args.push("--provision");
    }
    run_vagrant_streaming(&up_args, envs)?;

    // Attach transient shared folder for dynamic workspace mounting
    let _ = crate::vbox::vbox_command()
        .args([
            "sharedfolder",
            "remove",
            "FORGE-WINDOWS",
            "--name",
            "workspace",
            "--transient",
        ])
        .output();
    let _ = crate::vbox::vbox_command()
        .args([
            "sharedfolder",
            "add",
            "FORGE-WINDOWS",
            "--name",
            "workspace",
            "--hostpath",
            &project_canonical.to_string_lossy(),
            "--transient",
        ])
        .output();

    let link_ps = "if (Test-Path C:\\workspace) { cmd /c rmdir C:\\workspace 2>$null; Remove-Item -Force -Recurse C:\\workspace 2>$null }; cmd /c \"mklink /D C:\\workspace \\\\VBoxSvr\\workspace\" ; ";

    let clean_ps = if args.clean {
        "if (Test-Path C:\\target) { Remove-Item -Recurse -Force C:\\target 2>$null }; "
    } else {
        ""
    };

    let defender_bypass = "Set-MpPreference -DisableRealtimeMonitoring $true -DisableBehaviorMonitoring $true -DisableIOAVProtection $true -DisableScriptScanning $true -ErrorAction SilentlyContinue; ";
    let clean_legacy = "if (Test-Path C:\\workspace\\dist) { Get-ChildItem -Path C:\\workspace\\dist -Filter '*-amd64*' -ErrorAction SilentlyContinue | Remove-Item -Force }; ";
    let path_init =
        "$env:PATH = \"$env:USERPROFILE\\.cargo\\bin;C:\\Users\\vagrant\\.cargo\\bin;$env:PATH\"; ";
    let vs_shell_init = "if (Test-Path 'C:\\Program Files (x86)\\Microsoft Visual Studio\\2022\\BuildTools\\Common7\\Tools\\Launch-VsDevShell.ps1') { & 'C:\\Program Files (x86)\\Microsoft Visual Studio\\2022\\BuildTools\\Common7\\Tools\\Launch-VsDevShell.ps1' -Arch amd64 -HostArch amd64 | Out-Null }; ";
    let mem_tuning =
        "$env:CARGO_BUILD_JOBS = '1'; $env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = '1'; ";
    let cache_init = "if (Test-Path C:\\forge-cache) { $env:CARGO_HOME='C:\\forge-cache\\cargo'; $env:GOMODCACHE='C:\\forge-cache\\go\\pkg\\mod'; $env:PIP_CACHE_DIR='C:\\forge-cache\\pip'; $env:GRADLE_USER_HOME='C:\\forge-cache\\gradle'; New-Item -ItemType Directory -Path C:\\forge-cache\\cargo, C:\\forge-cache\\go\\pkg\\mod, C:\\forge-cache\\pip, C:\\forge-cache\\gradle -Force | Out-Null }; ";
    let init_prefix = format!(
        "{}{}{}{}{}{}{}",
        defender_bypass, clean_legacy, path_init, mem_tuning, link_ps, clean_ps, cache_init
    );

    let ver_info = extract_project_version(project_canonical);
    let app_name = extract_project_name(project_canonical);
    let raw_ver = if !ver_info.raw.is_empty() {
        ver_info.raw.as_str()
    } else {
        "0.1.0"
    };
    let gui_name = if project_canonical.join("src-tauri/Cargo.toml").is_file() {
        extract_project_name(&project_canonical.join("src-tauri"))
    } else {
        format!("{}-gui", app_name)
    };
    let use_nuitka = !args.pyinstaller && args.compiler == PythonCompiler::Nuitka;

    let component = args.component.unwrap_or(if args.test {
        BuildComponent::Test
    } else {
        BuildComponent::All
    });
    let package = args.package.unwrap_or(BuildPackage::All);
    let is_test_mode =
        args.test || component == BuildComponent::Test || args.profile == Some(BuildProfile::Test);

    let build_ps = if is_test_mode {
        match ptype {
            ProjectType::Rust
            | ProjectType::RustTauri
            | ProjectType::RustEgui(_)
            | ProjectType::RustMultiGui(_) => format!(
                "{}Set-Location C:\\workspace; $env:CARGO_TARGET_DIR='C:\\target'; \
                if (-not (Test-Path C:\\workspace\\dist)) {{ New-Item -ItemType Directory -Path C:\\workspace\\dist -Force | Out-Null }}; \
                Write-Host '=== [dev-forge : Windows] Compilando suite de testing para {app_name} ==='; \
                cargo test --no-run --release; \
                $testBin = Get-ChildItem -Path C:\\target\\release\\deps -Filter '*.exe' -ErrorAction SilentlyContinue | Where-Object {{ $_.Name -like '{app_name}-*.exe' }} | Select-Object -First 1; \
                if (-not $testBin) {{ $testBin = Get-ChildItem -Path C:\\target\\release\\deps -Filter '*.exe' -ErrorAction SilentlyContinue | Select-Object -First 1 }}; \
                if ($testBin) {{ \
                    Copy-Item $testBin.FullName 'C:\\workspace\\dist\\{app_name}-test-windows.x86_64.exe' -Force; \
                    Copy-Item 'C:\\workspace\\dist\\{app_name}-test-windows.x86_64.exe' 'C:\\workspace\\dist\\{app_name}-test-{raw_ver}-windows.x86_64.exe' -Force; \
                    Write-Host \"[dev-forge : Windows] Binario de prueba generado: C:\\workspace\\dist\\{app_name}-test-windows.x86_64.exe ({raw_ver})\"; \
                }}",
                init_prefix
            ),
            ProjectType::Go => format!(
                "{}Set-Location C:\\workspace; if (-not (Test-Path C:\\workspace\\dist)) {{ New-Item -ItemType Directory -Path C:\\workspace\\dist -Force | Out-Null }}; \
                Write-Host '=== [dev-forge : Windows] Compilando suite de testing Go para {app_name} ==='; \
                go test -c -o 'C:\\workspace\\dist\\{app_name}-test-windows.x86_64.exe' . ; \
                Copy-Item 'C:\\workspace\\dist\\{app_name}-test-windows.x86_64.exe' 'C:\\workspace\\dist\\{app_name}-test-{raw_ver}-windows.x86_64.exe' -Force",
                init_prefix
            ),
            ProjectType::Python(_) => format!(
                "{}Set-Location C:\\workspace; if (-not (Test-Path C:\\workspace\\dist)) {{ New-Item -ItemType Directory -Path C:\\workspace\\dist -Force | Out-Null }}; \
                Write-Host '=== [dev-forge : Windows] Verificando tests Python ==='; \
                python -m unittest discover tests 2>&1 | Tee-Object C:\\workspace\\dist\\test-results-windows.log",
                init_prefix
            ),
            _ => format!(
                "{}Set-Location C:\\workspace; Write-Host '[dev-forge : Windows] Testing no configurado para este tipo de proyecto.'",
                init_prefix
            ),
        }
    } else {
        match ptype {
            ProjectType::RustMultiGui(details) => {
                let build_cli =
                    component == BuildComponent::All || component == BuildComponent::Cli;
                let build_gui =
                    component == BuildComponent::All || component == BuildComponent::Gui;
                let is_single = package == BuildPackage::Single;

                let cli_part = if let Some(cli) = details.cli.as_ref() {
                    let cli_bin = &cli.binary;
                    let cli_manifest_win = cli.manifest.replace('/', "\\");
                    let canonical_cli_dist =
                        format!("C:\\workspace\\dist\\{cli_bin}-windows-amd64.exe");
                    if build_cli {
                        let cp_canonical = if is_single {
                            String::new()
                        } else {
                            format!(
                                "Copy-Item 'C:\\target\\release\\{cli_bin}.exe' '{canonical_cli_dist}' -Force; "
                            )
                        };
                        format!(
                            "Write-Host '=== [dev-forge : Windows] Compilando CLI Rust {cli_bin} ===' -ForegroundColor Cyan; \
                            cargo build --manifest-path 'C:\\workspace\\{cli_manifest_win}' --release; \
                            if ($LASTEXITCODE -ne 0 -or -not (Test-Path 'C:\\target\\release\\{cli_bin}.exe')) {{ \
                                Write-Error '[dev-forge : Windows : ERROR] No se encontro C:\\target\\release\\{cli_bin}.exe'; \
                                exit 1; \
                            }}; \
                            $cliHash = (Get-FileHash 'C:\\target\\release\\{cli_bin}.exe' -Algorithm SHA256).Hash; \
                            {cp_canonical}\
                            Copy-Item 'C:\\target\\release\\{cli_bin}.exe' 'C:\\workspace\\dist\\{cli_bin}-{raw_ver}-windows-amd64.exe' -Force; "
                        )
                    } else {
                        format!(
                            "$cliHash = if (Test-Path '{canonical_cli_dist}') {{ (Get-FileHash '{canonical_cli_dist}' -Algorithm SHA256).Hash }} else {{ '' }}; "
                        )
                    }
                } else {
                    "$cliHash = ''; ".to_string()
                };

                let mut gui_parts = String::new();
                if build_gui {
                    for gui in &details.guis {
                        let gui_key = &gui.key;
                        let gui_bin = &gui.binary;
                        let gui_manifest_win = gui.manifest.replace('/', "\\");

                        if let (Some(fe_dir), Some(fe_cmd)) =
                            (gui.frontend_dir.as_deref(), gui.frontend_build.as_deref())
                        {
                            let fe_dir_win = fe_dir.replace('/', "\\");
                            gui_parts.push_str(&format!(
                                "Write-Host '=== [dev-forge : Windows] Compilando frontend ({gui_key}) en staging local ===' -ForegroundColor Cyan; \
                                $localUi = \"$env:TEMP\\devforge-frontend-{gui_key}\"; \
                                if (Test-Path $localUi) {{ Remove-Item -Recurse -Force $localUi 2>$null }}; \
                                New-Item -ItemType Directory -Path $localUi -Force | Out-Null; \
                                robocopy 'C:\\workspace\\{fe_dir_win}' $localUi /E /XD node_modules dist /NFL /NDL /NJH /NJS /NC /NS | Out-Null; \
                                Push-Location $localUi; \
                                if (-not (Test-Path 'node_modules')) {{ npm ci --no-audit --no-fund 2>&1 | Out-Host; if ($LASTEXITCODE -ne 0) {{ npm install --no-audit --no-fund 2>&1 | Out-Host }} }}; \
                                {fe_cmd} 2>&1 | Out-Host; \
                                if ($LASTEXITCODE -ne 0) {{ Pop-Location; Write-Error '[dev-forge : Windows : ERROR] Fallo la compilacion del frontend ({gui_key})'; exit 1 }}; \
                                Pop-Location; \
                                if (Test-Path \"$localUi\\dist\") {{ \
                                    if (-not (Test-Path 'C:\\workspace\\{fe_dir_win}\\dist')) {{ New-Item -ItemType Directory -Path 'C:\\workspace\\{fe_dir_win}\\dist' -Force | Out-Null }}; \
                                    Copy-Item -Path \"$localUi\\dist\\*\" -Destination 'C:\\workspace\\{fe_dir_win}\\dist' -Recurse -Force; \
                                }}; "
                            ));
                        }

                        let tauri_env = if gui_key == "tauri" {
                            "$env:DISABLE_WINRES = '1'; $env:NO_STRIP = 'true'; "
                        } else {
                            ""
                        };

                        gui_parts.push_str(&format!(
                            "Write-Host '=== [dev-forge : Windows] Compilando GUI {gui_key} ({gui_bin}) ===' -ForegroundColor Cyan; \
                            {tauri_env}\
                            cargo build --manifest-path 'C:\\workspace\\{gui_manifest_win}' --release; \
                            if ($LASTEXITCODE -ne 0 -or -not (Test-Path 'C:\\target\\release\\{gui_bin}.exe')) {{ \
                                Write-Error '[dev-forge : Windows : ERROR] No se encontro C:\\target\\release\\{gui_bin}.exe'; \
                                exit 1; \
                            }}; \
                            $guiHash = (Get-FileHash 'C:\\target\\release\\{gui_bin}.exe' -Algorithm SHA256).Hash; \
                            if ($cliHash -and ($guiHash -eq $cliHash)) {{ \
                                Write-Error '[dev-forge : Windows : ERROR FATAL] Colision SHA-256 detectada entre CLI y GUI {gui_bin}. Abortando recoleccion.'; \
                                exit 1; \
                            }}; \
                            Copy-Item 'C:\\target\\release\\{gui_bin}.exe' 'C:\\workspace\\dist\\{gui_bin}.exe' -Force; "
                        ));
                    }
                }

                format!(
                    "{}Set-Location C:\\workspace; $env:CARGO_TARGET_DIR='C:\\target'; \
                    if (-not (Test-Path C:\\workspace\\dist)) {{ New-Item -ItemType Directory -Path C:\\workspace\\dist -Force | Out-Null }}; {}{}",
                    init_prefix, cli_part, gui_parts
                )
            }
            ProjectType::RustTauri => {
                let build_cli =
                    component == BuildComponent::All || component == BuildComponent::Cli;
                let build_gui =
                    component == BuildComponent::All || component == BuildComponent::Gui;
                let is_single = package == BuildPackage::Single;
                let tauri_no_bundle_opt = if package == BuildPackage::Single || package == BuildPackage::Bin { " --no-bundle" } else { "" };

                let cli_part = if build_cli {
                    let cp_canonical = if is_single { String::new() } else { format!("Copy-Item 'C:\\target\\release\\{app_name}.exe' 'C:\\workspace\\dist\\{app_name}-windows-amd64.exe' -Force; ") };
                    format!(
                        "cargo build --release; \
                        if (Test-Path 'C:\\target\\release\\{app_name}.exe') {{ \
                            {cp_canonical}\
                            Copy-Item 'C:\\target\\release\\{app_name}.exe' 'C:\\workspace\\dist\\{app_name}-{raw_ver}-windows-amd64.exe' -Force; \
                        }}; "
                    )
                } else {
                    "".to_string()
                };

                let gui_part = if build_gui {
                    let copy_bundles_ps = if package == BuildPackage::All || package == BuildPackage::Bundle {
                        format!(
                            "@('src-tauri\\target\\release\\bundle', 'target\\release\\bundle', 'C:\\target\\release\\bundle') | ForEach-Object {{ if (Test-Path $_) {{ Get-ChildItem -Path $_ -Recurse -File | ForEach-Object {{ if ($_.Extension -eq '.msi') {{ Copy-Item $_.FullName 'C:\\workspace\\dist\\{app_name}-{raw_ver}-windows-amd64.msi' -Force }} elseif ($_.Name -like '*-setup.exe') {{ Copy-Item $_.FullName 'C:\\workspace\\dist\\{app_name}-{raw_ver}-windows-amd64-setup.exe' -Force }} }} }} }}; "
                        )
                    } else {
                        String::new()
                    };
                    let cp_canonical = if is_single { String::new() } else { format!("Copy-Item $guiSource 'C:\\workspace\\dist\\{app_name}-gui-portable-windows.x86_64.exe' -Force; ") };

                    format!(
                        "$frontendDir = $null; \
                        if (Test-Path 'C:\\workspace\\ui\\package.json') {{ $frontendDir = 'C:\\workspace\\ui' }} \
                        elseif (Test-Path 'C:\\workspace\\frontend\\package.json') {{ $frontendDir = 'C:\\workspace\\frontend' }} \
                        elseif (Test-Path 'C:\\workspace\\package.json') {{ $frontendDir = 'C:\\workspace' }}; \
                        if ($frontendDir) {{ \
                            Write-Host '[dev-forge : Windows] Compilando frontend web para la aplicacion GUI...' -ForegroundColor Cyan; \
                            $localUi = \"$env:TEMP\\build_ui\"; \
                            if (Test-Path $localUi) {{ Remove-Item -Recurse -Force $localUi 2>$null }}; \
                            Copy-Item -Path $frontendDir -Destination $localUi -Recurse -Force; \
                            Push-Location $localUi; \
                            if (Get-Command npm.cmd -ErrorAction SilentlyContinue) {{ npm run build 2>&1 | Out-Host }} \
                            elseif (Get-Command npm -ErrorAction SilentlyContinue) {{ npm run build 2>&1 | Out-Host }}; \
                            Pop-Location; \
                            if (Test-Path \"$localUi\\dist\") {{ \
                                if (-not (Test-Path \"$frontendDir\\dist\")) {{ New-Item -ItemType Directory -Path \"$frontendDir\\dist\" -Force | Out-Null }}; \
                                Copy-Item -Path \"$localUi\\dist\\*\" -Destination \"$frontendDir\\dist\" -Recurse -Force; \
                            }}; \
                        }}; \
                        $env:DISABLE_WINRES = '1'; \
                        $env:NO_STRIP = 'true'; \
                        if (Test-Path 'C:\\target\\release\\{app_name}.exe') {{ \
                            if (-not (Test-Path 'C:\\workspace\\src-tauri\\bin')) {{ New-Item -ItemType Directory -Path 'C:\\workspace\\src-tauri\\bin' -Force | Out-Null }}; \
                            $targetTriple = (& rustc -vV | Select-String 'host:').ToString().Split(':')[1].Trim(); \
                            Copy-Item -Path 'C:\\target\\release\\{app_name}.exe' -Destination \"C:\\workspace\\src-tauri\\bin\\{app_name}-$targetTriple.exe\" -Force -ErrorAction SilentlyContinue; \
                        }}; \
                        $tauriBuildSuccess = $false; \
                        if (Get-Command cargo-tauri.exe -ErrorAction SilentlyContinue) {{ \
                            Write-Host '[dev-forge : Windows] Ejecutando cargo-tauri build...' -ForegroundColor Cyan; \
                            cargo tauri build{tauri_no_bundle_opt} 2>&1 | Out-Host; \
                            if ($LASTEXITCODE -eq 0) {{ $tauriBuildSuccess = $true }}; \
                        }}; \
                        if (-not $tauriBuildSuccess) {{ \
                            if (Test-Path 'C:\\workspace\\src-tauri\\Cargo.toml') {{ \
                                Write-Host '[dev-forge : Windows] Compilando crate GUI en src-tauri mediante Cargo...' -ForegroundColor Cyan; \
                                cargo build --release --manifest-path 'C:\\workspace\\src-tauri\\Cargo.toml' 2>&1 | Out-Host; \
                            }} else {{ \
                                cargo build --release 2>&1 | Out-Host; \
                            }}; \
                        }}; \
                        $cliExePath = 'C:\\workspace\\dist\\{app_name}-windows-amd64.exe'; \
                        $cliHash = if (Test-Path $cliExePath) {{ (Get-FileHash $cliExePath -Algorithm SHA256).Hash }} else {{ '' }}; \
                        $guiSource = $null; \
                        if (Test-Path 'C:\\target\\release\\{gui_name}.exe') {{ \
                            $h = (Get-FileHash 'C:\\target\\release\\{gui_name}.exe' -Algorithm SHA256).Hash; \
                            if ($h -ne $cliHash) {{ $guiSource = 'C:\\target\\release\\{gui_name}.exe' }}; \
                        }}; \
                        if (-not $guiSource -and (Test-Path 'src-tauri\\target\\release\\{gui_name}.exe')) {{ \
                            $h = (Get-FileHash 'src-tauri\\target\\release\\{gui_name}.exe' -Algorithm SHA256).Hash; \
                            if ($h -ne $cliHash) {{ $guiSource = 'src-tauri\\target\\release\\{gui_name}.exe' }}; \
                        }}; \
                        if (-not $guiSource) {{ \
                            $candidates = Get-ChildItem -Path @('C:\\target\\release', 'src-tauri\\target\\release', 'target\\release') -Filter '*.exe' -Recurse -ErrorAction SilentlyContinue | Where-Object {{ \
                                $_.FullName -notmatch '[\\\\/](deps|build|incremental|examples)[\\\\/]' -and \
                                $_.Name -notmatch '(?i)(cargo|rustc|-cli-|^vc_)' -and \
                                $_.Name -ne '{app_name}.exe' -and \
                                $_.Name -ne '{app_name}-windows-amd64.exe' \
                            }}; \
                            foreach ($cand in $candidates) {{ \
                                $candHash = (Get-FileHash $cand.FullName -Algorithm SHA256).Hash; \
                                if ($candHash -ne $cliHash) {{ \
                                    $guiSource = $cand.FullName; \
                                    break; \
                                }}; \
                            }}; \
                        }}; \
                        if (-not $guiSource) {{ \
                            Write-Error '[dev-forge : Windows : ERROR FATAL] No se pudo generar ni validar el binario GUI de Tauri en src-tauri. Se rechaza usar el binario CLI como sustituto.'; \
                            exit 1; \
                        }}; \
                        {cp_canonical}\
                        Copy-Item $guiSource 'C:\\workspace\\dist\\{app_name}-gui-portable-{raw_ver}-windows.x86_64.exe' -Force; \
                        {copy_bundles_ps}"
                    )
                } else {
                    "".to_string()
                };

                format!(
                    "{}Set-Location C:\\workspace; $env:CARGO_TARGET_DIR='C:\\target'; \
                    if (-not (Test-Path C:\\workspace\\dist)) {{ New-Item -ItemType Directory -Path C:\\workspace\\dist -Force | Out-Null }}; {}{}",
                    init_prefix, cli_part, gui_part
                )
            }
            ProjectType::RustEgui(details) => {
                let build_cli = component == BuildComponent::All || component == BuildComponent::Cli;
                let build_gui = component == BuildComponent::All || component == BuildComponent::Gui;
                let is_single = package == BuildPackage::Single;
                let copy_bundles = package != BuildPackage::Single && package != BuildPackage::Bin;
                let gui_bin = &details.gui_bin;
                let gui_pkg_flag = details
                    .gui_package
                    .as_deref()
                    .filter(|_| details.is_workspace)
                    .map(|p| format!(" -p {}", p))
                    .unwrap_or_default();

                let cli_part = if build_cli {
                    if let (Some(cli_pkg), Some(cli_bin)) =
                        (details.cli_package.as_deref(), details.cli_bin.as_deref())
                    {
                        let cp_canonical = if is_single {
                            String::new()
                        } else {
                            format!(
                                "Copy-Item 'C:\\target\\release\\{cli_bin}.exe' 'C:\\workspace\\dist\\{cli_bin}-windows-amd64.exe' -Force; "
                            )
                        };
                        format!(
                            "Write-Host '=== [dev-forge : Windows] Compilando CLI Rust {cli_bin} ===' -ForegroundColor Cyan; \
                            cargo build --release -p {cli_pkg}; \
                            if (Test-Path 'C:\\target\\release\\{cli_bin}.exe') {{ \
                                {cp_canonical}\
                                Copy-Item 'C:\\target\\release\\{cli_bin}.exe' 'C:\\workspace\\dist\\{cli_bin}-{raw_ver}-windows-amd64.exe' -Force; \
                            }}; "
                        )
                    } else {
                        String::new()
                    }
                } else {
                    String::new()
                };

                let gui_part = if build_gui {
                    let cp_canonical = if is_single {
                        String::new()
                    } else {
                        format!(
                            "Copy-Item 'C:\\target\\release\\{gui_bin}.exe' 'C:\\workspace\\dist\\{gui_bin}-windows-x86_64.exe' -Force; "
                        )
                    };
                    let msi_part = if copy_bundles {
                        let wix_pkg_flag = details
                            .gui_package
                            .as_deref()
                            .map(|p| format!(" --package {}", p))
                            .unwrap_or_default();
                        format!(
                            "if ((Get-Command cargo-wix.exe -ErrorAction SilentlyContinue) -and (Get-Command candle.exe -ErrorAction SilentlyContinue)) {{ \
                                cargo wix init --force{wix_pkg_flag} 2>$null; \
                                cargo wix{wix_pkg_flag} --no-build --output 'C:\\workspace\\dist\\{gui_bin}-{raw_ver}-windows-x86_64.msi' 2>&1 | Out-Host; \
                            }}; "
                        )
                    } else {
                        String::new()
                    };
                    format!(
                        "Write-Host '=== [dev-forge : Windows] Compilando GUI Rust egui/eframe ({gui_bin}) ===' -ForegroundColor Cyan; \
                        cargo build --release{gui_pkg_flag}; \
                        if (Test-Path 'C:\\target\\release\\{gui_bin}.exe') {{ \
                            {cp_canonical}\
                            Copy-Item 'C:\\target\\release\\{gui_bin}.exe' 'C:\\workspace\\dist\\{gui_bin}-{raw_ver}-windows-x86_64.exe' -Force; \
                            {msi_part}\
                        }} else {{ \
                            Write-Error '[dev-forge : Windows : ERROR] No se encontro C:\\target\\release\\{gui_bin}.exe'; \
                            exit 1; \
                        }}; "
                    )
                } else {
                    String::new()
                };

                format!(
                    "{}Set-Location C:\\workspace; $env:CARGO_TARGET_DIR='C:\\target'; \
                    if (-not (Test-Path C:\\workspace\\dist)) {{ New-Item -ItemType Directory -Path C:\\workspace\\dist -Force | Out-Null }}; {}{}",
                    init_prefix, cli_part, gui_part
                )
            }
            ProjectType::Rust => {
                if component == BuildComponent::Gui {
                    format!(
                        "{}Write-Host '[dev-forge : Windows] GUI no aplicable para proyecto Rust estándar.'",
                        init_prefix
                    )
                } else {
                    let cp_canonical = if package == BuildPackage::Single { String::new() } else { format!("Copy-Item 'C:\\target\\release\\{app_name}.exe' 'C:\\workspace\\dist\\{app_name}-windows-amd64.exe' -Force; ") };
                    format!(
                        "{}Set-Location C:\\workspace; $env:CARGO_TARGET_DIR='C:\\target'; cargo build --release; \
                        if (-not (Test-Path C:\\workspace\\dist)) {{ New-Item -ItemType Directory -Path C:\\workspace\\dist -Force | Out-Null }}; \
                        if (Test-Path 'C:\\target\\release\\{app_name}.exe') {{ \
                            {cp_canonical}\
                            Copy-Item 'C:\\target\\release\\{app_name}.exe' 'C:\\workspace\\dist\\{app_name}-{raw_ver}-windows-amd64.exe' -Force; \
                        }}",
                        init_prefix
                    )
                }
            }
            ProjectType::Python(_) => {
                let wix_ver = &ver_info.wix;
                let pkg_cmd = "if (Test-Path poetry.lock) { poetry build } elseif (Test-Path uv.lock) { uv build --out-dir C:\\workspace\\dist } else { python -m build -o C:\\workspace\\dist }";
                let py_compile = if use_nuitka {
                    format!(
                        "if (Test-Path main.py) {{ $ico = & C:\\forge\\provision\\windows\\package-artifacts.ps1 -FindIconOnly -WorkspaceDir C:\\workspace -TargetDir C:\\target; $icoOpt = if ($ico) {{ \"--windows-icon-from-ico='$ico'\" }} else {{ '' }}; Invoke-Expression \"nuitka --standalone --onefile --output-dir=C:\\target\\nuitka-out $icoOpt --product-version='{wix_ver}' --file-version='{wix_ver}' --assume-yes-for-downloads main.py -o {app_name}-windows-amd64.exe 2>&1\" | Out-Host; if (Test-Path C:\\target\\nuitka-out\\{app_name}-windows-amd64.exe) {{ Copy-Item C:\\target\\nuitka-out\\{app_name}-windows-amd64.exe C:\\workspace\\dist\\ -Force; Copy-Item C:\\workspace\\dist\\{app_name}-windows-amd64.exe C:\\workspace\\dist\\{app_name}-{raw_ver}-windows-amd64.exe -Force; exit 0 }} else {{ Invoke-Expression \"python -m PyInstaller --clean -F --name {app_name}-windows-amd64 main.py --distpath C:\\workspace\\dist 2>&1\" | Out-Host; if (Test-Path C:\\workspace\\dist\\{app_name}-windows-amd64.exe) {{ Copy-Item C:\\workspace\\dist\\{app_name}-windows-amd64.exe C:\\workspace\\dist\\{app_name}-{raw_ver}-windows-amd64.exe -Force; exit 0 }} else {{ exit 1 }} }} }} else {{ {pkg_cmd} }}"
                    )
                } else {
                    format!(
                        "if (Test-Path main.py) {{ $ico = & C:\\forge\\provision\\windows\\package-artifacts.ps1 -FindIconOnly -WorkspaceDir C:\\workspace -TargetDir C:\\target; $icoOpt = if ($ico) {{ \"--icon '$ico'\" }} else {{ '' }}; Invoke-Expression \"python -m PyInstaller --clean -F --name {app_name}-windows-amd64 $icoOpt main.py --distpath C:\\workspace\\dist 2>&1\" | Out-Host; if (Test-Path C:\\workspace\\dist\\{app_name}-windows-amd64.exe) {{ Copy-Item C:\\workspace\\dist\\{app_name}-windows-amd64.exe C:\\workspace\\dist\\{app_name}-{raw_ver}-windows-amd64.exe -Force; exit 0 }} else {{ exit 1 }} }} else {{ {pkg_cmd} }}"
                    )
                };
                format!(
                    "{}Set-Location C:\\workspace; if (-not (Test-Path C:\\workspace\\dist)) {{ New-Item -ItemType Directory -Path C:\\workspace\\dist -Force | Out-Null }}; {}",
                    init_prefix, py_compile
                )
            }
            ProjectType::CCpp => format!(
                "{}{}Set-Location C:\\workspace; cmake -B C:\\target -S . -G Ninja; cmake --build C:\\target; \
                if (-not (Test-Path C:\\workspace\\dist)) {{ New-Item -ItemType Directory -Path C:\\workspace\\dist -Force | Out-Null }}; \
                Get-ChildItem -Path C:\\target -Filter '*.exe' -Recurse | Where-Object {{ $_.Name -notmatch '(?i)(ninja|compiler)' }} | Select-Object -First 1 | Copy-Item -Destination 'C:\\workspace\\dist\\{app_name}-windows-amd64.exe' -Force; \
                if (Test-Path 'C:\\workspace\\dist\\{app_name}-windows-amd64.exe') {{ Copy-Item 'C:\\workspace\\dist\\{app_name}-windows-amd64.exe' 'C:\\workspace\\dist\\{app_name}-{raw_ver}-windows-amd64.exe' -Force }}",
                init_prefix, vs_shell_init
            ),
            ProjectType::Go => format!(
                "{}Set-Location C:\\workspace; if (-not (Test-Path C:\\workspace\\dist)) {{ New-Item -ItemType Directory -Path C:\\workspace\\dist -Force | Out-Null }}; \
                go build -o 'C:\\workspace\\dist\\{app_name}-windows-amd64.exe' . ; \
                if (-not (Test-Path 'C:\\workspace\\dist\\{app_name}-windows-amd64.exe')) {{ go build -o 'C:\\workspace\\dist\\{app_name}-windows-amd64.exe' ./... }}; \
                if (Test-Path 'C:\\workspace\\dist\\{app_name}-windows-amd64.exe') {{ Copy-Item 'C:\\workspace\\dist\\{app_name}-windows-amd64.exe' 'C:\\workspace\\dist\\{app_name}-{raw_ver}-windows-amd64.exe' -Force }}",
                init_prefix
            ),
            _ => format!(
                "{}Set-Location C:\\workspace; if (Test-Path .\\build.bat) {{ .\\build.bat }}",
                init_prefix
            ),
        }
    };

    let pack_ps = if package == BuildPackage::Bin || is_test_mode {
        "".to_string()
    } else {
        format!(
            "if (Test-Path 'C:\\forge\\provision\\windows\\package-artifacts.ps1') {{ & 'C:\\forge\\provision\\windows\\package-artifacts.ps1' -DistDir 'C:\\workspace\\dist' -TargetDir 'C:\\target' -WorkspaceDir 'C:\\workspace' -AppVersion '{}' -WixVersion '{}' -GitBranch '{}' }}",
            ver_info.raw, ver_info.wix, ver_info.branch
        )
    };
    let full_cmd = join_powershell_commands(&[&build_ps, &pack_ps]);

    log_info("Maximizando límites de memoria de la sesión WinRM en forge-windows (8192 MB)...");
    let _ = run_vagrant_streaming(
        &[
            "winrm",
            "forge-windows",
            "-s",
            "powershell",
            "-c",
            "Set-Item WSMan:\\localhost\\Shell\\MaxMemoryPerShellMB -Value 8192 -Force -ErrorAction SilentlyContinue",
        ],
        envs,
    );

    log_info("Ejecutando proceso de compilacion remota en Windows Server Core...");
    let success = run_vagrant_streaming(
        &[
            "winrm",
            "forge-windows",
            "-s",
            "powershell",
            "-c",
            &full_cmd,
        ],
        envs,
    )?;

    if !args.keep_vm {
        log_info("Liberando memoria del host (apagando forge-windows)...");
        let _ = run_vagrant_streaming(&["halt", "forge-windows"], envs);
    }

    if !success {
        anyhow::bail!("Fallo en la compilacion en forge-windows");
    }

    Ok(())
}

pub fn cmd_runner(args: &crate::cli::RunnerArgs) -> Result<()> {
    crate::config::load_host_profile()?;

    match &args.action {
        crate::cli::RunnerAction::Up { provision } => {
            log_info("Iniciando maquina virtual aislada 'forge-runner'...");
            cmd_up("forge-runner", *provision)?;
        }
        crate::cli::RunnerAction::Halt { force } => {
            log_info("Deteniendo maquina virtual 'forge-runner'...");
            cmd_halt(Some("forge-runner"), *force)?;
        }
        crate::cli::RunnerAction::Status => {
            run_vagrant_streaming(&["status", "forge-runner"], &[])?;
        }
        crate::cli::RunnerAction::Ssh { command } => {
            cmd_ssh("forge-runner", command.as_deref())?;
        }
        crate::cli::RunnerAction::Register { token, url } => {
            log_info(&format!("Registrando runner contra {}", url));
            let reg_cmd = format!("sudo register-runner '{}' '{}'", token, url);
            cmd_ssh("forge-runner", Some(&reg_cmd))?;
        }
        crate::cli::RunnerAction::StartGitlab => {
            log_info("Iniciando contenedor local de GitLab CE en 'forge-runner'...");
            cmd_ssh("forge-runner", Some("sudo start-gitlab-server"))?;
            log_ok("GitLab CE iniciado en http://localhost:8080 (puerto guest: 80).");
        }
    }

    Ok(())
}

pub fn cmd_box(action: &crate::cli::BoxAction) -> Result<()> {
    crate::config::load_host_profile()?;
    let forge_dir = get_forge_dir();

    match action {
        crate::cli::BoxAction::Rebuild {
            machine,
            version,
            stage,
            skip_test,
            out_dir,
        } => {
            crate::box_mgr::execute_rebuild(machine, version, stage, *skip_test, out_dir.clone())?;
        }
        crate::cli::BoxAction::Publish {
            machine,
            version,
            repo,
            split_size_mb,
            dry_run,
            prerelease,
            yes,
            description,
            box_dir,
            keep_parts,
        } => {
            let resolved_dir = crate::box_mgr::select_best_storage_dir(box_dir.clone());
            crate::box_mgr::execute_publish(crate::box_mgr::PublishOptions {
                machine: machine.clone(),
                version: version.clone(),
                repo_arg: repo.clone(),
                split_size_mb: *split_size_mb,
                dry_run: *dry_run,
                prerelease: *prerelease,
                auto_yes: *yes,
                custom_desc: description.clone(),
                box_dir: resolved_dir,
                keep_parts: *keep_parts,
            })?;
        }
        crate::cli::BoxAction::Package {
            machine,
            version,
            out_dir,
        } => {
            crate::box_mgr::execute_package(machine, version, out_dir.clone())?;
        }
        crate::cli::BoxAction::Install {
            machine,
            version,
            box_file,
            from_github,
        } => {
            let actual_machine = match machine.as_str() {
                "linux" | "forge-linux" => "forge-linux",
                "windows" | "forge-windows" => "forge-windows",
                "runner" | "forge-runner" => "forge-runner",
                other => other,
            };

            if let Some(gh_repo) = from_github {
                crate::box_mgr::execute_install_from_github(
                    actual_machine,
                    gh_repo,
                    version.as_deref().unwrap_or("1.0.0"),
                )?;
                return Ok(());
            }

            let resolved_box = if let Some(bf) = box_file {
                bf.clone()
            } else {
                let home_boxes = crate::config::get_user_config_dir().join("boxes");
                let dist_boxes = forge_dir.join("dist/boxes");

                let mut found = None;
                for dir in [home_boxes, dist_boxes] {
                    if let Ok(entries) = std::fs::read_dir(&dir) {
                        for entry in entries.flatten() {
                            let path = entry.path();
                            let name = path.file_name().unwrap_or_default().to_string_lossy();
                            let matches_machine = name
                                .starts_with(&format!("dev-forge-{}", actual_machine))
                                || name.starts_with(&format!(
                                    "dev-forge-{}",
                                    actual_machine.replace("forge-", "")
                                ));
                            let matches_version = match version {
                                Some(ref v) => {
                                    name.contains(&format!("-v{}.", v))
                                        || name.contains(&format!("-v{}", v))
                                }
                                None => true,
                            };
                            if matches_machine && matches_version && name.ends_with(".box") {
                                found = Some(path);
                                break;
                            }
                        }
                    }
                    if found.is_some() {
                        break;
                    }
                }
                found.with_context(|| {
                    format!(
                        "No se encontró ningún archivo .box para '{}'{}. Genera uno primero con: dev-forge box package {}",
                        actual_machine,
                        version.as_deref().map(|v| format!(" versión {}", v)).unwrap_or_default(),
                        actual_machine
                    )
                })?
            };

            let org = std::env::var("DEVFORGE_BOX_ORG")
                .or_else(|_| std::env::var("VAGRANT_CLOUD_USER"))
                .unwrap_or_else(|_| "dev-forge".to_string());

            let canonical_tag = if actual_machine.starts_with("dev-forge-") {
                format!("{}/{}", org, actual_machine)
            } else {
                format!("{}/dev-{}", org, actual_machine)
            };

            log_info(&format!(
                "Registrando box local '{}' desde: {}...",
                canonical_tag.cyan().bold(),
                resolved_box.display().to_string().bold()
            ));

            let success = run_vagrant_streaming(
                &[
                    "box",
                    "add",
                    &canonical_tag,
                    &resolved_box.to_string_lossy(),
                    "--force",
                ],
                &[],
            )?;

            if success {
                log_ok(&format!(
                    "Box '{}' instalada localmente con éxito en Vagrant.",
                    canonical_tag
                ));
                println!();
                println!(
                    "Ahora puedes iniciarla instantáneamente con: {}",
                    format!("vagrant up {}", actual_machine).cyan().bold()
                );
            } else {
                anyhow::bail!("Fallo al registrar la box en Vagrant.");
            }
        }
        crate::cli::BoxAction::List => {
            log_info("Consultando boxes de DevForge instaladas en Vagrant...");
            run_vagrant_streaming(&["box", "list"], &[])?;
        }
        crate::cli::BoxAction::Remove { name } => {
            log_info(&format!("Eliminando box '{}' de Vagrant...", name));
            let ok = run_vagrant_streaming(&["box", "remove", name, "--all", "--force"], &[])?;
            if ok {
                log_ok(&format!("Box '{}' eliminada de Vagrant.", name));
            } else {
                anyhow::bail!("No se pudo eliminar la box '{}'", name);
            }
        }
    }

    Ok(())
}

fn format_bytes(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = 1024.0 * 1024.0;
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;

    let b = bytes as f64;
    if b >= GIB {
        format!("{:.2} GiB", b / GIB)
    } else if b >= MIB {
        format!("{:.1} MiB", b / MIB)
    } else if b >= KIB {
        format!("{:.1} KiB", b / KIB)
    } else {
        format!("{} B", bytes)
    }
}

fn format_duration_friendly(d: std::time::Duration) -> String {
    let total_secs = d.as_secs();
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    if mins > 0 {
        format!("{}m {}s", mins, secs)
    } else {
        format!("{}s", secs)
    }
}

fn snapshot_dist_files(
    dist_dir: &Path,
) -> std::collections::HashMap<PathBuf, std::time::SystemTime> {
    let mut snapshots = std::collections::HashMap::new();
    if !dist_dir.is_dir() {
        return snapshots;
    }

    fn recurse(dir: &Path, acc: &mut std::collections::HashMap<PathBuf, std::time::SystemTime>) {
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    recurse(&p, acc);
                } else if p.is_file() {
                    if let Ok(meta) = entry.metadata() {
                        if let Ok(mtime) = meta.modified() {
                            acc.insert(p, mtime);
                        }
                    }
                }
            }
        }
    }

    recurse(dist_dir, &mut snapshots);
    snapshots
}

struct BuildSummaryOptions<'a> {
    project_path: &'a Path,
    ptype: &'a ProjectType,
    ver_display: &'a str,
    wix_display: &'a str,
    target: TargetPlatform,
    component: BuildComponent,
    profile: BuildProfile,
    elapsed: std::time::Duration,
    dist_dir: &'a Path,
    initial_snapshots: &'a std::collections::HashMap<PathBuf, std::time::SystemTime>,
}

fn print_build_summary(opts: &BuildSummaryOptions) {
    let project_name = extract_project_name(opts.project_path);
    let mut generated_artifacts: Vec<(String, String, u64)> = Vec::new();
    let mut total_bytes: u64 = 0;

    fn collect_artifacts(
        dir: &Path,
        dist_dir: &Path,
        initial: &std::collections::HashMap<PathBuf, std::time::SystemTime>,
        out: &mut Vec<(String, String, u64)>,
        total: &mut u64,
    ) {
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    collect_artifacts(&p, dist_dir, initial, out, total);
                } else if p.is_file() {
                    let is_new_or_modified = match initial.get(&p) {
                        Some(prev_mtime) => entry
                            .metadata()
                            .and_then(|m| m.modified())
                            .map(|mtime| mtime > *prev_mtime)
                            .unwrap_or(false),
                        None => true,
                    };

                    if is_new_or_modified {
                        let rel_name = p
                            .strip_prefix(dist_dir)
                            .unwrap_or(&p)
                            .to_string_lossy()
                            .to_string();
                        let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                        *total += size;

                        let cat = if rel_name.ends_with(".deb")
                            || rel_name.ends_with(".rpm")
                            || rel_name.ends_with(".AppImage")
                            || rel_name.ends_with(".msi")
                            || rel_name.contains("-setup.exe")
                            || rel_name.ends_with(".pkg")
                            || rel_name.ends_with(".dmg")
                        {
                            "PKG"
                        } else if rel_name.contains("-gui") || rel_name.ends_with(".app") {
                            "GUI"
                        } else if rel_name.contains("-test") || rel_name.contains("test") {
                            "TEST"
                        } else {
                            "BIN"
                        };

                        out.push((cat.to_string(), rel_name, size));
                    }
                }
            }
        }
    }

    collect_artifacts(
        opts.dist_dir,
        opts.dist_dir,
        opts.initial_snapshots,
        &mut generated_artifacts,
        &mut total_bytes,
    );

    // Si por alguna razón no detectó deltas (ej. filesystem timestamp sin resolución suficiente),
    // tomar todos los ficheros de dist/
    if generated_artifacts.is_empty() {
        let empty_map = std::collections::HashMap::new();
        collect_artifacts(
            opts.dist_dir,
            opts.dist_dir,
            &empty_map,
            &mut generated_artifacts,
            &mut total_bytes,
        );
    }

    // Ordenar artefactos por categoría y nombre
    generated_artifacts.sort_by(|a, b| a.1.cmp(&b.1));

    eprintln!();
    eprintln!(
        "{}",
        "================================================================================".cyan()
    );
    eprintln!(
        "{}",
        "               Informe de ejecución de compilación dev-forge"
            .cyan()
            .bold()
    );
    eprintln!(
        "{}",
        "================================================================================".cyan()
    );
    eprintln!(
        "{:<25}: {} ({})",
        "Proyecto".bold(),
        project_name.cyan().bold(),
        opts.project_path.display()
    );
    eprintln!(
        "{:<25}: {}",
        "Tipo de proyecto".bold(),
        opts.ptype.to_string().cyan()
    );
    eprintln!(
        "{:<25}: {} (WiX: {})",
        "Versión".bold(),
        opts.ver_display.cyan().bold(),
        opts.wix_display.green()
    );
    eprintln!(
        "{:<25}: {}",
        "Plataforma de destino".bold(),
        opts.target.to_string().green().bold()
    );
    eprintln!(
        "{:<25}: {}",
        "Componente o tipo".bold(),
        opts.component.to_string().cyan()
    );
    eprintln!(
        "{:<25}: {}",
        "Modo o perfil".bold(),
        opts.profile.to_string().yellow().bold()
    );
    eprintln!(
        "{:<25}: {}",
        "Duración total".bold(),
        format_duration_friendly(opts.elapsed).green().bold()
    );
    eprintln!(
        "{:<25}: {}",
        "Resultado final".bold(),
        "Éxito".green().bold()
    );

    eprintln!();
    eprintln!("{}", "--- Artefactos generados (dist/) ---".cyan().bold());
    if generated_artifacts.is_empty() {
        eprintln!("  (No se encontraron artefactos listados en dist/)");
    } else {
        for (cat, name, size) in &generated_artifacts {
            let cat_colored = match cat.as_str() {
                "PKG" => format!("[{}]", cat).magenta().bold(),
                "GUI" => format!("[{}]", cat).blue().bold(),
                "TEST" => format!("[{}]", cat).yellow().bold(),
                _ => format!("[{}]", cat).green().bold(),
            };
            eprintln!(
                "  {:<6} {:<50} ({})",
                cat_colored,
                name.bold(),
                format_bytes(*size).cyan()
            );
        }
    }

    eprintln!();
    eprintln!(
        "{:<25}: {} nuevo(s) / actualizado(s) ({})",
        "Total de artefactos".bold(),
        generated_artifacts.len().to_string().bold(),
        format_bytes(total_bytes).green().bold()
    );
    eprintln!(
        "{:<25}: {}",
        "Directorio de salida".bold(),
        opts.dist_dir.display().to_string().cyan()
    );
    eprintln!(
        "{}",
        "================================================================================".cyan()
    );
    eprintln!();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_join_bash_commands_safety() {
        let part1 = "mkdir -p /workspace/dist; for f in a b; do echo $f; done; ";
        let part2 = "echo '[dev-forge : macOS : AVISO] Test aviso.'; ";
        let combined = join_bash_commands(&[part1, part2]);

        assert!(!combined.contains("; ;"));
        assert!(!combined.contains(";;"));
        assert!(validate_bash_syntax_failfast(&combined, "test_bash").is_ok());
    }

    #[test]
    fn test_join_powershell_commands_safety() {
        let part1 = "Set-Location C:\\workspace; cargo build --release; ";
        let part2 = "if (Test-Path dist) { Write-Host 'Done' }; ";
        let combined = join_powershell_commands(&[part1, part2]);

        assert!(!combined.contains("; ;"));
        assert!(combined.contains('\n'));
        assert!(combined.starts_with("Set-Location"));
    }
}
