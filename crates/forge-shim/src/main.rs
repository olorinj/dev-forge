//! dev-forge - Minimal Shim Launcher
//!
//! Patrón: "CLI-first con shim launcher y symlinks".
//! Encamina la ejecución de forma ultraligera hacia:
//! - `dev-forge-cli` (CLI puro sin dependencias GUI)
//! - `dev-forge-gui` (GUI nativa)

use std::env;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(unix)]
use std::os::unix::process::CommandExt;

#[derive(Debug, PartialEq, Eq)]
pub enum LaunchDecision {
    Cli(Vec<String>),
    Gui(Vec<String>, bool), // (args, fallback_on_missing)
}

pub fn decide_launch(user_args: &[String], has_display: bool, is_terminal: bool) -> LaunchDecision {
    let force_gui = user_args.iter().any(|a| a == "--gui");
    let force_cli = user_args.iter().any(|a| a == "--cli");

    // 1. Forzado explícito mediante flag --gui
    if force_gui {
        let filtered: Vec<String> = user_args
            .iter()
            .filter(|&a| a != "--gui")
            .cloned()
            .collect();
        return LaunchDecision::Gui(filtered, false);
    }

    // 2. Forzado explícito mediante flag --cli
    if force_cli {
        let filtered: Vec<String> = user_args
            .iter()
            .filter(|&a| a != "--cli")
            .cloned()
            .collect();
        return LaunchDecision::Cli(filtered);
    }

    // 3. Invocación sin argumentos
    if user_args.is_empty() {
        if has_display {
            return LaunchDecision::Gui(Vec::new(), true);
        } else if is_terminal {
            return LaunchDecision::Cli(vec!["menu".to_string()]);
        } else {
            return LaunchDecision::Cli(vec!["--help".to_string()]);
        }
    }

    // 4. Subcomando "gui"
    if let Some(first) = user_args.first() {
        if first == "gui" {
            return LaunchDecision::Gui(user_args[1..].to_vec(), false);
        }
    }

    // 5. Cualquier otro subcomando o flag -> Siempre delegar al CLI
    LaunchDecision::Cli(user_args.to_vec())
}

fn is_same_file(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(ca), Ok(cb)) => ca == cb,
        _ => false,
    }
}

fn find_binary(name: &str) -> Option<PathBuf> {
    let self_exe = env::current_exe().ok();

    let is_valid_candidate = |candidate: &Path| -> bool {
        if !candidate.is_file() {
            return false;
        }
        if let Some(ref me) = self_exe {
            if is_same_file(me, candidate) {
                return false;
            }
        }
        true
    };

    // 1. Mismo directorio que el ejecutable actual (nombre canónico o nombre de asset de release)
    if let Some(ref current_exe) = self_exe {
        if let Some(parent) = current_exe.parent() {
            let mut candidates = vec![format!("{}{}", name, env::consts::EXE_SUFFIX)];
            if cfg!(target_os = "windows") {
                candidates.push(format!("{}-windows-x86_64.exe", name));
            } else if cfg!(target_os = "linux") {
                candidates.push(format!("{}-linux-x86_64", name));
            } else if cfg!(target_os = "macos") {
                candidates.push(format!("{}-macos-arm64", name));
                candidates.push(format!("{}-macos-x86_64", name));
            }
            for filename in candidates {
                let candidate = parent.join(filename);
                if is_valid_candidate(&candidate) {
                    return Some(candidate);
                }
            }
        }
    }

    // 2. Directorios comunes de desarrollo (target/debug, target/release)
    if let Ok(cwd) = env::current_dir() {
        for profile in &["release", "debug"] {
            let candidate = cwd.join("target").join(profile).join(format!(
                "{}{}",
                name,
                env::consts::EXE_SUFFIX
            ));
            if is_valid_candidate(&candidate) {
                return Some(candidate);
            }
        }
    }

    // 3. Búsqueda en PATH
    if let Some(path_var) = env::var_os("PATH") {
        for dir in env::split_paths(&path_var) {
            let candidate = dir.join(format!("{}{}", name, env::consts::EXE_SUFFIX));
            if is_valid_candidate(&candidate) {
                return Some(candidate);
            }
        }
    }

    None
}

fn has_graphical_display() -> bool {
    if cfg!(target_os = "windows") || cfg!(target_os = "macos") {
        return true;
    }

    let display = env::var("DISPLAY")
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false);
    let wayland = env::var("WAYLAND_DISPLAY")
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false);

    display || wayland
}

