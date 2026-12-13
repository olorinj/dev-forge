//! Internationalization (i18n) for `dev-forge-cli`.
//!
//! Resolves language in priority order: `DEV_FORGE_LANG` -> `LC_ALL` -> `LANG` -> `en`.
//! Supports the same 5 languages as `dev-forge-gui`: `es`, `en`, `zh`, `de`, `fr`.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CliLang {
    Es,
    En,
    Zh,
    De,
    Fr,
}

impl CliLang {
    /// Parse a locale or ISO-639-1 string (e.g. `"es_ES.UTF-8"`, `"zh"`, `"fr_FR"`).
    pub fn from_locale_str(raw: &str) -> Self {
        let lower = raw.trim().to_ascii_lowercase();
        let code = lower.split(['_', '-', '.']).next().unwrap_or_default();
        match code {
            "es" => Self::Es,
            "zh" => Self::Zh,
            "de" => Self::De,
            "fr" => Self::Fr,
            _ => Self::En,
        }
    }

    /// Detect the active CLI language from environment variables.
    pub fn detect() -> Self {
        for var in ["DEV_FORGE_LANG", "LC_ALL", "LANG"] {
            if let Ok(val) = std::env::var(var) {
                let trimmed = val.trim();
                if !trimmed.is_empty()
                    && !trimmed.eq_ignore_ascii_case("c")
                    && !trimmed.eq_ignore_ascii_case("posix")
                {
                    return Self::from_locale_str(trimmed);
                }
            }
        }
        Self::En
    }
}

pub struct CliStrings {
    pub banner_subtitle: &'static str,
    pub tag_ok: &'static str,
    pub tag_warn: &'static str,
    pub tag_err: &'static str,

    // ide.rs
    pub ide_starting: &'static str,
    pub ide_with_profile: &'static str,
    pub ide_checking_vm: &'static str,
    pub ide_vm_start_failed: &'static str,
    pub ide_extracting_ssh: &'static str,
    pub ide_ssh_exec_failed: &'static str,
    pub ide_ssh_failed: &'static str,
    pub ide_no_identity_file: &'static str,
    pub ide_ssh_registered: &'static str,
    pub ide_ssh_registered_in: &'static str,
    pub ide_ready_to_connect: &'static str,
    pub ide_remote_uri: &'static str,
    pub ide_launching_vscode: &'static str,
    pub ide_vscode_launched: &'static str,
    pub ide_code_not_found: &'static str,
    pub ide_manual_header: &'static str,
    pub ide_manual_step1: &'static str,
    pub ide_manual_step2: &'static str,
    pub ide_manual_step3: &'static str,
}

pub fn tr() -> &'static CliStrings {
    match CliLang::detect() {
        CliLang::Es => &ES,
        CliLang::En => &EN,
        CliLang::Zh => &ZH,
        CliLang::De => &DE,
        CliLang::Fr => &FR,
    }
}

const ES: CliStrings = CliStrings {
    banner_subtitle: "Forja de compilación offline multilenguaje",
    tag_ok: "[dev-forge : OK]",
    tag_warn: "[dev-forge : AVISO]",
    tag_err: "[dev-forge : ERROR]",

    ide_starting: "Iniciando sesión de desarrollo remoto en",
    ide_with_profile: "con perfil",
    ide_checking_vm: "Verificando estado de",
    ide_vm_start_failed: "No se pudo iniciar la VM",
    ide_extracting_ssh: "Extrayendo configuración SSH de la máquina virtual...",
    ide_ssh_exec_failed: "Fallo al ejecutar 'vagrant ssh-config'",
    ide_ssh_failed: "Fallo al obtener ssh-config",
    ide_no_identity_file: "No se pudo localizar IdentityFile en la salida de 'vagrant ssh-config'",
    ide_ssh_registered: "Host SSH",
    ide_ssh_registered_in: "registrado en",
    ide_ready_to_connect: "Configuración SSH registrada. Listo para conectar.",
    ide_remote_uri: "URI remota",
    ide_launching_vscode: "Lanzando VS Code conectando a",
    ide_vscode_launched: "Sesión de VS Code Remote lanzada correctamente.",
    ide_code_not_found: "El comando 'code' no se encuentra en el PATH del sistema host.",
    ide_manual_header: "Para conectar interactivamente desde VS Code:",
    ide_manual_step1: "  1. Pulsa F1 o Ctrl+Shift+P y escribe 'Remote-SSH: Connect to Host...'",
    ide_manual_step2: "  2. Selecciona",
    ide_manual_step3: "  3. Abre la carpeta '/workspace'",
};

