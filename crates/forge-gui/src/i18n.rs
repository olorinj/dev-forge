//! Multi-language internationalization (i18n) module for `dev-forge-gui`.
//!
//! Automatically detects the operating system language and provides built-in
//! pure UTF-8 dictionaries for the 5 primary languages in computing:
//! Spanish (`es`), English (`en`), Simplified Chinese (`zh`), German (`de`), and French (`fr`).

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Language {
    Es,
    En,
    Zh,
    De,
    Fr,
}

impl Language {
    pub const ALL: [Language; 5] = [
        Language::Es,
        Language::En,
        Language::Zh,
        Language::De,
        Language::Fr,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Self::Es => "es",
            Self::En => "en",
            Self::Zh => "zh",
            Self::De => "de",
            Self::Fr => "fr",
        }
    }

    pub fn short_badge(self) -> &'static str {
        match self {
            Self::Es => "ES",
            Self::En => "EN",
            Self::Zh => "中文",
            Self::De => "DE",
            Self::Fr => "FR",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Es => "Español",
            Self::En => "English",
            Self::Zh => "简体中文",
            Self::De => "Deutsch",
            Self::Fr => "Français",
        }
    }

    pub fn from_code(raw: &str) -> Option<Self> {
        let norm = raw.trim().to_lowercase();
        let prefix = norm
            .split(['_', '-', '.', '@'])
            .next()
            .unwrap_or(norm.as_str());
        match prefix {
            "es" => Some(Self::Es),
            "en" | "c" | "posix" => {
                if prefix == "en" {
                    Some(Self::En)
                } else {
                    None
                }
            }
            "zh" => Some(Self::Zh),
            "de" => Some(Self::De),
            "fr" => Some(Self::Fr),
            _ => None,
        }
    }

    /// Detects the active OS language from standard environment variables or platform locale.
    pub fn detect_os_language() -> Self {
        for var in ["FORGE_LANG", "LC_ALL", "LC_MESSAGES", "LANGUAGE", "LANG"] {
            if let Ok(val) = std::env::var(var) {
                for token in val.split(':') {
                    if let Some(lang) = Self::from_code(token) {
                        return lang;
                    }
                }
            }
        }

        #[cfg(target_os = "macos")]
        {
            if let Ok(out) = std::process::Command::new("defaults")
                .args(["read", "-g", "AppleLocale"])
                .output()
            {
                if out.status.success() {
                    let s = String::from_utf8_lossy(&out.stdout);
                    if let Some(lang) = Self::from_code(&s) {
                        return lang;
                    }
                }
            }
        }

        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            let mut cmd = std::process::Command::new("powershell");
            cmd.creation_flags(0x0800_0000);
            if let Ok(out) = cmd
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-Command",
                    "(Get-Culture).Name",
                ])
                .output()
            {
                if out.status.success() {
                    let s = String::from_utf8_lossy(&out.stdout);
                    if let Some(lang) = Self::from_code(&s) {
                        return lang;
                    }
                }
            }
        }

        Self::En
    }

    pub fn tr(self) -> &'static Translations {
        match self {
            Self::Es => &ES,
            Self::En => &EN,
            Self::Zh => &ZH,
            Self::De => &DE,
            Self::Fr => &FR,
        }
    }
}

pub struct Translations {
    pub app_subtitle: &'static str,
    // Navigation tabs
    pub nav_build: &'static str,
    pub nav_vms: &'static str,
    pub nav_boxes: &'static str,
    pub nav_settings: &'static str,

    // Tier 1 Universal Toolbar
    pub project_label: &'static str,
    pub browse_btn: &'static str,
    pub build_shortcut_btn: &'static str,
    pub theme_dark_tip: &'static str,
    pub theme_light_tip: &'static str,
    pub help_tip: &'static str,

    // Tier 2 Adaptive Context Toolbar
    pub ctx_target: &'static str,
    pub ctx_component: &'static str,
    pub ctx_package: &'static str,
    pub ctx_profile: &'static str,
    pub opt_all: &'static str,
    pub opt_single: &'static str,

    // Build view
    pub build_heading: &'static str,
    pub detected_project_card: &'static str,
    pub field_path: &'static str,
    pub field_stack: &'static str,
    pub field_version: &'static str,
    pub opt_keep_vm: &'static str,
    pub opt_clean_cache: &'static str,
    pub dist_heading: &'static str,
    pub dist_empty: &'static str,
    pub open_dist_btn: &'static str,
    pub refresh_btn: &'static str,

    // VMs view
    pub vms_heading: &'static str,
    pub vms_desc: &'static str,
    pub vm_running: &'static str,
    pub vm_stopped: &'static str,
    pub vm_not_created: &'static str,
    pub vm_up_btn: &'static str,
    pub vm_halt_btn: &'static str,
    pub vm_compact_btn: &'static str,
    pub vm_ide_btn: &'static str,
    pub ide_card_title: &'static str,
    pub ide_card_desc: &'static str,
    pub ide_machine_label: &'static str,
    pub ide_profile_label: &'static str,
    pub ide_no_launch_label: &'static str,
    pub ide_cmd_preview_label: &'static str,
    pub ide_workspace_title: &'static str,
    pub ide_open_workspace_btn: &'static str,
    pub ide_change_workspace_btn: &'static str,
    pub ide_copy_path_btn: &'static str,
    pub vm_resources_toggle: &'static str,
    pub vm_cpus_label: &'static str,
    pub vm_ram_label: &'static str,
    pub vm_save_resources_btn: &'static str,
    pub vm_apply_restart_btn: &'static str,
    pub vm_reset_autotune_btn: &'static str,
    pub vm_autotune_why_body: &'static str,
    pub vm_resources_over_warn: &'static str,
    pub vm_resources_running_hint: &'static str,
    pub ide_quick_help: &'static str,
    pub ide_detailed_guide_toggle: &'static str,
    pub ide_detailed_guide_body: &'static str,

    // Boxes & Storage view
    pub boxes_heading: &'static str,
    pub boxes_desc: &'static str,
    pub box_dir_label: &'static str,
    pub box_package_btn: &'static str,
    pub box_package_tip: &'static str,
    pub box_install_btn: &'static str,
    pub box_install_tip: &'static str,
    pub box_rebuild_btn: &'static str,
    pub box_rebuild_tip: &'static str,
    pub box_publish_btn: &'static str,
    pub box_publish_tip: &'static str,
    pub box_missing_title: &'static str,
    pub box_missing_desc: &'static str,
    pub box_source_github_btn: &'static str,
    pub box_source_build_btn: &'static str,
    pub vm_destroy_btn: &'static str,
    pub vm_halt_all_btn: &'static str,
    pub delete_btn: &'static str,
    pub confirm_delete_title: &'static str,
    pub confirm_delete_btn: &'static str,
    pub boxes_installed_card: &'static str,
    pub boxes_none: &'static str,
    pub box_archives_card: &'static str,
    pub box_archives_empty: &'static str,
    pub box_detected_dirs: &'static str,
    pub storage_card: &'static str,
    pub free_of: &'static str,
    pub disk_used: &'static str,

