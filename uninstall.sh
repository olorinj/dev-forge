#!/usr/bin/env bash
# ==============================================================================
# dev-forge — Desinstalador para Linux y macOS (local o vía curl | bash)
# ==============================================================================
set -euo pipefail

COLOR_RED='\033[0;31m'
COLOR_GREEN='\033[0;32m'
COLOR_YELLOW='\033[1;33m'
COLOR_CYAN='\033[0;36m'
COLOR_RESET='\033[0m'

log_info() { echo -e "${COLOR_CYAN}[dev-forge]${COLOR_RESET} $*"; }
log_ok()   { echo -e "${COLOR_GREEN}[OK]${COLOR_RESET} $*"; }
log_warn() { echo -e "${COLOR_YELLOW}[WARN]${COLOR_RESET} $*"; }

PURGE_CONFIG=0
AUTO_YES=0
for arg in "$@"; do
    case "$arg" in
        --purge) PURGE_CONFIG=1 ;;
        -y|--yes) AUTO_YES=1 ;;
    esac
done

echo ""
log_info "Desinstalando dev-forge de Linux/macOS..."

# 1. Binarios locales (~/.local/bin) y symlinks globales (/usr/local/bin)
for bin in dev-forge dev-forge-cli dev-forge-gui; do
    if [ -e "${HOME}/.local/bin/${bin}" ] || [ -L "${HOME}/.local/bin/${bin}" ]; then
        rm -f "${HOME}/.local/bin/${bin}"
        log_ok "Eliminado: ${HOME}/.local/bin/${bin}"
    fi
    if [ -w "/usr/local/bin" ] && { [ -e "/usr/local/bin/${bin}" ] || [ -L "/usr/local/bin/${bin}" ]; }; then
        rm -f "/usr/local/bin/${bin}"
        log_ok "Eliminado symlink global: /usr/local/bin/${bin}"
    fi
done

# 2. Entrada de menú, icono y acceso directo en escritorio (Linux)
APPS_DESKTOP="${HOME}/.local/share/applications/dev-forge.desktop"
if [ -f "$APPS_DESKTOP" ]; then
    rm -f "$APPS_DESKTOP"
    command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "${HOME}/.local/share/applications" 2>/dev/null || true
    log_ok "Eliminada entrada de menú: ${APPS_DESKTOP}"
fi

ICON_FILE="${HOME}/.local/share/icons/hicolor/256x256/apps/dev-forge.png"
if [ -f "$ICON_FILE" ]; then
    rm -f "$ICON_FILE"
    command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -f -t "${HOME}/.local/share/icons/hicolor" 2>/dev/null || true
    log_ok "Eliminado icono: ${ICON_FILE}"
fi

DESKTOP_DIR=""
if command -v xdg-user-dir >/dev/null 2>&1; then
    DESKTOP_DIR="$(xdg-user-dir DESKTOP 2>/dev/null || true)"
fi
for candidate in "$DESKTOP_DIR" "${HOME}/Escritorio" "${HOME}/Desktop"; do
    if [ -n "$candidate" ] && [ -f "${candidate}/dev-forge.desktop" ]; then
        rm -f "${candidate}/dev-forge.desktop"
        log_ok "Eliminado acceso directo: ${candidate}/dev-forge.desktop"
    fi
done

# 3. Configuración y logs (~/.dev-forge)
CONFIG_DIR="${HOME}/.dev-forge"
if [ -d "$CONFIG_DIR" ]; then
    if [ "$PURGE_CONFIG" -eq 1 ]; then
        rm -rf "$CONFIG_DIR"
        log_ok "Eliminado directorio de configuración y logs: ${CONFIG_DIR}"
    elif [ "$AUTO_YES" -eq 0 ] && [ -r /dev/tty ]; then
        printf "¿Eliminar también configuración y logs en %s? [s/N]: " "$CONFIG_DIR" > /dev/tty
        read -r REPLY < /dev/tty || REPLY="n"
        case "$REPLY" in
            [sSyY]*)
                rm -rf "$CONFIG_DIR"
                log_ok "Eliminado: ${CONFIG_DIR}"
                ;;
            *)
                log_info "Conservado: ${CONFIG_DIR}"
                ;;
        esac
    else
        log_info "Conservado ${CONFIG_DIR} (usa --purge para eliminarlo)."
    fi
fi

echo ""
log_ok "Desinstalación de dev-forge completada."

