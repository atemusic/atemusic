#!/usr/bin/env bash
# Instala atemusic para el usuario actual (sin sudo) en ~/.local.
#   ./install.sh               comprueba requisitos e instala o actualiza (idempotente)
#   ./install.sh --check       solo comprueba los requisitos
#   ./install.sh --force       instala aunque fallen los requisitos obligatorios
#   ./install.sh --uninstall   elimina lo instalado
# Funciona desde el repo (compilado con cargo build --release -p app) y desde el tarball.
#
# Variable solo para pruebas (test-install.sh):
#   ATEMUSIC_TEST_LDD  comando que sustituye a «ldd» al comprobar el binario.
set -euo pipefail

SELF="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
APP_ID="io.github.atemusic.Atemusic"
if [ -x "$SELF/bin/atemusic" ]; then
    # Tarball: todo junto en la carpeta del instalador.
    BIN_SRC="$SELF/bin/atemusic"
    DESKTOP_SRC="$SELF/$APP_ID.desktop"
    ICON_SRC="$SELF/$APP_ID.svg"
else
    ROOT="$(cd "$SELF/.." && pwd)"
    BIN_SRC="$ROOT/target/release/atemusic"
    DESKTOP_SRC="$ROOT/data/$APP_ID.desktop"
    ICON_SRC="$ROOT/data/icons/hicolor/scalable/apps/$APP_ID.svg"
fi

BIN_DST="$HOME/.local/bin/atemusic"
DESKTOP_DST="$HOME/.local/share/applications/$APP_ID.desktop"
ICON_DST="$HOME/.local/share/icons/hicolor/scalable/apps/$APP_ID.svg"

MIN_GTK="4.24"
MIN_ADW="1.10"

refresh_caches() {
    if command -v update-desktop-database >/dev/null 2>&1; then
        update-desktop-database -q "$HOME/.local/share/applications" || true
    fi
    if command -v gtk-update-icon-cache >/dev/null 2>&1 && [ -d "$HOME/.local/share/icons/hicolor" ]; then
        gtk-update-icon-cache -q -t "$HOME/.local/share/icons/hicolor" || true
    fi
}

# --- Comprobación de requisitos -------------------------------------------
ERRORS=0
APT_PKGS=()

good() { echo "  ✓ $1"; }
warn() { echo "  ⚠ $1"; }
bad()  { echo "  ✗ $1"; ERRORS=$((ERRORS + 1)); }
need_pkg() {
    local p
    for p in "${APT_PKGS[@]+"${APT_PKGS[@]}"}"; do [ "$p" = "$1" ] && return 0; done
    APT_PKGS+=("$1")
}

lib_to_pkg() {
    case "$1" in
        libgtk-4.so*)       echo libgtk-4-1 ;;
        libadwaita-1.so*)   echo libadwaita-1-0 ;;
        libpipewire-0.3.so*) echo libpipewire-0.3-0t64 ;;
        libdbus-1.so*)      echo libdbus-1-3 ;;
        *)                  echo "" ;;
    esac
}

check_version() { # paquete mínimo etiqueta
    local ver
    ver="$(dpkg-query -W -f='${Version}' "$1" 2>/dev/null || true)"
    if [ -z "$ver" ]; then
        bad "$3: $1 no está instalado"; need_pkg "$1"
    elif dpkg --compare-versions "$ver" ge "$2"; then
        good "$3 $ver (mínimo $2)"
    else
        bad "$3 $ver, se necesita ≥ $2 (¿mismo Ubuntu que el equipo de origen?)"
    fi
}

