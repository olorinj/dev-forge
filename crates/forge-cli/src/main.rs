use clap::{CommandFactory, Parser};
use colored::Colorize;
use std::io::IsTerminal;

mod box_mgr;
mod cache;
mod cli;
mod compact;
mod config;
mod doctor;
mod hardware;
mod i18n;
mod ide;
mod keyboard;
mod menu;
mod project;
mod storage;
mod terminal;
mod vagrant;
mod vbox;

use cli::{Cli, Commands, ResourcesArgs};
use terminal::{log_err, log_info, log_ok, log_warn, print_banner};

fn main() {
    terminal::init_terminal();
    let cli = Cli::parse();

    // Do not print banner when generating shell completions to keep output pure
    if !matches!(cli.command, Some(Commands::Completions { .. })) {
        print_banner();
    }

    if let Err(err) = run(cli) {
        log_err(&format!("{:#}", err));
        std::process::exit(1);
    }
}

fn run(cli: Cli) -> anyhow::Result<()> {
    let command = match cli.command {
        Some(cmd) => cmd,
        None => {
            if std::io::stdout().is_terminal() {
                Commands::Menu
            } else {
                let mut cmd = Cli::command();
                cmd.print_help()?;
                println!();
                return Ok(());
            }
        }
    };

    match command {
        Commands::Gui => {
            launch_gui_from_cli()?;
        }
        Commands::Menu => {
            let mut build_args = crate::cli::BuildArgs::default();
            menu::prompt_menu(&mut build_args)?;
            vagrant::cmd_build(&mut build_args)?;
        }
        Commands::Tune => {
            log_info("Detectando recursos del host y evaluando dimensionamiento...");
            let profile = hardware::HostProfile::detect();

            println!("{}", "RECURSOS DEL HOST DETECTADOS:".bold());
            println!("  - Sistema Operativo: {}", profile.os.cyan());
            println!("  - Procesador:        {}", profile.cpu_model.cyan());
            println!(
                "  - Núcleos Físicos:   {} (SMT / HyperThreading: {})",
                profile.physical_cores.to_string().cyan(),
                if profile.smt_active {
                    "ON".cyan()
                } else {
                    "OFF".cyan()
                }
            );
            println!(
                "  - Memoria RAM Total: {} GB",
                profile.total_ram_gb.to_string().cyan()
            );
            println!("  - Teclado Detectado: {}", profile.keyboard.cyan());
            println!("  - Carpeta Almacén:   {}", profile.vbox_folder.cyan());
            println!();

            println!(
                "{}",
                "DIMENSIONAMIENTO ADAPTATIVO APLICADO (Directivas dev-forge):".bold()
            );
            println!(
                "  - vCPUs por VM:      {} vCPUs (50% de cores físicos, ejecución 100%)",
                profile.linux_cpus.to_string().green()
            );
            println!(
                "  - RAM por VM:        {} MB (~{} GB) (33% RAM host)",
                profile.linux_mem_mb.to_string().green(),
                profile.linux_mem_mb / 1024
            );
            println!(
                "  - forge-linux:       {} vCPUs / {} MB (KVM paravirt + virtio-net)",
                profile.linux_cpus.to_string().green(),
                profile.linux_mem_mb.to_string().green()
            );
            println!(
                "  - forge-windows:     {} vCPUs / {} MB (Hyper-V paravirt + virtio-net)",
                profile.windows_cpus.to_string().green(),
                profile.windows_mem_mb.to_string().green()
            );
            println!(
                "  - forge-runner:      {} vCPUs / {} MB (CI/CD aislado)",
                profile.runner_cpus.to_string().green(),
                profile.runner_mem_mb.to_string().green()
            );
            println!(
                "  - Motivo auto-tune:  50% de los {} núcleos físicos (ignorando SMT/Hyper-Threading para evitar\n\
                 \x20                      contención en el host) y ~33% de los {} GB de RAM total para mantener\n\
                 \x20                      el sistema anfitrión fluido durante compilaciones intensivas.",
                profile.physical_cores.to_string().cyan(),
                profile.total_ram_gb.to_string().cyan()
            );
            println!();

            config::save_host_profile(&profile)?;
            log_ok(&format!(
                "Perfil guardado con éxito en: {}",
                config::get_toml_path().display().to_string().bold()
            ));
            log_ok(&format!(
                "Perfil .env sincronizado en:   {}",
                config::get_env_path().display().to_string().bold()
            ));

            if let Ok(bin_path) = config::install_local_bin() {
                log_ok(&format!(
                    "Acceso global configurado en: {}",
                    bin_path.display().to_string().bold()
                ));
            }

            log_ok("El entorno dev-forge está listo para compilar con rendimiento óptimo.");
        }
        Commands::Resources(args) => {
            cmd_resources(&args)?;
        }
        Commands::InstallBin => {
            let bin_path = config::install_local_bin()?;
            log_ok(&format!(
                "dev-forge instalado con éxito para acceso global en: {}",
                bin_path.display().to_string().bold()
            ));
        }
        Commands::Status => {
            vagrant::cmd_status()?;
        }
        Commands::Up {
            machine,
            provision,
            box_source,
        } => {
            vagrant::cmd_up_with_source(&machine, provision, &box_source)?;
        }
        Commands::Halt { machine, force } => {
            vagrant::cmd_halt(machine.as_deref(), force)?;
        }
        Commands::Destroy { machine, yes } => {
            vagrant::cmd_destroy(&machine, yes)?;
        }
        Commands::Provision { machine } => {
            vagrant::cmd_provision(machine.as_deref())?;
        }
        Commands::Ssh { machine, command } => {
            vagrant::cmd_ssh(&machine, command.as_deref())?;
        }
        Commands::Build(mut build_args) => {
            vagrant::cmd_build(&mut build_args)?;
        }
        Commands::TestVm { machine } => {
            vagrant::cmd_test_vm(&machine)?;
        }
        Commands::Doctor => {
            doctor::run_doctor()?;
        }
        Commands::CleanCache { subsystem } => {
            cache::clean_cache(subsystem.as_deref())?;
        }
        Commands::Compact {
            machine,
            staging_dir,
        } => {
            compact::execute_compact(&machine, staging_dir.as_deref())?;
        }
        Commands::Ide(args) => {
            ide::run_ide(&args)?;
        }
        Commands::Runner(runner_args) => {
            vagrant::cmd_runner(&runner_args)?;
        }
        Commands::Box { action } => {
            vagrant::cmd_box(&action)?;
        }
        Commands::Completions { shell } => {
            let mut cmd = Cli::command();
            clap_complete::generate(shell, &mut cmd, "dev-forge-cli", &mut std::io::stdout());
        }
    }

    Ok(())
}