const EN: CliStrings = CliStrings {
    banner_subtitle: "Multi-language offline build forge",
    tag_ok: "[dev-forge : OK]",
    tag_warn: "[dev-forge : WARN]",
    tag_err: "[dev-forge : ERROR]",

    ide_starting: "Starting remote development session on",
    ide_with_profile: "with profile",
    ide_checking_vm: "Checking status of",
    ide_vm_start_failed: "Failed to start VM",
    ide_extracting_ssh: "Extracting SSH configuration from virtual machine...",
    ide_ssh_exec_failed: "Failed to execute 'vagrant ssh-config'",
    ide_ssh_failed: "Failed to obtain ssh-config",
    ide_no_identity_file: "Could not locate IdentityFile in 'vagrant ssh-config' output",
    ide_ssh_registered: "SSH host",
    ide_ssh_registered_in: "registered in",
    ide_ready_to_connect: "SSH configuration registered. Ready to connect.",
    ide_remote_uri: "Remote URI",
    ide_launching_vscode: "Launching VS Code connected to",
    ide_vscode_launched: "VS Code Remote session launched successfully.",
    ide_code_not_found: "The 'code' command was not found in the host PATH.",
    ide_manual_header: "To connect interactively from VS Code:",
    ide_manual_step1: "  1. Press F1 or Ctrl+Shift+P and type 'Remote-SSH: Connect to Host...'",
    ide_manual_step2: "  2. Select",
    ide_manual_step3: "  3. Open the '/workspace' folder",
};

const ZH: CliStrings = CliStrings {
    banner_subtitle: "多语言离线构建工坊",
    tag_ok: "[dev-forge : OK]",
    tag_warn: "[dev-forge : 警告]",
    tag_err: "[dev-forge : 错误]",

    ide_starting: "正在启动远程开发会话：",
    ide_with_profile: "配置文件",
    ide_checking_vm: "正在检查虚拟机状态：",
    ide_vm_start_failed: "无法启动虚拟机",
    ide_extracting_ssh: "正在提取虚拟机 SSH 配置...",
    ide_ssh_exec_failed: "执行 'vagrant ssh-config' 失败",
    ide_ssh_failed: "获取 ssh-config 失败",
    ide_no_identity_file: "在 'vagrant ssh-config' 输出中未找到 IdentityFile",
    ide_ssh_registered: "SSH 主机",
    ide_ssh_registered_in: "已注册到",
    ide_ready_to_connect: "SSH 配置已注册，准备连接。",
    ide_remote_uri: "远程 URI",
    ide_launching_vscode: "正在启动 VS Code 连接到",
    ide_vscode_launched: "VS Code Remote 会话已成功启动。",
    ide_code_not_found: "主机 PATH 中未找到 'code' 命令。",
    ide_manual_header: "从 VS Code 交互式连接：",
    ide_manual_step1: "  1. 按 F1 或 Ctrl+Shift+P 并输入 'Remote-SSH: Connect to Host...'",
    ide_manual_step2: "  2. 选择",
    ide_manual_step3: "  3. 打开 '/workspace' 文件夹",
};

