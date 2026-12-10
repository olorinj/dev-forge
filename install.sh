#!/usr/bin/env bash
# =============================================================================
# dev-forge : Universal One-Line Installer for Linux & macOS
# =============================================================================
set -e

COLOR_CYAN="\033[1;36m"
COLOR_GREEN="\033[1;32m"
COLOR_YELLOW="\033[1;33m"
COLOR_RED="\033[1;31m"
COLOR_RESET="\033[0m"

log_info() { echo -e "${COLOR_CYAN}[dev-forge]${COLOR_RESET} $1"; }
log_ok()   { echo -e "${COLOR_GREEN}[dev-forge : OK]${COLOR_RESET} $1"; }
log_warn() { echo -e "${COLOR_YELLOW}[dev-forge : AVISO]${COLOR_RESET} $1"; }
log_err()  { echo -e "${COLOR_RED}[dev-forge : ERROR]${COLOR_RESET} $1" >&2; }

echo -e "${COLOR_CYAN}"
cat << 'EOF'
     _                  __                     
  __| | _____   __     / _| ___  _ __ __ _  ___ 
 / _` |/ _ \ \ / /____| |_ / _ \| '__/ _` |/ _ \
| (_| |  __/\ V /_____|  _| (_) | | | (_| |  __/
 \__,_|\___| \_/      |_|  \___/|_|  \__, |\___|
                                     |___/      
EOF
echo -e "${COLOR_RESET}"
echo -e "Forja universal de compilación multiplataforma (Linux / macOS / Windows)"
echo -e "=========================================================================\n"

# 1. Detección de Sistema Operativo y Arquitectura
OS="$(uname -s | tr '[:upper:]' '[:lower:]')"
ARCH="$(uname -m)"

case "$ARCH" in
    x86_64|amd64) TARGET_ARCH="x86_64" ;;
    aarch64|arm64) TARGET_ARCH="aarch64" ;;
    *)
        log_err "Arquitectura '$ARCH' no soportada directamente."
        exit 1
        ;;
esac

case "$OS" in
    linux)
        TARGET_OS="unknown-linux-gnu"
        ;;
    darwin)
        TARGET_OS="apple-darwin"
        ;;
    *)
        log_err "Sistema operativo '$OS' no soportado por install.sh (usa install.ps1 en Windows)."
        exit 1
        ;;
esac

TARGET_TRIPLE="${TARGET_ARCH}-${TARGET_OS}"
log_info "Plataforma detectada: ${TARGET_TRIPLE}"

# 2. Directorio de instalación local de usuario (sin requerir sudo)
INSTALL_DIR="${DEV_FORGE_INSTALL_DIR:-${HOME}/.local/bin}"
mkdir -p "$INSTALL_DIR"
TARGET_SHIM="${INSTALL_DIR}/dev-forge"
TARGET_CLI="${INSTALL_DIR}/dev-forge-cli"
TARGET_GUI="${INSTALL_DIR}/dev-forge-gui"
TARGET_BIN="$TARGET_SHIM"

# 3. Determinar método de instalación (local o descarga remota)
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" 2>/dev/null && pwd || true)"

if [ -n "$SCRIPT_DIR" ] && [ -f "${SCRIPT_DIR}/Cargo.toml" ] && [ -d "${SCRIPT_DIR}/crates/forge-cli" ]; then
    log_info "Detectado repositorio local en '${SCRIPT_DIR}'. Instalando arquitectura multibinario desde fuentes..."
    if command -v cargo >/dev/null 2>&1; then
        (cd "$SCRIPT_DIR" && cargo build --release --workspace)
        # Eliminar enlaces simbólicos previos antes de copiar para no sobrescribir target/release/
        rm -f "$TARGET_SHIM" "$TARGET_CLI" "$TARGET_GUI"
        cp -f "${SCRIPT_DIR}/target/release/dev-forge" "$TARGET_SHIM"
        cp -f "${SCRIPT_DIR}/target/release/dev-forge-cli" "$TARGET_CLI"
        if [ -f "${SCRIPT_DIR}/target/release/dev-forge-gui" ]; then
            cp -f "${SCRIPT_DIR}/target/release/dev-forge-gui" "$TARGET_GUI"
        fi
    else
        log_warn "Cargo no encontrado en el host. Enlazando lanzador de arranque inteligente..."
        ln -sf "${SCRIPT_DIR}/bin/dev-forge" "$TARGET_SHIM"
        ln -sf "${SCRIPT_DIR}/bin/dev-forge" "$TARGET_CLI"
    fi