fn cmd_resources(args: &ResourcesArgs) -> anyhow::Result<()> {
    let mut profile =
        config::load_host_profile().unwrap_or_else(|_| hardware::HostProfile::detect());
    let detected = hardware::HostProfile::detect();
    let rec_cpus = hardware::compute_vcpus(detected.physical_cores);
    let rec_ram = hardware::compute_vm_ram(detected.total_ram_gb);
    let max_ram_mb = ((detected.total_ram_gb * 1024) * 3 / 4).max(2048);

    // Keep host metrics fresh in profile
    profile.physical_cores = detected.physical_cores;
    profile.logical_cores = detected.logical_cores;
    profile.smt_active = detected.smt_active;
    profile.total_ram_gb = detected.total_ram_gb;

    let targets: Vec<&str> = match args.machine.as_str() {
        "all" => vec!["forge-linux", "forge-windows", "forge-runner"],
        "forge-linux" | "linux" => vec!["forge-linux"],
        "forge-windows" | "windows" => vec!["forge-windows"],
        "forge-runner" | "runner" => vec!["forge-runner"],
        other => anyhow::bail!(
            "Máquina desconocida '{}'. Usa: forge-linux, forge-windows, forge-runner o all.",
            other
        ),
    };

    if args.reset {
        for slug in &targets {
            match *slug {
                "forge-linux" => {
                    profile.linux_cpus = rec_cpus;
                    profile.linux_mem_mb = rec_ram;
                }
                "forge-windows" => {
                    profile.windows_cpus = rec_cpus;
                    profile.windows_mem_mb = rec_ram;
                }
                "forge-runner" => {
                    profile.runner_cpus = rec_cpus;
                    profile.runner_mem_mb = rec_ram;
                }
                _ => {}
            }
        }
        log_info(&format!(
            "Restaurando auto-tune ({} vCPUs / {} MB): 50% de {} núcleos físicos y ~33% de {} GB RAM del host.",
            rec_cpus, rec_ram, detected.physical_cores, detected.total_ram_gb
        ));
    } else if args.cpus.is_some() || args.ram.is_some() {
        if let Some(c) = args.cpus {
            if c < 1 || c > detected.logical_cores {
                anyhow::bail!(
                    "vCPUs fuera de rango ({}). Permitido: 1..={} (núcleos lógicos del host).",
                    c,
                    detected.logical_cores
                );
            }
            if c > rec_cpus {
                log_warn(&format!(
                    "vCPUs ({}) supera la recomendación de auto-tune ({} = 50% de {} núcleos físicos).",
                    c, rec_cpus, detected.physical_cores
                ));
            }
        }
        if let Some(r) = args.ram {
            if r < 1024 || r > max_ram_mb {
                anyhow::bail!(
                    "RAM fuera de rango ({} MB). Permitido: 1024..={} MB (75% de {} GB del host).",
                    r,
                    max_ram_mb,
                    detected.total_ram_gb
                );
            }
            if r > rec_ram {
                log_warn(&format!(
                    "RAM ({} MB) supera la recomendación de auto-tune ({} MB = ~33% de {} GB del host).",
                    r, rec_ram, detected.total_ram_gb
                ));
            }
        }
        for slug in &targets {
            match *slug {
                "forge-linux" => {
                    if let Some(c) = args.cpus {
                        profile.linux_cpus = c;
                    }
                    if let Some(r) = args.ram {
                        profile.linux_mem_mb = r;
                    }
                }
                "forge-windows" => {
                    if let Some(c) = args.cpus {
                        profile.windows_cpus = c;
                    }
                    if let Some(r) = args.ram {
                        profile.windows_mem_mb = r;
                    }
                }
                "forge-runner" => {
                    if let Some(c) = args.cpus {
                        profile.runner_cpus = c;
                    }
                    if let Some(r) = args.ram {
                        profile.runner_mem_mb = r;
                    }
                }
                _ => {}
            }
        }
    } else {
        // Read-only inspection
        println!(
            "Host: {} núcleos físicos / {} lógicos | {} GB RAM (Auto-tune: {} vCPUs, {} MB)",
            detected.physical_cores,
            detected.logical_cores,
            detected.total_ram_gb,
            rec_cpus,
            rec_ram
        );
        println!(
            "  forge-linux:   {} vCPUs / {} MB",
            profile.linux_cpus, profile.linux_mem_mb
        );
        println!(
            "  forge-windows: {} vCPUs / {} MB",
            profile.windows_cpus, profile.windows_mem_mb
        );
        println!(
            "  forge-runner:  {} vCPUs / {} MB",
            profile.runner_cpus, profile.runner_mem_mb
        );
        return Ok(());
    }

    config::save_host_profile(&profile)?;
    log_ok(&format!(
        "Recursos guardados en {} y {}.",
        config::get_toml_path().display(),
        config::get_env_path().display()
    ));

    // Apply to existing VirtualBox VMs
    for slug in &targets {
        let (cpus, ram) = match *slug {
            "forge-linux" => (profile.linux_cpus, profile.linux_mem_mb),
            "forge-windows" => (profile.windows_cpus, profile.windows_mem_mb),
            "forge-runner" => (profile.runner_cpus, profile.runner_mem_mb),
            _ => continue,
        };
        let Some(vbox_name) = vbox::vbox_name_for_slug(slug) else {
            continue;
        };
        let (exists, running) = vbox::vm_exists_and_running(vbox_name);
        if !exists {
            log_info(&format!(
                "'{}' aún no está creada; usará {} vCPUs / {} MB al arrancar por primera vez.",
                slug, cpus, ram
            ));
            continue;
        }
        if !running {
            vbox::modify_vm_resources(vbox_name, cpus, ram)?;
            log_ok(&format!(
                "Aplicado en VirtualBox a '{}' (apagada): {} vCPUs / {} MB.",
                vbox_name, cpus, ram
            ));
        } else if args.apply_restart {
            log_info(&format!(
                "'{}' está en ejecución: deteniendo para aplicar {} vCPUs / {} MB...",
                slug, cpus, ram
            ));
            vagrant::cmd_halt(Some(slug), false)?;
            vbox::modify_vm_resources(vbox_name, cpus, ram)?;
            log_ok(&format!(
                "Recursos aplicados en VirtualBox a '{}': {} vCPUs / {} MB. Reiniciando...",
                vbox_name, cpus, ram
            ));
            vagrant::cmd_up_with_source(slug, false, "ask")?;
        } else {
            log_warn(&format!(
                "'{}' está en ejecución. Los cambios ({} vCPUs / {} MB) se guardaron en disco; reinicia la VM (o usa --apply-restart) para aplicarlos.",
                slug, cpus, ram
            ));
        }
    }

    Ok(())
}