    // Settings & Diagnostics view
    pub settings_heading: &'static str,
    pub defaults_card: &'static str,
    pub lang_label: &'static str,
    pub lang_auto: &'static str,
    pub staging_dir_label: &'static str,
    pub save_defaults_btn: &'static str,
    pub reset_defaults_btn: &'static str,
    pub tune_host_btn: &'static str,
    pub diag_card: &'static str,
    pub diag_desc: &'static str,
    pub run_doctor_btn: &'static str,
    pub clean_compiler_cache_btn: &'static str,

    // Persistent Bottom Dock
    pub status_ready: &'static str,
    pub status_running: &'static str,
    pub status_ok: &'static str,
    pub status_failed: &'static str,
    pub toggle_logs_btn: &'static str,
    pub copy_logs_btn: &'static str,
    pub clear_logs_btn: &'static str,
    pub open_log_btn: &'static str,
    pub maximize_logs_btn: &'static str,
    pub restore_logs_btn: &'static str,
    pub build_now_btn: &'static str,
    pub cancel_btn: &'static str,

    // Folder picker dialog
    pub picker_title: &'static str,
    pub picker_current: &'static str,
    pub picker_up: &'static str,
    pub picker_select: &'static str,
    pub picker_close: &'static str,

    // Contextual Help Modal
    pub help_modal_title: &'static str,
    pub help_shortcuts_title: &'static str,
    pub help_shortcuts_body: &'static str,
    pub help_build_title: &'static str,
    pub help_build_body: &'static str,
    pub help_vms_title: &'static str,
    pub help_vms_body: &'static str,
    pub help_boxes_title: &'static str,
    pub help_boxes_body: &'static str,
    pub help_settings_title: &'static str,
    pub help_settings_body: &'static str,
}

pub static ES: Translations = Translations {
    app_subtitle: "Forja universal de compilación offline multilenguaje",
    nav_build: "Compilar",
    nav_vms: "Máquinas (VMs)",
    nav_boxes: "Boxes y discos",
    nav_settings: "Ajustes",

    project_label: "Proyecto:",
    browse_btn: "Explorar…",
    build_shortcut_btn: "▶ Compilar (F5)",
    theme_dark_tip: "Cambiar a tema oscuro",
    theme_light_tip: "Cambiar a tema claro",
    help_tip: "Ayuda contextual (F1)",

    ctx_target: "Destino:",
    ctx_component: "Componente:",
    ctx_package: "Empaque:",
    ctx_profile: "Perfil:",
    opt_all: "Todos",
    opt_single: "Único",

    build_heading: "Compilación de proyecto",
    detected_project_card: "Detección automática del proyecto",
    field_path: "Ruta activa:",
    field_stack: "Tecnología:",
    field_version: "Versión:",
    opt_keep_vm: "Mantener máquina virtual encendida al terminar",
    opt_clean_cache: "Limpiar caché de compilación antes de compilar",
    dist_heading: "Artefactos generados en dist/",
    dist_empty: "Todavía no hay binarios ni paquetes en la carpeta dist/ de este proyecto.",
    open_dist_btn: "Abrir carpeta dist/",
    refresh_btn: "Actualizar",

    vms_heading: "Estado y control de máquinas virtuales",
    vms_desc: "Gestiona los nodos aislados de compilación en modo headless sobre VirtualBox.",
    vm_running: "Encendida",
    vm_stopped: "Apagada",
    vm_not_created: "No creada",
    vm_up_btn: "▶ Encender",
    vm_halt_btn: "⏹ Apagar",
    vm_compact_btn: "Compactar VDI",
    vm_ide_btn: "VS Code Remote",
    ide_card_title: "IDE Remoto (VS Code Remote-SSH)",
    ide_card_desc: "Arranca la VM, registra automáticamente el alias SSH en ~/.ssh/config, inyecta el perfil .vscode y abre el proyecto en VS Code.",
    ide_machine_label: "Máquina:",
    ide_profile_label: "Perfil IDE:",
    ide_no_launch_label: "Solo configurar SSH y .vscode (sin abrir VS Code)",
    ide_cmd_preview_label: "Comando CLI equivalente:",
    ide_workspace_title: "Carpeta local sincronizada (Host)  ⇄  VM (/workspace)",
    ide_open_workspace_btn: "📂 Abrir carpeta",
    ide_change_workspace_btn: "📁 Cambiar",
    ide_copy_path_btn: "📋 Copiar ruta",
    vm_resources_toggle: "⚙ Recursos (CPU / RAM)",
    vm_cpus_label: "vCPUs:",
    vm_ram_label: "RAM:",
    vm_save_resources_btn: "💾 Guardar",
    vm_apply_restart_btn: "🔄 Aplicar y reiniciar",
    vm_reset_autotune_btn: "↩ Auto-tune",
    vm_autotune_why_body: "50% de núcleos físicos (sin SMT) y ~33% de la RAM del host para mantener el equipo fluido durante compilaciones intensivas.",
    vm_resources_over_warn: "⚠ Supera la recomendación de auto-tune: puede ralentizar el equipo anfitrión.",
    vm_resources_running_hint: "ℹ VM encendida: guarda para el próximo arranque o pulsa «Aplicar y reiniciar».",
    ide_quick_help: "Uso rápido: 1) Elige máquina y perfil  2) Pulsa «VS Code Remote»  3) Empieza a programar dentro de /workspace.",
    ide_detailed_guide_toggle: "Guía detallada de uso (requisitos, perfiles y conexión manual)",
    ide_detailed_guide_body: "• Requisitos previos: tener Visual Studio Code instalado con la extensión «Remote - SSH» (ms-vscode-remote.remote-ssh).\n• Qué hace automáticamente:\n  1. Enciende la VM seleccionada (vagrant up) si estaba detenida.\n  2. Extrae la clave SSH y escribe un bloque idempotente en ~/.ssh/config (alias dev-forge-linux / dev-forge-windows).\n  3. Genera .vscode/extensions.json y .vscode/settings.json en el proyecto según el perfil.\n  4. Lanza «code --folder-uri vscode-remote://ssh-remote+dev-forge-.../workspace».\n• Perfiles disponibles:\n  - full: Rust, Python, C/C++ y Web.\n  - rust: rust-analyzer, CodeLLDB y formato rustfmt.\n  - python: Pylance, Ruff y depuración Python.\n  - cpp: clangd, CMake Tools y CodeLLDB.\n  - web: ESLint, Prettier y TypeScript/Svelte.\n• Modo --no-launch: útil si prefieres conectar manualmente (F1 -> Remote-SSH: Connect to Host...) o usar otro editor compatible con SSH.",

    boxes_heading: "Boxes pre-compiladas y almacenamiento",
    boxes_desc: "Empaqueta o reutiliza imágenes .box en unidades locales o externas sin pasar por Ansible.",
    box_dir_label: "Carpeta de archivos .box:",
    box_package_btn: "Empaquetar box",
    box_package_tip: "Exporta la VM actual como archivo .box reutilizable",
    box_install_btn: "Instalar .box",
    box_install_tip: "Registra el archivo .box seleccionado en Vagrant",
    box_rebuild_btn: "Reconstruir box",
    box_rebuild_tip: "Crea y aprovisiona la VM desde cero y genera un nuevo .box",
    box_publish_btn: "Publicar en GitHub",
    box_publish_tip: "Divide si supera 2 GB y sube el .box a GitHub Releases",
    box_missing_title: "Box no instalada en Vagrant",
    box_missing_desc: "La box precompilada no esta instalada todavia. Elige si deseas descargarla desde GitHub Releases (rapido) o crearla y aprovisionarla localmente desde cero (mas lento).",
    box_source_github_btn: "Descargar desde GitHub (Recomendado)",
    box_source_build_btn: "Crear / aprovisionar localmente",
    vm_destroy_btn: "Eliminar VM",
    vm_halt_all_btn: "Detener todas",
    delete_btn: "Eliminar",
    confirm_delete_title: "Confirmar eliminacion",
    confirm_delete_btn: "Si, eliminar",
    boxes_installed_card: "Boxes registradas en Vagrant",
    boxes_none: "No se detectaron boxes registradas en Vagrant.",
    box_archives_card: "Archivos .box encontrados en la carpeta",
    box_archives_empty: "No hay archivos .box en la carpeta seleccionada.",
    box_detected_dirs: "Ubicaciones con boxes detectadas:",
    storage_card: "Espacio disponible en unidades montadas",
    free_of: "libres de",
    disk_used: "usado",

    settings_heading: "Ajustes predeterminados y diagnóstico",
    defaults_card: "Preferencias por defecto (~/.dev-forge/config.toml)",
    lang_label: "Idioma de la interfaz:",
    lang_auto: "Automático (según sistema operativo)",
    staging_dir_label: "Carpeta temporal de staging (compactación):",
    save_defaults_btn: "Guardar predeterminados",
    reset_defaults_btn: "Restablecer valores",
    tune_host_btn: "Auto-dimensionar host",
    diag_card: "Diagnóstico y depuración",
    diag_desc: "Herramientas de verificación pre-vuelo del hipervisor, red, KVM y caché persistente.",
    run_doctor_btn: "Ejecutar diagnóstico",
    clean_compiler_cache_btn: "Vaciar caché de compiladores",

    status_ready: "Listo",
    status_running: "Ejecutando tarea en segundo plano…",
    status_ok: "Operación completada con éxito",
    status_failed: "La operación terminó con errores",
    toggle_logs_btn: "Consola",
    copy_logs_btn: "Copiar",
    clear_logs_btn: "Limpiar",
    open_log_btn: "Abrir log",
    maximize_logs_btn: "Ampliar",
    restore_logs_btn: "Restaurar",
    build_now_btn: "▶ Compilar ahora",
    cancel_btn: "✖ Cancelar",

    picker_title: "Seleccionar carpeta",
    picker_current: "Carpeta actual:",
    picker_up: "⬆ Subir nivel",
    picker_select: "Seleccionar esta carpeta",
    picker_close: "Cancelar",

    help_modal_title: "Ayuda contextual de dev-forge",
    help_shortcuts_title: "Atajos rápidos de teclado",
    help_shortcuts_body: "• F5: Iniciar compilación inmediata con las opciones activas.\n• Ctrl+L: Limpiar la consola de logs inferior.\n• F1: Abrir esta ayuda contextual según la vista activa.\n• Esc: Cerrar ventanas emergentes.",
    help_build_title: "Vista: Compilar proyecto",
    help_build_body: "1. Selecciona un proyecto reciente o pulsa «Explorar…» en la barra superior.\n2. Ajusta el destino (Linux, Windows, macOS o Todos), el componente (CLI, GUI o Todos) y el formato de salida en la barra contextual.\n3. Pulsa «Compilar ahora» (o F5). Los binarios CLI (<app>-linux-amd64-cli / <app>-windows-amd64.exe), GUI portables (-gui-portable-) e instaladores aparecerán en dist/.",
    help_vms_title: "Vista: Máquinas virtuales (VMs)",
    help_vms_body: "• forge-linux: Nodo Debian 12 headless para compilación en Linux.\n• forge-windows: Nodo Windows Server Core para MSVC, WiX y Tauri.\n• forge-runner: Nodo aislado para verificación de pipelines CI/CD.\nUsa «Compactar VDI» para reclamar espacio físico en el disco anfitrión.",
    help_boxes_title: "Vista: Boxes y almacenamiento",
    help_boxes_body: "Permite guardar o instalar archivos .box pre-compilados en unidades externas (por ejemplo discos USB) para crear máquinas listas en segundos sin volver a ejecutar el aprovisionamiento de Ansible.",
    help_settings_title: "Vista: Ajustes y diagnóstico",
    help_settings_body: "Guarda tus valores predeterminados en ~/.dev-forge/config.toml (idioma, tema, perfil de compilación y carpetas). Desde la tarjeta «Diagnóstico y depuración» puedes lanzar dev-forge doctor para verificar VT-x/AMD-V, KVM, puertos y VirtualBox.",
};

