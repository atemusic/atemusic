# Paquete para otro ordenador e instalador con comprobación de requisitos

Fecha: 2026-11-23 · Estado: **aprobado por el usuario** (mismo Ubuntu en el otro equipo; quiere una comprobación de requisitos en `install.sh`)

## Intención
Poder probar atemusic en otro ordenador con el mismo Ubuntu sin compilar allí, y que el instalador diga claramente qué falta.

## Enfoques
- **`.tar.gz` con binario e instalador (elegido).** Pesa unos 10 MB y usa las librerías del sistema, que son las mismas.
- **AppImage.** Habría que empaquetar GTK4 y libadwaita (80–120 MB) y tiene problemas de temas. Es innecesaria con el mismo Ubuntu.
- **Flatpak.** No puede usar el CDM de Chrome sin permisos especiales; queda descartado.

## Comportamiento
- `packaging/make-dist.sh` compila en release (o usa el binario ya compilado con `--no-build`) y genera
  `dist/atemusic-<versión>-x86_64.tar.gz`. La versión sale de `crates/app/Cargo.toml`. Contiene una carpeta `atemusic-<versión>/` con:
  - `bin/atemusic`, ya sin símbolos de depuración (`strip`);
  - el `.desktop` y el icono;
  - `install.sh`;
  - `LEEME.txt`, con las instrucciones en tres líneas.
- **No incluye `libwidevinecdm.so`** (regla del proyecto). `dist/` va en `.gitignore`.
- `install.sh` funciona igual desde el repo (`target/release/atemusic`) que desde el tarball (`bin/atemusic`).
- **Comprobación de requisitos** (`install.sh --check` la ejecuta sola; la instalación normal la ejecuta antes de instalar).
  Imprime una lista con ✓/✗/⚠ y, en cada fallo, el `sudo apt install …` que lo arregla.
  - **Obligatorios** (si fallan, la instalación se aborta salvo con `--force`):
    - arquitectura x86_64;
    - `ldd` del binario sin «not found» ni «version … not found»; cada librería que falte se traduce a su paquete apt (gtk4 → `libgtk-4-1`, libadwaita → `libadwaita-1-0`, pipewire → `libpipewire-0.3-0t64`, dbus → `libdbus-1-3`, y en otro caso se muestra el nombre de la librería);
    - versiones mínimas, consultadas con `dpkg-query`: GTK ≥ 4.24 y libadwaita ≥ 1.10.
  - **Recomendados** (solo avisan):
    - **CDM Widevine:** en las mismas rutas que `crates/widevine/src/locate.rs` (`/opt/google/chrome/WidevineCdm/_platform_specific/linux_x64/libwidevinecdm.so` y `~/.config/google-chrome/WidevineCdm/*/_platform_specific/linux_x64/libwidevinecdm.so`). Sin él no hay sonido: «instala Google Chrome».
    - **Secret Service** (`org.freedesktop.secrets` en el bus de sesión): sin él, el token no se guarda.
    - **PipeWire** activo para el usuario.
    - **Un navegador** para el login (`xdg-open`).
    - **`~/.local/bin` en el `PATH`.**

## Fuera de alcance
AppImage, Flatpak, paquetes `.deb` y otras distribuciones.
