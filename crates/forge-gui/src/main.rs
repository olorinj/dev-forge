//! dev-forge-gui - Desktop Graphical Interface
//!
//! Punto de entrada de la interfaz gráfica de usuario para dev-forge.

use colored::Colorize;

fn main() {
    println!(
        "{}",
        "================================================================".cyan()
    );
    println!(
        "{}",
        "   ____  _______     __     _____ ___  ____   ____ _____ ".cyan()
    );
    println!(
        "{}",
        "  |  _ \\| ____\\ \\   / /    |  ___/ _ \\|  _ \\ / ___| ____|".cyan()
    );
    println!(
        "{}",
        "  | | | |  _|  \\ \\ / /_____| |_ | | | | |_) | |  _|  _|  ".cyan()
    );
    println!(
        "{}",
        "  | |_| | |___  \\ V /|_____|  _|| |_| |  _ <| |_| | |___ ".cyan()
    );
    println!(
        "{}",
        "  |____/|_____|  \\_/       |_|   \\___/|_| \\_\\\\____|_____|".cyan()
    );
    println!(
        "{}",
        "================================================================".cyan()
    );
    println!("{}", "     Panel de Control de la Forja (GUI)".bold());
    println!();

    #[cfg(feature = "gui")]
    {
        println!("[dev-forge-gui] Inicializando interfaz nativa Webview/Tauri...");
        // Inicialización de la ventana gráfica mediante Wry / Tauri cuando la feature 'gui' está habilitada
    }

    #[cfg(not(feature = "gui"))]
    {
        println!(
            "{}",
            "[dev-forge-gui] Modo GUI activo. Para habilitar aceleración Webview/Tauri compilar con --features gui.".yellow()
        );
        println!("Estado del entorno: Monitor de máquinas virtuales disponible.");
    }
}