pub static EN: Translations = Translations {
    app_subtitle: "Universal offline multi-language build forge",
    nav_build: "Build",
    nav_vms: "Machines (VMs)",
    nav_boxes: "Boxes & disks",
    nav_settings: "Settings",

    project_label: "Project:",
    browse_btn: "Browse…",
    build_shortcut_btn: "▶ Build (F5)",
    theme_dark_tip: "Switch to dark theme",
    theme_light_tip: "Switch to light theme",
    help_tip: "Contextual help (F1)",

    ctx_target: "Target:",
    ctx_component: "Component:",
    ctx_package: "Package:",
    ctx_profile: "Profile:",
    opt_all: "All",
    opt_single: "Single",

    build_heading: "Project compilation",
    detected_project_card: "Automatic project detection",
    field_path: "Active path:",
    field_stack: "Stack:",
    field_version: "Version:",
    opt_keep_vm: "Keep virtual machine running after build",
    opt_clean_cache: "Clean build cache before compiling",
    dist_heading: "Generated artifacts in dist/",
    dist_empty: "No binaries or packages found in this project's dist/ directory yet.",
    open_dist_btn: "Open dist/ folder",
    refresh_btn: "Refresh",

    vms_heading: "Virtual machine status & control",
    vms_desc: "Manage isolated headless build nodes running on VirtualBox.",
    vm_running: "Running",
    vm_stopped: "Stopped",
    vm_not_created: "Not created",
    vm_up_btn: "▶ Start",
    vm_halt_btn: "⏹ Stop",
    vm_compact_btn: "Compact VDI",
    vm_ide_btn: "VS Code Remote",
    ide_card_title: "Remote IDE (VS Code Remote-SSH)",
    ide_card_desc: "Starts the VM, registers the SSH alias in ~/.ssh/config automatically, injects the .vscode profile, and opens the project in VS Code.",
    ide_machine_label: "Machine:",
    ide_profile_label: "IDE Profile:",
    ide_no_launch_label: "Configure SSH & .vscode only (do not open VS Code)",
    ide_cmd_preview_label: "Equivalent CLI command:",
    ide_workspace_title: "Synced local folder (Host)  ⇄  VM (/workspace)",
    ide_open_workspace_btn: "📂 Open folder",
    ide_change_workspace_btn: "📁 Change",
    ide_copy_path_btn: "📋 Copy path",
    vm_resources_toggle: "⚙ Resources (CPU / RAM)",
    vm_cpus_label: "vCPUs:",
    vm_ram_label: "RAM:",
    vm_save_resources_btn: "💾 Save",
    vm_apply_restart_btn: "🔄 Apply & restart",
    vm_reset_autotune_btn: "↩ Auto-tune",
    vm_autotune_why_body: "50% of physical cores (excluding SMT) and ~33% of host RAM to keep the host responsive during heavy builds.",
    vm_resources_over_warn: "⚠ Exceeds auto-tune recommendation: may slow down the host machine.",
    vm_resources_running_hint: "ℹ VM is running: save for next boot or click 'Apply & restart'.",
    ide_quick_help: "Quick start: 1) Choose machine & profile  2) Click «VS Code Remote»  3) Start coding inside /workspace.",
    ide_detailed_guide_toggle: "Detailed usage guide (prerequisites, profiles & manual connect)",
    ide_detailed_guide_body: "• Prerequisites: Visual Studio Code installed with the «Remote - SSH» extension (ms-vscode-remote.remote-ssh).\n• What it does automatically:\n  1. Boots the selected VM (vagrant up) if stopped.\n  2. Extracts SSH keys and writes an idempotent block in ~/.ssh/config (alias dev-forge-linux / dev-forge-windows).\n  3. Creates .vscode/extensions.json and .vscode/settings.json in your project for the chosen profile.\n  4. Launches «code --folder-uri vscode-remote://ssh-remote+dev-forge-.../workspace».\n• Available profiles:\n  - full: Rust, Python, C/C++, and Web.\n  - rust: rust-analyzer, CodeLLDB, and rustfmt.\n  - python: Pylance, Ruff, and Python debugging.\n  - cpp: clangd, CMake Tools, and CodeLLDB.\n  - web: ESLint, Prettier, and TypeScript/Svelte.\n• --no-launch mode: ideal if you prefer connecting manually (F1 -> Remote-SSH: Connect to Host...) or using another SSH-capable editor.",

    boxes_heading: "Pre-baked boxes & storage",
    boxes_desc: "Package or reuse .box images on local or external drives without re-running Ansible.",
    box_dir_label: ".box files directory:",
    box_package_btn: "Package box",
    box_package_tip: "Export the current VM as a reusable .box archive",
    box_install_btn: "Install .box",
    box_install_tip: "Register the selected .box archive in Vagrant",
    box_rebuild_btn: "Rebuild box",
    box_rebuild_tip: "Provision the VM from scratch and package a fresh .box",
    box_publish_btn: "Publish to GitHub",
    box_publish_tip: "Split if > 2 GB and upload the .box to GitHub Releases",
    box_missing_title: "Box not installed in Vagrant",
    box_missing_desc: "The prebuilt box is not installed yet. Choose whether to download it from GitHub Releases (fast) or build and provision it locally from scratch (slower).",
    box_source_github_btn: "Download from GitHub (Recommended)",
    box_source_build_btn: "Build / provision locally",
    vm_destroy_btn: "Destroy VM",
    vm_halt_all_btn: "Halt all",
    delete_btn: "Delete",
    confirm_delete_title: "Confirm deletion",
    confirm_delete_btn: "Yes, delete",
    boxes_installed_card: "Vagrant registered boxes",
    boxes_none: "No registered Vagrant boxes detected.",
    box_archives_card: ".box archives found in selected folder",
    box_archives_empty: "No .box files found in the selected folder.",
    box_detected_dirs: "Detected box locations:",
    storage_card: "Available space on mounted drives",
    free_of: "free of",
    disk_used: "used",

    settings_heading: "Default settings & diagnostics",
    defaults_card: "Default preferences (~/.dev-forge/config.toml)",
    lang_label: "Interface language:",
    lang_auto: "Automatic (match operating system)",
    staging_dir_label: "Temporary staging folder (compaction):",
    save_defaults_btn: "Save defaults",
    reset_defaults_btn: "Reset defaults",
    tune_host_btn: "Auto-tune host",
    diag_card: "Diagnostics & debugging",
    diag_desc: "Pre-flight verification tools for hypervisor, networking, KVM, and persistent cache.",
    run_doctor_btn: "Run diagnostics",
    clean_compiler_cache_btn: "Clean compiler cache",

    status_ready: "Ready",
    status_running: "Running background task…",
    status_ok: "Operation completed successfully",
    status_failed: "Operation finished with errors",
    toggle_logs_btn: "Console",
    copy_logs_btn: "Copy",
    clear_logs_btn: "Clear",
    open_log_btn: "Open log",
    maximize_logs_btn: "Maximize",
    restore_logs_btn: "Restore",
    build_now_btn: "▶ Build now",
    cancel_btn: "✖ Cancel",

    picker_title: "Select folder",
    picker_current: "Current folder:",
    picker_up: "⬆ Parent folder",
    picker_select: "Select this folder",
    picker_close: "Cancel",

    help_modal_title: "dev-forge contextual help",
    help_shortcuts_title: "Keyboard shortcuts",
    help_shortcuts_body: "• F5: Start build immediately with active options.\n• Ctrl+L: Clear the bottom log console.\n• F1: Open contextual help for the active view.\n• Esc: Close modal dialogs.",
    help_build_title: "View: Project compilation",
    help_build_body: "1. Pick a recent project or click 'Browse…' in the top bar.\n2. Choose Target (Linux, Windows, macOS, or All), Component (CLI, GUI, or All), and Package format in the context bar.\n3. Click 'Build now' (or F5). CLI binaries (<app>-linux-amd64-cli / <app>-windows-amd64.exe), portable GUI binaries (-gui-portable-), and installers will appear in dist/.",
    help_vms_title: "View: Virtual machines (VMs)",
    help_vms_body: "• forge-linux: Headless Debian 12 node for Linux builds.\n• forge-windows: Windows Server Core node for MSVC, WiX, and Tauri.\n• forge-runner: Isolated node for CI/CD pipeline verification.\nUse 'Compact VDI' to reclaim physical disk space on the host.",
    help_boxes_title: "View: Boxes & storage",
    help_boxes_body: "Save or install pre-baked .box archives on external drives (such as USB SSD/HDD) to spin up ready-to-build VMs in seconds without running Ansible provisioning again.",
    help_settings_title: "View: Settings & diagnostics",
    help_settings_body: "Persist your default preferences in ~/.dev-forge/config.toml (language, theme, build profile, and directories). Use the 'Diagnostics & debugging' card to run dev-forge doctor.",
};