fn execute_target(bin_path: &Path, args: &[String]) -> ! {
    let mut cmd = Command::new(bin_path);
    cmd.env("DEV_FORGE_SHIM_ACTIVE", "1");
    cmd.args(args);

    #[cfg(unix)]
    {
        // En Unix, reemplazamos el proceso actual para propagación directa de señales y salida
        let err = cmd.exec();
        eprintln!(
            "\x1b[1;31m[dev-forge : ERROR]\x1b[0m No se pudo ejecutar {}: {}",
            bin_path.display(),
            err
        );
        std::process::exit(1);
    }

    #[cfg(not(unix))]
    {
        match cmd.status() {
            Ok(status) => {
                let code = status.code().unwrap_or(1);
                std::process::exit(code);
            }
            Err(err) => {
                eprintln!(
                    "[dev-forge : ERROR] No se pudo ejecutar {}: {}",
                    bin_path.display(),
                    err
                );
                std::process::exit(1);
            }
        }
    }
}

fn launch_cli(args: &[String]) -> ! {
    if let Some(cli_bin) = find_binary("dev-forge-cli") {
        execute_target(&cli_bin, args);
    } else {
        eprintln!(
            "\x1b[1;31m[dev-forge : ERROR]\x1b[0m No se encontró el binario CLI 'dev-forge-cli'.\n\
             Verifica que dev-forge-cli esté instalado en el mismo directorio o en el PATH."
        );
        std::process::exit(1);
    }
}

fn launch_gui(args: &[String], fallback_on_missing: bool) -> ! {
    if let Some(gui_bin) = find_binary("dev-forge-gui") {
        execute_target(&gui_bin, args);
    } else if fallback_on_missing {
        eprintln!(
            "\x1b[1;33m[dev-forge : AVISO]\x1b[0m Interfaz gráfica 'dev-forge-gui' no instalada. \
             Iniciando en modo terminal..."
        );
        let cli_args: Vec<String> = if std::io::stdout().is_terminal() {
            vec!["menu".to_string()]
        } else {
            vec!["--help".to_string()]
        };
        launch_cli(&cli_args);
    } else {
        eprintln!(
            "\x1b[1;31m[dev-forge : ERROR]\x1b[0m El binario de interfaz gráfica 'dev-forge-gui' no está instalado.\n\
             Puedes usar la interfaz de terminal con: \x1b[1mdev-forge-cli\x1b[0m o compilar la GUI con dev-forge."
        );
        std::process::exit(1);
    }
}

fn main() {
    if env::var("DEV_FORGE_SHIM_ACTIVE").as_deref() == Ok("1") {
        eprintln!(
            "\x1b[1;31m[dev-forge : ERROR]\x1b[0m Bucle recursivo detectado en el lanzador shim.\n\
             Ejecuta './install.sh' para reinstalar limpiamente dev-forge y dev-forge-cli."
        );
        std::process::exit(1);
    }

    let raw_args: Vec<String> = env::args().collect();
    let user_args = if raw_args.len() > 1 {
        &raw_args[1..]
    } else {
        &[]
    };

    let decision = decide_launch(
        user_args,
        has_graphical_display(),
        std::io::stdout().is_terminal(),
    );

    match decision {
        LaunchDecision::Cli(args) => launch_cli(&args),
        LaunchDecision::Gui(args, fallback) => launch_gui(&args, fallback),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_decide_launch_subcommand() {
        let args = vec!["build".to_string(), "-p".to_string(), "foo".to_string()];
        let decision = decide_launch(&args, true, true);
        assert_eq!(decision, LaunchDecision::Cli(args));
    }

    #[test]
    fn test_decide_launch_help_flag() {
        let args = vec!["--help".to_string()];
        let decision = decide_launch(&args, true, true);
        assert_eq!(decision, LaunchDecision::Cli(vec!["--help".to_string()]));
    }

    #[test]
    fn test_decide_launch_force_cli() {
        let args = vec!["--cli".to_string(), "status".to_string()];
        let decision = decide_launch(&args, true, true);
        assert_eq!(decision, LaunchDecision::Cli(vec!["status".to_string()]));
    }

    #[test]
    fn test_decide_launch_force_gui() {
        let args = vec!["--gui".to_string()];
        let decision = decide_launch(&args, false, false);
        assert_eq!(decision, LaunchDecision::Gui(vec![], false));
    }

    #[test]
    fn test_decide_launch_gui_subcommand() {
        let args = vec!["gui".to_string()];
        let decision = decide_launch(&args, false, false);
        assert_eq!(decision, LaunchDecision::Gui(vec![], false));
    }

    #[test]
    fn test_decide_launch_empty_with_display() {
        let args: Vec<String> = vec![];
        let decision = decide_launch(&args, true, true);
        assert_eq!(decision, LaunchDecision::Gui(vec![], true));
    }

    #[test]
    fn test_decide_launch_empty_no_display_terminal() {
        let args: Vec<String> = vec![];
        let decision = decide_launch(&args, false, true);
        assert_eq!(decision, LaunchDecision::Cli(vec!["menu".to_string()]));
    }

    #[test]
    fn test_decide_launch_empty_no_display_non_terminal() {
        let args: Vec<String> = vec![];
        let decision = decide_launch(&args, false, false);
        assert_eq!(decision, LaunchDecision::Cli(vec!["--help".to_string()]));
    }
}
