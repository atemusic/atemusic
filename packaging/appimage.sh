#!/usr/bin/env bash
# Genera atemusic-x86_64.AppImage en la raíz del repo con linuxdeploy + plugin GTK.
#   ./packaging/appimage.sh              compila en release y empaqueta
#   ./packaging/appimage.sh --no-build   usa el binario ya compilado
# Respeta CARGO_TARGET_DIR. No incluye libwidevinecdm.so ni libpipewire (se usan las del sistema).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
APP_ID="io.github.atemusic.Atemusic"
TARGET="${CARGO_TARGET_DIR:-$ROOT/target}"
CACHE="${XDG_CACHE_HOME:-$HOME/.cache}/atemusic-appimage"

BUILD=1
case "${1:-}" in
    "") ;;
    --no-build) BUILD=0 ;;
    *) echo "uso: $0 [--no-build]" >&2; exit 2 ;;
esac

if [ "$BUILD" -eq 1 ]; then
    CARGO="$(command -v cargo || echo "$HOME/.cargo/bin/cargo")"
    (cd "$ROOT" && "$CARGO" build --release -p app)
fi
BIN="$TARGET/release/atemusic"
[ -x "$BIN" ] || { echo "No existe $BIN (compila o quita --no-build)" >&2; exit 1; }

mkdir -p "$CACHE"
fetch() { # url destino
    [ -s "$2" ] || curl -fsSL --retry 3 -o "$2" "$1"
    chmod +x "$2"
}
GH=https://github.com/linuxdeploy
fetch "$GH/linuxdeploy/releases/download/continuous/linuxdeploy-x86_64.AppImage" "$CACHE/linuxdeploy-x86_64.AppImage"
fetch "https://raw.githubusercontent.com/linuxdeploy/linuxdeploy-plugin-gtk/master/linuxdeploy-plugin-gtk.sh" "$CACHE/linuxdeploy-plugin-gtk.sh"
fetch "$GH/linuxdeploy-plugin-appimage/releases/download/continuous/linuxdeploy-plugin-appimage-x86_64.AppImage" "$CACHE/linuxdeploy-plugin-appimage-x86_64.AppImage"

cd "$ROOT"
rm -rf AppDir
STRIPPED="$(mktemp -d)"
trap 'rm -rf "$STRIPPED"' EXIT
install -m 755 "$BIN" "$STRIPPED/atemusic"
strip "$STRIPPED/atemusic"

export PATH="$CACHE:$PATH"
export DEPLOY_GTK_VERSION=4
export APPIMAGE_EXTRACT_AND_RUN=1
export LDAI_OUTPUT=atemusic-x86_64.AppImage
export LINUXDEPLOY_OUTPUT_VERSION=
"$CACHE/linuxdeploy-x86_64.AppImage" \
    --appdir AppDir \
    --executable "$STRIPPED/atemusic" \
    --desktop-file "data/$APP_ID.desktop" \
    --icon-file "data/icons/hicolor/scalable/apps/$APP_ID.svg" \
    --icon-file "data/icons/hicolor/48x48/apps/$APP_ID.png" \
    --icon-file "data/icons/hicolor/64x64/apps/$APP_ID.png" \
    --icon-file "data/icons/hicolor/128x128/apps/$APP_ID.png" \
    --icon-file "data/icons/hicolor/256x256/apps/$APP_ID.png" \
    --icon-file "data/icons/hicolor/512x512/apps/$APP_ID.png" \
    --exclude-library 'libpipewire-0.3.so*' \
    --plugin gtk

# libadwaita gestiona el tema, y el backend gráfico lo elige GTK (Wayland, X11 o Broadway): que el hook no los fuerce.
HOOK="$(ls AppDir/apprun-hooks/linuxdeploy-plugin-gtk.sh)"
sed -i "/GTK_THEME/d;/GDK_BACKEND/d" "$HOOK"

# .DirIcon (icono del propio fichero AppImage en el gestor de archivos) debe ser un PNG, no el SVG.
cp "data/icons/hicolor/256x256/apps/$APP_ID.png" AppDir/.DirIcon.tmp && mv -f AppDir/.DirIcon.tmp AppDir/.DirIcon
cp "data/icons/hicolor/256x256/apps/$APP_ID.png" "AppDir/$APP_ID.png"

"$CACHE/linuxdeploy-x86_64.AppImage" --appdir AppDir --output appimage
[ -f atemusic-x86_64.AppImage ] || mv ./*.AppImage atemusic-x86_64.AppImage
echo "Generado: $ROOT/atemusic-x86_64.AppImage ($(du -h atemusic-x86_64.AppImage | cut -f1))"
