#!/usr/bin/env bash
# Pruebas de install.sh y make-dist.sh. Usan siempre un HOME temporal.
set -uo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$HERE/.." && pwd)"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
export HOME="$TMP/home"
mkdir -p "$HOME"
unset XDG_DATA_HOME XDG_CONFIG_HOME

FAILS=0
ok()   { echo "  ok   - $1"; }
fail() { echo "  FAIL - $1"; FAILS=$((FAILS + 1)); }
assert_eq() { if [ "$2" = "$3" ]; then ok "$1"; else fail "$1 (esperado '$3', obtenido '$2')"; fi; }
assert_contains() { if grep -q -- "$3" <<<"$2"; then ok "$1"; else fail "$1 (falta '$3' en: $2)"; fi; }

echo "1. --check en esta máquina"
out="$("$HERE/install.sh" --check 2>&1)"; rc=$?
assert_eq "--check sale con 0" "$rc" 0
assert_contains "--check lista ✓" "$out" "✓"

echo "2. binario con librerías sin resolver"
cat > "$TMP/fake-ldd" <<'EOS'
#!/usr/bin/env bash
echo "	libgtk-4.so.1 => not found"
echo "	libadwaita-1.so.0 => not found"
echo "	libfoo.so.9 => not found"
EOS
chmod +x "$TMP/fake-ldd"
out="$(ATEMUSIC_TEST_LDD="$TMP/fake-ldd" "$HERE/install.sh" --check 2>&1)"; rc=$?
if [ "$rc" -ne 0 ]; then ok "--check falla con libs ausentes"; else fail "--check debería fallar"; fi
assert_contains "sugiere libgtk-4-1" "$out" "libgtk-4-1"
assert_contains "sugiere libadwaita-1-0" "$out" "libadwaita-1-0"
assert_contains "muestra librería desconocida" "$out" "libfoo.so.9"
assert_contains "sugiere apt" "$out" "sudo apt install"
out="$(ATEMUSIC_TEST_LDD="$TMP/fake-ldd" "$HERE/install.sh" 2>&1)"; rc=$?
if [ "$rc" -ne 0 ]; then ok "instalar aborta con fallos"; else fail "instalar debería abortar"; fi
[ ! -e "$HOME/.local/bin/atemusic" ] && ok "no se instaló nada" || fail "se instaló pese al fallo"

echo "3. instalar y desinstalar en HOME temporal"
"$HERE/install.sh" >/dev/null 2>&1; rc=$?
assert_eq "install sale con 0" "$rc" 0
[ -x "$HOME/.local/bin/atemusic" ] && ok "binario instalado" || fail "falta binario"
[ -f "$HOME/.local/share/applications/io.github.atemusic.Atemusic.desktop" ] && ok "desktop instalado" || fail "falta desktop"
[ -f "$HOME/.local/share/icons/hicolor/scalable/apps/io.github.atemusic.Atemusic.svg" ] && ok "icono instalado" || fail "falta icono"
"$HERE/install.sh" --uninstall >/dev/null 2>&1; rc=$?
assert_eq "uninstall sale con 0" "$rc" 0
[ ! -e "$HOME/.local/bin/atemusic" ] && ok "binario eliminado" || fail "binario sigue"
[ ! -e "$HOME/.local/share/applications/io.github.atemusic.Atemusic.desktop" ] && ok "desktop eliminado" || fail "desktop sigue"

echo "4. make-dist.sh --no-build"
DIST="$TMP/dist"
ATEMUSIC_DIST_DIR="$DIST" "$HERE/make-dist.sh" --no-build >"$TMP/mk.log" 2>&1; rc=$?
assert_eq "make-dist sale con 0" "$rc" 0
tarball="$(ls "$DIST"/atemusic-*-x86_64.tar.gz 2>/dev/null | head -1)"
[ -n "$tarball" ] && ok "tarball generado" || fail "no hay tarball (ver $TMP/mk.log)"
if [ -n "$tarball" ]; then
    mkdir "$TMP/x"; tar xzf "$tarball" -C "$TMP/x"
    d="$(echo "$TMP"/x/atemusic-*)"
    [ -x "$d/bin/atemusic" ] && ok "contiene bin/atemusic" || fail "falta bin/atemusic"
    [ -f "$d/LEEME.txt" ] && ok "contiene LEEME.txt" || fail "falta LEEME.txt"
    if tar tzf "$tarball" | grep -q libwidevinecdm; then fail "incluye libwidevinecdm"; else ok "sin libwidevinecdm"; fi
    "$d/install.sh" --check >/dev/null 2>&1; rc=$?
    assert_eq "install.sh --check del tarball sale con 0" "$rc" 0
    "$d/install.sh" >/dev/null 2>&1; rc=$?
    assert_eq "install.sh del tarball instala" "$rc" 0
    [ -x "$HOME/.local/bin/atemusic" ] && ok "instalado desde tarball" || fail "no instalado desde tarball"
fi

echo
if [ "$FAILS" -eq 0 ]; then echo "TODO OK"; else echo "$FAILS fallo(s)"; exit 1; fi
