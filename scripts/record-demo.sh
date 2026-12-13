#!/usr/bin/env bash
# Record a privacy-safe demo of dev-forge (GUI or CLI) and export an optimized GIF.
# Usage:
#   ./scripts/record-demo.sh gui [duration_sec]
#   ./scripts/record-demo.sh cli [duration_sec]
#   ./scripts/record-demo.sh clean-shell   # Opens an anonymous shell (PS1='forge$ ') for manual CLI recording

set -euo pipefail

MODE="${1:-}"
DURATION="${2:-22}"
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT_DIR="${REPO_ROOT}/docs/assets"
FPS=10
WIDTH=960
MAX_COLORS=128

usage() {
    cat <<'EOF'
Uso:
  ./scripts/record-demo.sh gui [segundos]        Graba la ventana de dev-forge-gui -> docs/assets/dev-forge-gui.gif
  ./scripts/record-demo.sh cli [segundos]        Graba una ventana de terminal      -> docs/assets/dev-forge-cli.gif
  ./scripts/record-demo.sh clean-shell           Abre una shell limpia con prompt anónimo (forge$ ) sin usuario ni rutas
EOF
}

if [[ -z "$MODE" || "$MODE" == "-h" || "$MODE" == "--help" ]]; then
    usage
    exit 0
fi

if [[ "$MODE" == "clean-shell" ]]; then
    exec env -i \
        PATH="$PATH" \
        HOME="$HOME" \
        TERM="${TERM:-xterm-256color}" \
        LANG="${LANG:-es_ES.UTF-8}" \
        DEV_FORGE_LANG="${DEV_FORGE_LANG:-es}" \
        HISTFILE=/dev/null \
        bash --noprofile --norc -c 'export PS1="forge$ "; clear; exec bash --noprofile --norc'
fi

if [[ "$MODE" != "gui" && "$MODE" != "cli" ]]; then
    echo "Error: modo desconocido '$MODE'. Usa 'gui', 'cli' o 'clean-shell'." >&2
    usage
    exit 1
fi

for bin in ffmpeg xwininfo; do
    if ! command -v "$bin" >/dev/null 2>&1; then
        echo "Error: falta la dependencia '$bin'. Instálala (ej. sudo apt install ffmpeg x11-utils)." >&2
        exit 1
    fi
done

mkdir -p "$OUT_DIR"
OUT_GIF="${OUT_DIR}/dev-forge-${MODE}.gif"
TMP_MP4="$(mktemp /tmp/dev-forge-demo-XXXXXX.mp4)"
trap 'rm -f "$TMP_MP4"' EXIT

if [[ "$MODE" == "cli" ]]; then
    echo "Consejo de privacidad: abre otra terminal ejecutando:"
    echo "  ./scripts/record-demo.sh clean-shell"
    echo "para que el prompt sea simplemente 'forge\$ ' sin mostrar tu usuario ni directorios."
    echo ""
fi

echo "Haz clic sobre la ventana que deseas grabar (${MODE})..."
WIN_INFO="$(xwininfo)"

ABS_X="$(awk '/Absolute upper-left X:/ {print $4}' <<<"$WIN_INFO")"
ABS_Y="$(awk '/Absolute upper-left Y:/ {print $4}' <<<"$WIN_INFO")"
WIN_W="$(awk '/Width:/ {print $2}' <<<"$WIN_INFO")"
WIN_H="$(awk '/Height:/ {print $2}' <<<"$WIN_INFO")"

# Ensure even dimensions for x264/ffmpeg compatibility
WIN_W=$(( WIN_W - (WIN_W % 2) ))
WIN_H=$(( WIN_H - (WIN_H % 2) ))

DISPLAY_VAR="${DISPLAY:-:0.0}"
echo "Geometría detectada: ${WIN_W}x${WIN_H}+${ABS_X},${ABS_Y} en ${DISPLAY_VAR}"
echo "Iniciando grabación en 3 segundos (duración: ${DURATION}s, pulsa 'q' para detener antes)..."
sleep 3

ffmpeg -y -loglevel warning \
    -f x11grab -framerate 15 -video_size "${WIN_W}x${WIN_H}" \
    -i "${DISPLAY_VAR}+${ABS_X},${ABS_Y}" \
    -t "${DURATION}" \
    -c:v libx264 -preset ultrafast -crf 18 -pix_fmt yuv420p \
    "$TMP_MP4"

echo "Optimizando GIF con paleta adaptativa (${FPS} fps, ${WIDTH}px, ${MAX_COLORS} colores)..."
ffmpeg -y -loglevel warning -i "$TMP_MP4" \
    -vf "fps=${FPS},scale=${WIDTH}:-1:flags=lanczos,split[s0][s1];[s0]palettegen=max_colors=${MAX_COLORS}:stats_mode=diff[p];[s1][p]paletteuse=dither=bayer:bayer_scale=3" \
    "$OUT_GIF"

SIZE_HUMAN="$(du -h "$OUT_GIF" | awk '{print $1}')"
echo "OK: GIF generado en ${OUT_GIF} (${SIZE_HUMAN})"