pub static ZH: Translations = Translations {
    app_subtitle: "通用离线多语言编译锻造平台",
    nav_build: "构建编译",
    nav_vms: "虚拟机 (VMs)",
    nav_boxes: "镜像与存储",
    nav_settings: "设置与诊断",

    project_label: "项目:",
    browse_btn: "浏览…",
    build_shortcut_btn: "▶ 构建 (F5)",
    theme_dark_tip: "切换至深色主题",
    theme_light_tip: "切换至浅色主题",
    help_tip: "上下文帮助 (F1)",

    ctx_target: "目标平台:",
    ctx_component: "组件:",
    ctx_package: "打包格式:",
    ctx_profile: "构建模式:",
    opt_all: "全部",
    opt_single: "单文件",

    build_heading: "项目构建与打包",
    detected_project_card: "项目自动识别",
    field_path: "当前路径:",
    field_stack: "技术栈:",
    field_version: "版本号:",
    opt_keep_vm: "构建完成后保持虚拟机运行",
    opt_clean_cache: "构建前清理编译缓存",
    dist_heading: "dist/ 已生成产物",
    dist_empty: "当前项目的 dist/ 目录中暂无构建产物。",
    open_dist_btn: "打开 dist/ 目录",
    refresh_btn: "刷新",

    vms_heading: "虚拟机状态与控制",
    vms_desc: "管理基于 VirtualBox 的隔离无头编译节点。",
    vm_running: "运行中",
    vm_stopped: "已停止",
    vm_not_created: "未创建",
    vm_up_btn: "▶ 启动",
    vm_halt_btn: "⏹ 停止",
    vm_compact_btn: "压缩 VDI",
    vm_ide_btn: "VS Code 远程",
    ide_card_title: "远程 IDE (VS Code Remote-SSH)",
    ide_card_desc: "启动虚拟机，自动在 ~/.ssh/config 中注册 SSH 别名，注入 .vscode 配置文件并打开 VS Code。",
    ide_machine_label: "虚拟机：",
    ide_profile_label: "IDE 配置：",
    ide_no_launch_label: "仅配置 SSH 和 .vscode（不打开 VS Code）",
    ide_cmd_preview_label: "等效 CLI 命令：",
    ide_workspace_title: "本地同步文件夹 (宿主机)  ⇄  VM (/workspace)",
    ide_open_workspace_btn: "📂 打开文件夹",
    ide_change_workspace_btn: "📁 更改",
    ide_copy_path_btn: "📋 复制路径",
    vm_resources_toggle: "⚙ 资源 (CPU / 内存)",
    vm_cpus_label: "vCPUs:",
    vm_ram_label: "内存:",
    vm_save_resources_btn: "💾 保存",
    vm_apply_restart_btn: "🔄 应用并重启",
    vm_reset_autotune_btn: "↩ 自动调优",
    vm_autotune_why_body: "使用 50% 物理核心（不含超线程）与约 33% 宿主机内存，以在高负载编译时保持宿主机流畅。",
    vm_resources_over_warn: "⚠ 超出自动调优建议值：可能会导致宿主机变慢。",
    vm_resources_running_hint: "ℹ 虚拟机运行中：保存后将在下次启动生效，或点击“应用并重启”。",
    ide_quick_help: "快速上手：1) 选择虚拟机与配置  2) 点击「VS Code 远程」  3) 在 /workspace 中开始开发。",
    ide_detailed_guide_toggle: "详细使用指南（前提条件、配置文件与手动连接）",
    ide_detailed_guide_body: "• 前提条件：安装 Visual Studio Code 及「Remote - SSH」扩展 (ms-vscode-remote.remote-ssh)。\n• 自动执行的步骤：\n  1. 若虚拟机未运行则自动启动 (vagrant up)。\n  2. 提取 SSH 密钥并在 ~/.ssh/config 中幂等写入主机别名 (dev-forge-linux / dev-forge-windows)。\n  3. 按所选配置生成 .vscode/extensions.json 与 .vscode/settings.json。\n  4. 启动 «code --folder-uri vscode-remote://ssh-remote+dev-forge-.../workspace»。\n• 可用配置：full、rust、python、cpp、web。\n• --no-launch 模式：仅写入 SSH 与 .vscode 配置，便于手动连接或使用其他支持 SSH 的编辑器。",

    boxes_heading: "预构建 Box 镜像与存储",
    boxes_desc: "在本地或外部磁盘上打包或复用 .box 镜像，无需重复运行 Ansible。",
    box_dir_label: ".box 存放目录:",
    box_package_btn: "打包镜像",
    box_package_tip: "将当前虚拟机导出为可复用的 .box 镜像",
    box_install_btn: "安装 .box",
    box_install_tip: "在 Vagrant 中注册所选 .box 镜像",
    box_rebuild_btn: "重建镜像",
    box_rebuild_tip: "从头配置虚拟机并重新打包 .box",
    box_publish_btn: "发布到 GitHub",
    box_publish_tip: "超过 2 GB 自动分卷并上传至 GitHub Releases",
    box_missing_title: "Vagrant 中未安装镜像",
    box_missing_desc: "尚未安装预构建镜像。请选择从 GitHub Releases 下载（快速）或从头在本地构建和配置（较慢）。",
    box_source_github_btn: "从 GitHub 下载（推荐）",
    box_source_build_btn: "本地构建 / 配置",
    vm_destroy_btn: "删除虚拟机",
    vm_halt_all_btn: "停止全部",
    delete_btn: "删除",
    confirm_delete_title: "确认删除",
    confirm_delete_btn: "确认删除",
    boxes_installed_card: "Vagrant 已注册镜像",
    boxes_none: "未检测到 Vagrant 已注册镜像。",
    box_archives_card: "当前目录中的 .box 镜像文件",
    box_archives_empty: "所选目录中未找到 .box 文件。",
    box_detected_dirs: "已检测到的镜像位置:",
    storage_card: "已挂载磁盘可用空间",
    free_of: "可用 / 共",
    disk_used: "已用",

    settings_heading: "默认设置与环境诊断",
    defaults_card: "默认首选项 (~/.dev-forge/config.toml)",
    lang_label: "界面语言:",
    lang_auto: "自动（跟随操作系统）",
    staging_dir_label: "临时中转目录 (磁盘压缩):",
    save_defaults_btn: "保存默认设置",
    reset_defaults_btn: "重置设置",
    tune_host_btn: "自动调优宿主机",
    diag_card: "诊断与调试",
    diag_desc: "虚拟化硬件、网络端口、KVM 及持久缓存的预检工具。",
    run_doctor_btn: "运行环境诊断",
    clean_compiler_cache_btn: "清理编译器缓存",

    status_ready: "就绪",
    status_running: "正在后台执行任务…",
    status_ok: "操作成功完成",
    status_failed: "操作执行失败",
    toggle_logs_btn: "日志控制台",
    copy_logs_btn: "复制",
    clear_logs_btn: "清空",
    open_log_btn: "打开日志",
    maximize_logs_btn: "最大化",
    restore_logs_btn: "还原",
    build_now_btn: "▶ 立即构建",
    cancel_btn: "✖ 取消",

    picker_title: "选择文件夹",
    picker_current: "当前目录:",
    picker_up: "⬆ 上一级",
    picker_select: "选择此目录",
    picker_close: "取消",

    help_modal_title: "dev-forge 上下文帮助",
    help_shortcuts_title: "键盘快捷键",
    help_shortcuts_body: "• F5: 使用当前选项立即开始构建。\n• Ctrl+L: 清空底部日志控制台。\n• F1: 打开当前页面的上下文帮助。\n• Esc: 关闭弹窗。",
    help_build_title: "视图：构建编译",
    help_build_body: "1. 在顶部选择最近项目或点击“浏览…”选择目录。\n2. 在上下文工具栏选择目标平台、组件（CLI / GUI）和打包格式。\n3. 点击“立即构建”（或按 F5），构建完成的产物将输出到 dist/ 目录。",
    help_vms_title: "视图：虚拟机 (VMs)",
    help_vms_body: "• forge-linux: Debian 12 无头 Linux 编译节点。\n• forge-windows: Windows Server Core 编译节点。\n• forge-runner: 隔离 CI/CD 验证节点。\n点击“压缩 VDI”可回收宿主机磁盘空间。",
    help_boxes_title: "视图：镜像与存储",
    help_boxes_body: "可将预配置的 .box 镜像保存到外置硬盘，随时快速导入创建虚拟机，无需重新执行 Ansible 配置。",
    help_settings_title: "视图：设置与诊断",
    help_settings_body: "在 ~/.dev-forge/config.toml 中保存默认配置，并通过“诊断与调试”卡片运行 dev-forge doctor 检查宿主机环境。",
};