else
    # Descarga de Release precompilado desde GitHub
    REPO="${FORGE_REPO:-olorinj/dev-forge}"
    log_info "Descargando binarios nativos precompilados desde ${REPO}..."
    TMP_DIR="$(mktemp -d)"
    trap 'rm -rf "$TMP_DIR"' EXIT

    case "$TARGET_TRIPLE" in
        x86_64-unknown-linux-gnu) ASSET_PLATFORM="linux-x86_64" ;;
        x86_64-apple-darwin)      ASSET_PLATFORM="macos-x86_64" ;;
        aarch64-apple-darwin)     ASSET_PLATFORM="macos-arm64" ;;
        *)                        ASSET_PLATFORM="$TARGET_TRIPLE" ;;
    esac

    LATEST_RELEASE_URL="https://github.com/${REPO}/releases/latest/download/dev-forge-${ASSET_PLATFORM}.tar.gz"
    LATEST_GUI_URL="https://github.com/${REPO}/releases/latest/download/dev-forge-gui-${ASSET_PLATFORM}.tar.gz"
    if curl -sSfL "$LATEST_RELEASE_URL" -o "${TMP_DIR}/dev-forge.tar.gz" 2>/dev/null; then
        tar -xzf "${TMP_DIR}/dev-forge.tar.gz" -C "$TMP_DIR"
        [ -f "${TMP_DIR}/dev-forge" ] && mv -f "${TMP_DIR}/dev-forge" "$TARGET_SHIM"
        [ -f "${TMP_DIR}/dev-forge-cli" ] && mv -f "${TMP_DIR}/dev-forge-cli" "$TARGET_CLI"
        if curl -sSfL "$LATEST_GUI_URL" -o "${TMP_DIR}/dev-forge-gui.tar.gz" 2>/dev/null; then
            tar -xzf "${TMP_DIR}/dev-forge-gui.tar.gz" -C "$TMP_DIR"
            [ -f "${TMP_DIR}/dev-forge-gui" ] && mv -f "${TMP_DIR}/dev-forge-gui" "$TARGET_GUI"
        fi
        ICON_URL="https://raw.githubusercontent.com/${REPO}/main/crates/forge-gui/assets/icon.png"
        mkdir -p "${HOME}/.local/share/icons/hicolor/256x256/apps"
        curl -sSfL "$ICON_URL" -o "${HOME}/.local/share/icons/hicolor/256x256/apps/dev-forge.png" 2>/dev/null || true
    else
        log_warn "No se pudo descargar release precompilado directo (¿aún no publicado?)."
        if command -v cargo >/dev/null 2>&1; then
            log_info "Compilando con cargo desde repositorio Git..."
            cargo install --git "https://github.com/${REPO}.git" --bin dev-forge --bin dev-forge-cli --root "${HOME}/.local"
        else
            log_err "No hay binarios precompilados disponibles ni 'cargo' instalado."
            log_info "Instala Rust con: curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh"
            exit 1
        fi
    fi
fi

chmod +x "$TARGET_SHIM" "$TARGET_CLI" 2>/dev/null || true
[ -f "$TARGET_GUI" ] && chmod +x "$TARGET_GUI" 2>/dev/null || true

# Configuración de symlinks en /usr/local/bin si es accesible
if [ -w "/usr/local/bin" ]; then
    ln -sf "$TARGET_SHIM" /usr/local/bin/dev-forge 2>/dev/null || true
    ln -sf "$TARGET_CLI" /usr/local/bin/dev-forge-cli 2>/dev/null || true
    [ -f "$TARGET_GUI" ] && ln -sf "$TARGET_GUI" /usr/local/bin/dev-forge-gui 2>/dev/null || true
    log_ok "Symlinks globales creados en /usr/local/bin/ (dev-forge, dev-forge-cli, dev-forge-gui)"
fi

log_ok "Binario shim 'dev-forge' instalado en: ${TARGET_SHIM}"
log_ok "Binario CLI 'dev-forge-cli' instalado en: ${TARGET_CLI}"
[ -f "$TARGET_GUI" ] && log_ok "Binario GUI 'dev-forge-gui' instalado en: ${TARGET_GUI}"

# 3b. Entrada en el menú de aplicaciones y acceso directo en el escritorio (si hay entorno gráfico)
if [ -f "$TARGET_GUI" ] && { [ -n "${DISPLAY:-}${WAYLAND_DISPLAY:-}" ] || [ -d "${HOME}/.local/share/applications" ]; }; then
    ICON_SRC="${SCRIPT_DIR}/crates/forge-gui/assets/icon.png"
    ICON_DIR="${HOME}/.local/share/icons/hicolor/256x256/apps"
    ICON_NAME="dev-forge"
    if [ -f "$ICON_SRC" ]; then
        mkdir -p "$ICON_DIR"
        cp -f "$ICON_SRC" "${ICON_DIR}/dev-forge.png"
        ICON_NAME="${ICON_DIR}/dev-forge.png"
        command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -f -t "${HOME}/.local/share/icons/hicolor" 2>/dev/null || true
    fi

    APPS_DIR="${HOME}/.local/share/applications"
    mkdir -p "$APPS_DIR"
    DESKTOP_FILE="${APPS_DIR}/dev-forge.desktop"
    cat > "$DESKTOP_FILE" <<EOF