fn launch_gui_from_cli() -> anyhow::Result<()> {
    let mut gui_path = None;

    if let Ok(current_exe) = std::env::current_exe() {
        if let Some(parent) = current_exe.parent() {
            let candidate = parent.join(format!("dev-forge-gui{}", std::env::consts::EXE_SUFFIX));
            if candidate.is_file() {
                gui_path = Some(candidate);
            }
        }
    }

    if gui_path.is_none() {
        if let Ok(cwd) = std::env::current_dir() {
            for profile in &["release", "debug"] {
                let candidate = cwd
                    .join("target")
                    .join(profile)
                    .join(format!("dev-forge-gui{}", std::env::consts::EXE_SUFFIX));
                if candidate.is_file() {
                    gui_path = Some(candidate);
                    break;
                }
            }
        }
    }

    if gui_path.is_none() {
        if let Some(path_var) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&path_var) {
                let candidate = dir.join(format!("dev-forge-gui{}", std::env::consts::EXE_SUFFIX));
                if candidate.is_file() {
                    gui_path = Some(candidate);
                    break;
                }
            }
        }
    }

    if let Some(path) = gui_path {
        log_info(&format!("Lanzando interfaz gráfica: {}", path.display()));
        let mut child = std::process::Command::new(path).spawn()?;
        child.wait()?;
        Ok(())
    } else {
        anyhow::bail!(
            "No se encontró el ejecutable de interfaz gráfica 'dev-forge-gui'.\n\
             Asegúrate de que 'dev-forge-gui' esté instalado o disponible en el PATH."
        );
    }
}