pub static DE: Translations = Translations {
    app_subtitle: "Universelle mehrsprachige Offline-Build-Schmiede",
    nav_build: "Kompilieren",
    nav_vms: "Maschinen (VMs)",
    nav_boxes: "Boxes & Speicher",
    nav_settings: "Einstellungen",

    project_label: "Projekt:",
    browse_btn: "Durchsuchen…",
    build_shortcut_btn: "▶ Build (F5)",
    theme_dark_tip: "Zum dunklen Design wechseln",
    theme_light_tip: "Zum hellen Design wechseln",
    help_tip: "Kontexthilfe (F1)",

    ctx_target: "Ziel:",
    ctx_component: "Komponente:",
    ctx_package: "Paket:",
    ctx_profile: "Profil:",
    opt_all: "Alle",
    opt_single: "Einzeln",

    build_heading: "Projektkompilierung",
    detected_project_card: "Automatische Projekterkennung",
    field_path: "Aktiver Pfad:",
    field_stack: "Technologie:",
    field_version: "Version:",
    opt_keep_vm: "Virtuelle Maschine nach dem Build eingeschaltet lassen",
    opt_clean_cache: "Build-Cache vor dem Kompilieren leeren",
    dist_heading: "Erstellte Artefakte in dist/",
    dist_empty: "Noch keine Binärdateien oder Pakete im Ordner dist/ vorhanden.",
    open_dist_btn: "Ordner dist/ öffnen",
    refresh_btn: "Aktualisieren",

    vms_heading: "Status und Steuerung virtueller Maschinen",
    vms_desc: "Verwalten Sie isolierte Headless-Build-Knoten unter VirtualBox.",
    vm_running: "Aktiv",
    vm_stopped: "Gestoppt",
    vm_not_created: "Nicht erstellt",
    vm_up_btn: "▶ Starten",
    vm_halt_btn: "⏹ Stoppen",
    vm_compact_btn: "VDI komprimieren",
    vm_ide_btn: "VS Code Remote",
    ide_card_title: "Remote-IDE (VS Code Remote-SSH)",
    ide_card_desc: "Startet die VM, registriert den SSH-Alias in ~/.ssh/config, injiziert das .vscode-Profil und öffnet VS Code.",
    ide_machine_label: "Maschine:",
    ide_profile_label: "IDE-Profil:",
    ide_no_launch_label: "Nur SSH & .vscode konfigurieren (VS Code nicht öffnen)",
    ide_cmd_preview_label: "Entsprechender CLI-Befehl:",
    ide_workspace_title: "Synchronisierter lokaler Ordner (Host)  ⇄  VM (/workspace)",
    ide_open_workspace_btn: "📂 Ordner öffnen",
    ide_change_workspace_btn: "📁 Ändern",
    ide_copy_path_btn: "📋 Pfad kopieren",
    vm_resources_toggle: "⚙ Ressourcen (CPU / RAM)",
    vm_cpus_label: "vCPUs:",
    vm_ram_label: "RAM:",
    vm_save_resources_btn: "💾 Speichern",
    vm_apply_restart_btn: "🔄 Anwenden & Neustart",
    vm_reset_autotune_btn: "↩ Auto-Tune",
    vm_autotune_why_body: "50% der physischen Kerne (ohne SMT) und ~33% des Host-RAM, damit der Host bei intensiven Builds flüssig bleibt.",
    vm_resources_over_warn: "⚠ Überschreitet die Auto-Tune-Empfehlung: kann den Host verlangsamen.",
    vm_resources_running_hint: "ℹ VM läuft: für nächsten Start speichern oder „Anwenden & Neustart“ klicken.",
    ide_quick_help: "Schnellstart: 1) Maschine & Profil wählen  2) «VS Code Remote» klicken  3) Direkt in /workspace entwickeln.",
    ide_detailed_guide_toggle: "Ausführliche Anleitung (Voraussetzungen, Profile & manuelle Verbindung)",
    ide_detailed_guide_body: "• Voraussetzungen: Visual Studio Code mit der Erweiterung «Remote - SSH» (ms-vscode-remote.remote-ssh).\n• Automatische Schritte:\n  1. Startet die gewählte VM (vagrant up), falls sie gestoppt ist.\n  2. Extrahiert SSH-Schlüssel und pflegt einen idempotenten Block in ~/.ssh/config (dev-forge-linux / dev-forge-windows).\n  3. Erstellt .vscode/extensions.json und .vscode/settings.json gemäß Profil.\n  4. Öffnet «code --folder-uri vscode-remote://ssh-remote+dev-forge-.../workspace».\n• Verfügbare Profile: full, rust, python, cpp, web.\n• Modus --no-launch: konfiguriert nur SSH & .vscode für manuelle Verbindungen (F1 -> Remote-SSH: Connect to Host...).",

    boxes_heading: "Vorkompilierte Boxes & Speicher",
    boxes_desc: "Verpacken oder installieren Sie .box-Abbilder auf lokalen oder externen Laufwerken ohne Ansible-Neulauf.",
    box_dir_label: "Ordner für .box-Dateien:",
    box_package_btn: "Box verpacken",
    box_package_tip: "Aktuelle VM als wiederverwendbare .box-Datei exportieren",
    box_install_btn: ".box installieren",
    box_install_tip: "Ausgewählte .box-Datei in Vagrant registrieren",
    box_rebuild_btn: "Box neu bauen",
    box_rebuild_tip: "VM von Grund auf neu provisionieren und verpacken",
    box_publish_btn: "Auf GitHub veröffentlichen",
    box_publish_tip: "Bei > 2 GB teilen und auf GitHub Releases hochladen",
    box_missing_title: "Box nicht in Vagrant installiert",
    box_missing_desc: "Die vorgefertigte Box ist noch nicht installiert. Wähle, ob sie von GitHub Releases heruntergeladen (schnell) oder lokal von Grund auf erstellt werden soll (langsamer).",
    box_source_github_btn: "Von GitHub herunterladen (Empfohlen)",
    box_source_build_btn: "Lokal erstellen / provisionieren",
    vm_destroy_btn: "VM löschen",
    vm_halt_all_btn: "Alle stoppen",
    delete_btn: "Löschen",
    confirm_delete_title: "Löschen bestätigen",
    confirm_delete_btn: "Ja, löschen",
    boxes_installed_card: "In Vagrant registrierte Boxes",
    boxes_none: "Keine registrierten Vagrant-Boxes gefunden.",
    box_archives_card: "Gefundene .box-Dateien im Ordner",
    box_archives_empty: "Keine .box-Dateien im ausgewählten Ordner gefunden.",
    box_detected_dirs: "Erkannte Box-Speicherorte:",
    storage_card: "Freier Speicherplatz auf Laufwerken",
    free_of: "frei von",
    disk_used: "belegt",

    settings_heading: "Standardeinstellungen & Diagnose",
    defaults_card: "Standardvorgaben (~/.dev-forge/config.toml)",
    lang_label: "Oberflächensprache:",
    lang_auto: "Automatisch (Betriebssystemsprache)",
    staging_dir_label: "Temporärer Staging-Ordner (Komprimierung):",
    save_defaults_btn: "Standards speichern",
    reset_defaults_btn: "Zurücksetzen",
    tune_host_btn: "Host automatisch anpassen",
    diag_card: "Diagnose und Fehlersuche",
    diag_desc: "Vorabprüfung für Hypervisor, Netzwerkports, KVM und persistenten Cache.",
    run_doctor_btn: "Diagnose ausführen",
    clean_compiler_cache_btn: "Compiler-Cache leeren",

    status_ready: "Bereit",
    status_running: "Hintergrundaufgabe läuft…",
    status_ok: "Vorgang erfolgreich abgeschlossen",
    status_failed: "Vorgang mit Fehlern beendet",
    toggle_logs_btn: "Konsole",
    copy_logs_btn: "Kopieren",
    clear_logs_btn: "Leeren",
    open_log_btn: "Log öffnen",
    maximize_logs_btn: "Maximieren",
    restore_logs_btn: "Wiederherstellen",
    build_now_btn: "▶ Jetzt kompilieren",
    cancel_btn: "✖ Abbrechen",

    picker_title: "Ordner auswählen",
    picker_current: "Aktueller Ordner:",
    picker_up: "⬆ Übergeordneter Ordner",
    picker_select: "Diesen Ordner wählen",
    picker_close: "Abbrechen",

    help_modal_title: "Kontexthilfe — dev-forge",
    help_shortcuts_title: "Tastenkombinationen",
    help_shortcuts_body: "• F5: Kompilierung sofort starten.\n• Strg+L: Log-Konsole leeren.\n• F1: Kontexthilfe zur aktuellen Ansicht öffnen.\n• Esc: Dialogfenster schließen.",
    help_build_title: "Ansicht: Projekt kompilieren",
    help_build_body: "1. Wählen Sie oben ein Projekt aus oder klicken Sie auf „Durchsuchen…“.\n2. Passen Sie Zielplattform, Komponente und Paketformat in der Kontextleiste an.\n3. Klicken Sie auf „Jetzt kompilieren“ (F5). Alle Artefakte erscheinen in dist/.",
    help_vms_title: "Ansicht: Virtuelle Maschinen (VMs)",
    help_vms_body: "• forge-linux: Headless Debian-12-Build-Knoten.\n• forge-windows: Windows-Server-Core-Knoten für MSVC, WiX und Tauri.\n• forge-runner: Isolierter CI/CD-Runner.\nNutzen Sie „VDI komprimieren“, um Speicherplatz freizugeben.",
    help_boxes_title: "Ansicht: Boxes & Speicher",
    help_boxes_body: "Speichern oder installieren Sie fertige .box-Dateien auf externen USB-Laufwerken, um VMs sofort ohne erneutes Ansible-Provisioning bereitzustellen.",
    help_settings_title: "Ansicht: Einstellungen & Diagnose",
    help_settings_body: "Speichern Sie Ihre Standardwerte in ~/.dev-forge/config.toml und prüfen Sie mit „Diagnose ausführen (doctor)“ Hypervisor, KVM und Ports.",
};