const DE: CliStrings = CliStrings {
    banner_subtitle: "Mehrsprachige Offline-Build-Schmiede",
    tag_ok: "[dev-forge : OK]",
    tag_warn: "[dev-forge : WARNUNG]",
    tag_err: "[dev-forge : FEHLER]",

    ide_starting: "Starte Remote-Entwicklungssitzung auf",
    ide_with_profile: "mit Profil",
    ide_checking_vm: "Prüfe Status von",
    ide_vm_start_failed: "VM konnte nicht gestartet werden",
    ide_extracting_ssh: "Extrahiere SSH-Konfiguration der virtuellen Maschine...",
    ide_ssh_exec_failed: "Ausführen von 'vagrant ssh-config' fehlgeschlagen",
    ide_ssh_failed: "Abrufen von ssh-config fehlgeschlagen",
    ide_no_identity_file: "IdentityFile konnte in 'vagrant ssh-config' nicht gefunden werden",
    ide_ssh_registered: "SSH-Host",
    ide_ssh_registered_in: "registriert in",
    ide_ready_to_connect: "SSH-Konfiguration registriert. Bereit zur Verbindung.",
    ide_remote_uri: "Remote-URI",
    ide_launching_vscode: "Starte VS Code mit Verbindung zu",
    ide_vscode_launched: "VS Code Remote-Sitzung erfolgreich gestartet.",
    ide_code_not_found: "Der Befehl 'code' wurde im Host-PATH nicht gefunden.",
    ide_manual_header: "Für eine interaktive Verbindung aus VS Code:",
    ide_manual_step1:
        "  1. Drücke F1 oder Ctrl+Shift+P und gib 'Remote-SSH: Connect to Host...' ein",
    ide_manual_step2: "  2. Wähle",
    ide_manual_step3: "  3. Öffne den Ordner '/workspace'",
};

const FR: CliStrings = CliStrings {
    banner_subtitle: "Forge de compilation hors ligne multilingue",
    tag_ok: "[dev-forge : OK]",
    tag_warn: "[dev-forge : AVERTISSEMENT]",
    tag_err: "[dev-forge : ERREUR]",

    ide_starting: "Démarrage de la session de développement distant sur",
    ide_with_profile: "avec le profil",
    ide_checking_vm: "Vérification de l'état de",
    ide_vm_start_failed: "Impossible de démarrer la VM",
    ide_extracting_ssh: "Extraction de la configuration SSH de la machine virtuelle...",
    ide_ssh_exec_failed: "Échec de l'exécution de 'vagrant ssh-config'",
    ide_ssh_failed: "Échec de l'obtention de ssh-config",
    ide_no_identity_file:
        "Impossible de trouver IdentityFile dans la sortie de 'vagrant ssh-config'",
    ide_ssh_registered: "Hôte SSH",
    ide_ssh_registered_in: "enregistré dans",
    ide_ready_to_connect: "Configuration SSH enregistrée. Prêt à se connecter.",
    ide_remote_uri: "URI distante",
    ide_launching_vscode: "Lancement de VS Code connecté à",
    ide_vscode_launched: "Session VS Code Remote lancée avec succès.",
    ide_code_not_found: "La commande 'code' est introuvable dans le PATH de l'hôte.",
    ide_manual_header: "Pour vous connecter interactivement depuis VS Code :",
    ide_manual_step1:
        "  1. Appuyez sur F1 ou Ctrl+Shift+P et saisissez 'Remote-SSH: Connect to Host...'",
    ide_manual_step2: "  2. Sélectionnez",
    ide_manual_step3: "  3. Ouvrez le dossier '/workspace'",
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_all_supported_locales() {
        assert_eq!(CliLang::from_locale_str("es_ES.UTF-8"), CliLang::Es);
        assert_eq!(CliLang::from_locale_str("ES"), CliLang::Es);
        assert_eq!(CliLang::from_locale_str("en_US.UTF-8"), CliLang::En);
        assert_eq!(CliLang::from_locale_str("zh_CN.UTF-8"), CliLang::Zh);
        assert_eq!(CliLang::from_locale_str("de-DE"), CliLang::De);
        assert_eq!(CliLang::from_locale_str("fr_FR.UTF-8"), CliLang::Fr);
        assert_eq!(CliLang::from_locale_str("ja_JP.UTF-8"), CliLang::En);
        assert_eq!(CliLang::from_locale_str(""), CliLang::En);
    }
}
