#!/usr/bin/env bash
# Genera dist/atemusic-<versión>-x86_64.tar.gz con binario, .desktop, icono e instalador.
#   ./packaging/make-dist.sh              compila en release y empaqueta
#   ./packaging/make-dist.sh --no-build   usa target/release/atemusic ya compilado
# No incluye libwidevinecdm.so (no es redistribuible).
#
# Variable solo para pruebas (test-install.sh):
#   ATEMUSIC_DIST_DIR  directorio de salida en vez de <repo>/dist.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
APP_ID="io.github.atemusic.Atemusic"
OUT="${ATEMUSIC_DIST_DIR:-$ROOT/dist}"

BUILD=1
case "${1:-}" in
    "") ;;
    --no-build) BUILD=0 ;;
    *) echo "uso: $0 [--no-build]" >&2; exit 2 ;;
esac

VERSION="$(sed -n 's/^version *= *"\(.*\)"/\1/p' "$ROOT/crates/app/Cargo.toml" | head -1)"
[ -n "$VERSION" ] || { echo "No se pudo leer la versión de crates/app/Cargo.toml" >&2; exit 1; }

if [ "$BUILD" -eq 1 ]; then
    CARGO="$(command -v cargo || echo "$HOME/.cargo/bin/cargo")"
    (cd "$ROOT" && "$CARGO" build --release -p app)
fi

BIN="$ROOT/target/release/atemusic"
[ -x "$BIN" ] || { echo "No existe $BIN (compila o quita --no-build)" >&2; exit 1; }

NAME="atemusic-$VERSION"
STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT
D="$STAGE/$NAME"
mkdir -p "$D/bin"

install -m 755 "$BIN" "$D/bin/atemusic"
strip "$D/bin/atemusic"
install -m 644 "$ROOT/data/$APP_ID.desktop" "$D/$APP_ID.desktop"
install -m 644 "$ROOT/data/icons/hicolor/scalable/apps/$APP_ID.svg" "$D/$APP_ID.svg"
install -m 755 "$ROOT/packaging/install.sh" "$D/install.sh"
cat > "$D/LEEME.txt" <<EOT
atemusic $VERSION — reproductor de Apple Music para Ubuntu
1. Descomprime:  tar xzf $NAME-x86_64.tar.gz && cd $NAME
2. Instala:      ./install.sh   (comprueba requisitos; ./install.sh --check solo comprueba)
3. Necesitas Google Chrome instalado (aporta el CDM Widevine). Desinstalar: ./install.sh --uninstall
EOT

mkdir -p "$OUT"
TARBALL="$OUT/$NAME-x86_64.tar.gz"
tar czf "$TARBALL" -C "$STAGE" "$NAME"
echo "Generado: $TARBALL ($(du -h "$TARBALL" | cut -f1))"