check_requirements() {
    ERRORS=0
    APT_PKGS=()
    echo "Requisitos obligatorios:"
    if [ ! -x "$BIN_SRC" ]; then
        bad "no existe $BIN_SRC (compila con: cargo build --release -p app)"
        return
    fi
    local arch
    arch="$(uname -m)"
    if [ "$arch" = "x86_64" ]; then good "arquitectura x86_64"; else bad "arquitectura $arch (se necesita x86_64)"; fi

    local ldd_cmd="${ATEMUSIC_TEST_LDD:-ldd}" out missing=0 line lib pkg
    out="$("$ldd_cmd" "$BIN_SRC" 2>&1 || true)"
    while IFS= read -r line; do
        case "$line" in
            *"not found"*)
                missing=1
                lib="$(echo "$line" | awk '{print $1}')"
                if [[ "$line" == *"version "* ]]; then
                    bad "versión de librería incompatible: $line"
                else
                    pkg="$(lib_to_pkg "$lib")"
                    if [ -n "$pkg" ]; then bad "falta $lib (paquete $pkg)"; need_pkg "$pkg"
                    else bad "falta la librería $lib"; fi
                fi ;;
        esac
    done <<<"$out"
    [ "$missing" -eq 0 ] && good "librerías dinámicas del binario resueltas"

    check_version libgtk-4-1 "$MIN_GTK" "GTK"
    check_version libadwaita-1-0 "$MIN_ADW" "libadwaita"

    echo "Recomendados:"
    local cdm="" f
    for f in /opt/google/chrome/WidevineCdm/_platform_specific/linux_x64/libwidevinecdm.so \
             "$HOME"/.config/google-chrome/WidevineCdm/*/_platform_specific/linux_x64/libwidevinecdm.so; do
        [ -f "$f" ] && cdm="$f"
    done
    if [ -n "$cdm" ]; then good "CDM Widevine: $cdm"
    else warn "no hay CDM Widevine: sin él no hay sonido. Instala Google Chrome."; fi

    if command -v busctl >/dev/null 2>&1 &&
       { busctl --user list --no-legend 2>/dev/null | grep -q '^org.freedesktop.secrets ' ||
         busctl --user list --activatable --no-legend 2>/dev/null | grep -q '^org.freedesktop.secrets '; }; then
        good "Secret Service (org.freedesktop.secrets)"
    else
        warn "sin Secret Service: el token no se guardará. sudo apt install gnome-keyring"
    fi

    if systemctl --user is-active --quiet pipewire 2>/dev/null; then good "PipeWire activo"
    else warn "PipeWire no está activo para este usuario. sudo apt install pipewire"; fi

    if command -v xdg-open >/dev/null 2>&1; then good "navegador para el login (xdg-open)"
    else warn "falta xdg-open para abrir el login. sudo apt install xdg-utils"; fi

    case ":$PATH:" in
        *":$HOME/.local/bin:"*) good "~/.local/bin en el PATH" ;;
        *) warn "~/.local/bin no está en el PATH; la entrada de menú no encontrará 'atemusic'." ;;
    esac

    if [ "$ERRORS" -gt 0 ] && [ "${#APT_PKGS[@]}" -gt 0 ]; then
        echo
        echo "Para arreglarlo: sudo apt install ${APT_PKGS[*]}"
    fi
}

# --- Argumentos -------------------------------------------------------------
MODE=install
FORCE=0
while [ "$#" -gt 0 ]; do
    case "$1" in
        --uninstall) MODE=uninstall ;;
        --check) MODE=check ;;
        --force) FORCE=1 ;;
        *) echo "uso: $0 [--check|--force|--uninstall]" >&2; exit 2 ;;
    esac
    shift
done

if [ "$MODE" = uninstall ]; then
    rm -f "$BIN_DST" "$DESKTOP_DST" "$ICON_DST"
    refresh_caches
    echo "atemusic desinstalado de $HOME/.local."
    exit 0
fi

check_requirements
if [ "$MODE" = check ]; then
    [ "$ERRORS" -eq 0 ]
    exit $?
fi
if [ "$ERRORS" -gt 0 ]; then
    if [ "$FORCE" -eq 1 ]; then
        echo "Aviso: requisitos obligatorios sin cumplir; se instala por --force."
    else
        echo "Instalación abortada (usa --force para ignorarlo)." >&2
        exit 1
    fi
fi

if command -v desktop-file-validate >/dev/null 2>&1; then
    desktop-file-validate "$DESKTOP_SRC"
fi

install -D -m 755 "$BIN_SRC" "$BIN_DST"
install -D -m 644 "$DESKTOP_SRC" "$DESKTOP_DST"
install -D -m 644 "$ICON_SRC" "$ICON_DST"
refresh_caches

echo "atemusic instalado en $HOME/.local:"
echo "  binario:  $BIN_DST"
echo "  entrada:  $DESKTOP_DST"
echo "  icono:    $ICON_DST"