[Desktop Entry]
Version=1.0
Type=Application
Name=DevForge
Comment=Orquestador de compilación multiplataforma
Exec=${TARGET_GUI}
Icon=${ICON_NAME}
Terminal=false
Categories=Development;Building;
StartupWMClass=dev-forge-gui
EOF
    chmod +x "$DESKTOP_FILE"
    command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$APPS_DIR" 2>/dev/null || true
    log_ok "Entrada de menú creada en: ${DESKTOP_FILE}"

    DESKTOP_DIR=""
    if command -v xdg-user-dir >/dev/null 2>&1; then
        DESKTOP_DIR="$(xdg-user-dir DESKTOP 2>/dev/null || true)"
    fi
    if [ -z "$DESKTOP_DIR" ] || [ ! -d "$DESKTOP_DIR" ]; then
        if [ -d "${HOME}/Escritorio" ]; then
            DESKTOP_DIR="${HOME}/Escritorio"
        elif [ -d "${HOME}/Desktop" ]; then
            DESKTOP_DIR="${HOME}/Desktop"
        fi
    fi
    if [ -n "$DESKTOP_DIR" ] && [ -d "$DESKTOP_DIR" ]; then
        cp -f "$DESKTOP_FILE" "${DESKTOP_DIR}/dev-forge.desktop"
        chmod +x "${DESKTOP_DIR}/dev-forge.desktop"
        log_ok "Acceso directo creado en el escritorio: ${DESKTOP_DIR}/dev-forge.desktop"
    fi
fi

# 4. Configuración automática de PATH en el perfil del usuario
PATH_UPDATED=0
case ":$PATH:" in
    *":${INSTALL_DIR}:"*) ;;
    *)
        log_info "Añadiendo ${INSTALL_DIR} a tu PATH..."
        SHELL_RC=""
        if [ -n "$ZSH_VERSION" ] || [ -f "${HOME}/.zshrc" ]; then
            SHELL_RC="${HOME}/.zshrc"
        elif [ -n "$BASH_VERSION" ] || [ -f "${HOME}/.bashrc" ]; then
            SHELL_RC="${HOME}/.bashrc"
        elif [ -f "${HOME}/.profile" ]; then
            SHELL_RC="${HOME}/.profile"
        fi

        if [ -n "$SHELL_RC" ]; then
            if ! grep -q 'export PATH="\$HOME/\.local/bin:\$PATH"' "$SHELL_RC" 2>/dev/null; then
                if [ -w "$SHELL_RC" ] && echo -e '\n# dev-forge global binary access\nexport PATH="$HOME/.local/bin:$PATH"' >> "$SHELL_RC" 2>/dev/null; then
                    PATH_UPDATED=1
                    log_ok "Configuración persistente añadida a ${SHELL_RC}"
                else
                    log_warn "No se pudo modificar ${SHELL_RC} automáticamente. Añade manualmente: export PATH=\"\$HOME/.local/bin:\$PATH\""
                fi
            fi
        fi
        export PATH="${INSTALL_DIR}:${PATH}"
        ;;
esac

# 5. Ejecutar auto-tuning del host y diagnóstico
echo ""
log_info "Ejecutando dimensionamiento de hardware y configuración del host..."
"$TARGET_BIN" tune

echo ""
log_info "Ejecutando diagnóstico pre-vuelo (dev-forge doctor)..."
"$TARGET_BIN" doctor || true

echo ""
echo -e "${COLOR_GREEN}=========================================================================${COLOR_RESET}"
echo -e "${COLOR_GREEN}✔ ¡Instalación de dev-forge completada con éxito!${COLOR_RESET}"
if [ $PATH_UPDATED -eq 1 ]; then
    echo -e "${COLOR_YELLOW}Nota: Ejecuta 'source ${SHELL_RC}' o abre una nueva terminal para recargar el PATH.${COLOR_RESET}"
fi
echo -e "Puedes invocar la forja desde cualquier directorio con: ${COLOR_CYAN}dev-forge build${COLOR_RESET}"
echo -e "${COLOR_GREEN}=========================================================================${COLOR_RESET}\n"