pub static FR: Translations = Translations {
    app_subtitle: "Forge universelle de compilation hors ligne multilingue",
    nav_build: "Compiler",
    nav_vms: "Machines (VMs)",
    nav_boxes: "Boxes et disques",
    nav_settings: "Paramètres",

    project_label: "Projet :",
    browse_btn: "Parcourir…",
    build_shortcut_btn: "▶ Compiler (F5)",
    theme_dark_tip: "Passer au thème sombre",
    theme_light_tip: "Passer au thème clair",
    help_tip: "Aide contextuelle (F1)",

    ctx_target: "Cible :",
    ctx_component: "Composant :",
    ctx_package: "Format :",
    ctx_profile: "Profil :",
    opt_all: "Tous",
    opt_single: "Unique",

    build_heading: "Compilation du projet",
    detected_project_card: "Détection automatique du projet",
    field_path: "Chemin actif :",
    field_stack: "Technologie :",
    field_version: "Version :",
    opt_keep_vm: "Garder la machine virtuelle allumée après la compilation",
    opt_clean_cache: "Nettoyer le cache de compilation avant de compiler",
    dist_heading: "Artefacts générés dans dist/",
    dist_empty: "Aucun binaire ou paquet généré dans le dossier dist/ pour le moment.",
    open_dist_btn: "Ouvrir le dossier dist/",
    refresh_btn: "Actualiser",

    vms_heading: "État et contrôle des machines virtuelles",
    vms_desc: "Gérez les nœuds de compilation isolés en mode headless sur VirtualBox.",
    vm_running: "Allumée",
    vm_stopped: "Éteinte",
    vm_not_created: "Non créée",
    vm_up_btn: "▶ Démarrer",
    vm_halt_btn: "⏹ Arrêter",
    vm_compact_btn: "Compacter VDI",
    vm_ide_btn: "VS Code Remote",
    ide_card_title: "IDE distant (VS Code Remote-SSH)",
    ide_card_desc: "Démarre la VM, enregistre l'alias SSH dans ~/.ssh/config, injecte le profil .vscode et ouvre le projet dans VS Code.",
    ide_machine_label: "Machine :",
    ide_profile_label: "Profil IDE :",
    ide_no_launch_label: "Configurer uniquement SSH et .vscode (sans ouvrir VS Code)",
    ide_cmd_preview_label: "Commande CLI équivalente :",
    ide_workspace_title: "Dossier local synchronisé (Hôte)  ⇄  VM (/workspace)",
    ide_open_workspace_btn: "📂 Ouvrir dossier",
    ide_change_workspace_btn: "📁 Changer",
    ide_copy_path_btn: "📋 Copier chemin",
    vm_resources_toggle: "⚙ Ressources (CPU / RAM)",
    vm_cpus_label: "vCPUs :",
    vm_ram_label: "RAM :",
    vm_save_resources_btn: "💾 Enregistrer",
    vm_apply_restart_btn: "🔄 Appliquer & redémarrer",
    vm_reset_autotune_btn: "↩ Auto-tune",
    vm_autotune_why_body: "50 % des cœurs physiques (hors SMT) et ~33 % de la RAM de l'hôte pour garder la machine fluide pendant les compilations.",
    vm_resources_over_warn: "⚠ Dépasse la recommandation auto-tune : peut ralentir l'hôte.",
    vm_resources_running_hint: "ℹ VM en cours : enregistrez pour le prochain démarrage ou cliquez sur « Appliquer & redémarrer ».",
    ide_quick_help: "Démarrage rapide : 1) Choisissez la machine et le profil  2) Cliquez sur « VS Code Remote »  3) Codez dans /workspace.",
    ide_detailed_guide_toggle: "Guide détaillé (prérequis, profils et connexion manuelle)",
    ide_detailed_guide_body: "• Prérequis : Visual Studio Code installé avec l'extension « Remote - SSH » (ms-vscode-remote.remote-ssh).\n• Actions automatiques :\n  1. Démarre la VM sélectionnée (vagrant up) si elle est arrêtée.\n  2. Extrait la clé SSH et met à jour ~/.ssh/config de façon idempotente (dev-forge-linux / dev-forge-windows).\n  3. Génère .vscode/extensions.json et .vscode/settings.json selon le profil choisi.\n  4. Lance « code --folder-uri vscode-remote://ssh-remote+dev-forge-.../workspace ».\n• Profils disponibles : full, rust, python, cpp, web.\n• Mode --no-launch : idéal pour se connecter manuellement (F1 -> Remote-SSH: Connect to Host...) ou utiliser un autre éditeur SSH.",

    boxes_heading: "Boxes pré-compilées et stockage",
    boxes_desc: "Empaquetez ou réutilisez des images .box sur disques locaux ou externes sans relancer Ansible.",
    box_dir_label: "Dossier des fichiers .box :",
    box_package_btn: "Empaqueter box",
    box_package_tip: "Exporter la VM actuelle en archive .box réutilisable",
    box_install_btn: "Installer .box",
    box_install_tip: "Enregistrer l'archive .box sélectionnée dans Vagrant",
    box_rebuild_btn: "Reconstruire box",
    box_rebuild_tip: "Provisionner la VM depuis zéro et créer un nouveau .box",
    box_publish_btn: "Publier sur GitHub",
    box_publish_tip: "Découper si > 2 Go et publier sur GitHub Releases",
    box_missing_title: "Box non installée dans Vagrant",
    box_missing_desc: "La box précompilée n'est pas encore installée. Choisissez de la télécharger depuis GitHub Releases (rapide) ou de la créer et provisionner localement (plus lent).",
    box_source_github_btn: "Télécharger depuis GitHub (Recommandé)",
    box_source_build_btn: "Créer / provisionner localement",
    vm_destroy_btn: "Supprimer VM",
    vm_halt_all_btn: "Tout arrêter",
    delete_btn: "Supprimer",
    confirm_delete_title: "Confirmer la suppression",
    confirm_delete_btn: "Oui, supprimer",
    boxes_installed_card: "Boxes enregistrées dans Vagrant",
    boxes_none: "Aucune box Vagrant enregistrée détectée.",
    box_archives_card: "Fichiers .box trouvés dans le dossier",
    box_archives_empty: "Aucun fichier .box trouvé dans le dossier sélectionné.",
    box_detected_dirs: "Emplacements détectés :",
    storage_card: "Espace disponible sur les disques montés",
    free_of: "libres sur",
    disk_used: "utilisé",

    settings_heading: "Paramètres par défaut et diagnostic",
    defaults_card: "Préférences par défaut (~/.dev-forge/config.toml)",
    lang_label: "Langue de l'interface :",
    lang_auto: "Automatique (selon le système d'exploitation)",
    staging_dir_label: "Dossier temporaire de staging (compactage) :",
    save_defaults_btn: "Enregistrer par défaut",
    reset_defaults_btn: "Réinitialiser",
    tune_host_btn: "Dimensionner l'hôte",
    diag_card: "Diagnostic et débogage",
    diag_desc: "Outils de vérification préalable de l'hyperviseur, des ports réseau, de KVM et du cache.",
    run_doctor_btn: "Lancer le diagnostic",
    clean_compiler_cache_btn: "Vider le cache de compilation",

    status_ready: "Prêt",
    status_running: "Tâche en cours d'exécution…",
    status_ok: "Opération terminée avec succès",
    status_failed: "L'opération s'est terminée avec des erreurs",
    toggle_logs_btn: "Console",
    copy_logs_btn: "Copier",
    clear_logs_btn: "Effacer",
    open_log_btn: "Ouvrir log",
    maximize_logs_btn: "Agrandir",
    restore_logs_btn: "Restaurer",
    build_now_btn: "▶ Compiler maintenant",
    cancel_btn: "✖ Annuler",

    picker_title: "Sélectionner un dossier",
    picker_current: "Dossier actuel :",
    picker_up: "⬆ Dossier parent",
    picker_select: "Choisir ce dossier",
    picker_close: "Annuler",

    help_modal_title: "Aide contextuelle de dev-forge",
    help_shortcuts_title: "Raccourcis clavier",
    help_shortcuts_body: "• F5 : Lancer immédiatement la compilation.\n• Ctrl+L : Effacer la console de logs.\n• F1 : Ouvrir l'aide contextuelle de la vue active.\n• Esc : Fermer les fenêtres modales.",
    help_build_title: "Vue : Compiler le projet",
    help_build_body: "1. Sélectionnez un projet récent ou cliquez sur « Parcourir… ».\n2. Réglez la cible, le composant (CLI / GUI) et le format dans la barre contextuelle.\n3. Cliquez sur « Compiler maintenant » (F5). Les binaires générés apparaissent dans dist/.",
    help_vms_title: "Vue : Machines virtuelles (VMs)",
    help_vms_body: "• forge-linux : Nœud Debian 12 headless pour Linux.\n• forge-windows : Nœud Windows Server Core pour MSVC, WiX et Tauri.\n• forge-runner : Nœud isolé CI/CD.\nUtilisez « Compacter VDI » pour libérer de l'espace disque.",
    help_boxes_title: "Vue : Boxes et stockage",
    help_boxes_body: "Enregistrez ou installez des archives .box pré-compilées sur un disque externe afin de déployer vos VMs en quelques secondes sans réexécuter Ansible.",
    help_settings_title: "Vue : Paramètres et diagnostic",
    help_settings_body: "Enregistrez vos préférences dans ~/.dev-forge/config.toml et exécutez dev-forge doctor depuis la carte « Diagnostic et débogage ».",
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_locale_parsing() {
        assert_eq!(Language::from_code("es_ES.UTF-8"), Some(Language::Es));
        assert_eq!(Language::from_code("en_US.UTF-8"), Some(Language::En));
        assert_eq!(Language::from_code("zh_CN.UTF-8"), Some(Language::Zh));
        assert_eq!(Language::from_code("de-DE"), Some(Language::De));
        assert_eq!(Language::from_code("fr_FR@euro"), Some(Language::Fr));
        assert_eq!(Language::from_code("C.UTF-8"), None);
    }

    #[test]
    fn test_utf8_mojibake_hygiene() {
        for lang in Language::ALL {
            let t = lang.tr();
            for sample in [
                t.app_subtitle,
                t.nav_build,
                t.nav_vms,
                t.nav_boxes,
                t.nav_settings,
                t.help_build_body,
                t.help_vms_body,
                t.help_boxes_body,
                t.help_settings_body,
            ] {
                assert!(
                    !sample.contains("Ã") && !sample.contains("Â") && !sample.contains('\u{FFFD}'),
                    "Mojibake detected in {:?}: {}",
                    lang,
                    sample
                );
            }
        }
    }
}
