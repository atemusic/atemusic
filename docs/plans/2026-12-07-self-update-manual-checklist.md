# Aviso y actualización de versión — checklist manual

Pruebas de extremo a extremo que no se pueden automatizar. Usar una build de **depuración**:
solo ahí se respeta `ATEMUSIC_UPDATE_URL` (en release se usa siempre la URL de GitHub).

## Preparación

1. Directorio de pruebas con un `latest` (JSON de release) y un AppImage falso:
   ```
   mkdir /tmp/su && cd /tmp/su
   printf '#!/bin/sh\necho nueva\n' > atemusic-x86_64.AppImage
   SHA=$(sha256sum atemusic-x86_64.AppImage | cut -d' ' -f1)
   cat > latest <<JSON
   {"tag_name":"build-20990101-abcdef0","html_url":"https://github.com/atemusic/atemusic/releases",
    "assets":[{"name":"atemusic-x86_64.AppImage",
               "browser_download_url":"http://127.0.0.1:8765/atemusic-x86_64.AppImage",
               "digest":"sha256:$SHA"}]}
   JSON
   python3 -m http.server 8765
   ```
2. Compilar con tag antiguo: `ATEMUSIC_BUILD_TAG=build-20200101-0000000 cargo build -p app`.

## Casos

- [ ] **Punto y entrada:** `ATEMUSIC_UPDATE_URL=http://127.0.0.1:8765/latest target/debug/atemusic` → punto rojo en el avatar y entrada «Actualizar a la versión …» en el menú.
- [ ] **Instalar (flujo real):** solo se instala si la build lleva tag (`ATEMUSIC_BUILD_TAG`), existe `APPDIR` y el ejecutable está dentro de `$APPDIR`; `APPIMAGE=…` por sí solo ya no basta. Dos formas de probarlo:
  1. Construir un AppImage de prueba con `ATEMUSIC_BUILD_TAG=build-20200101-0000000 packaging/appimage.sh` (build de depuración si se quiere usar `ATEMUSIC_UPDATE_URL` con http), copiarlo a `/tmp/su/copia.AppImage` (directorio escribible) y ejecutarlo con `ATEMUSIC_UPDATE_URL=http://127.0.0.1:8765/latest`. Pulsar «Actualizar» → diálogo de descarga, el fichero se reemplaza, la app se cierra con normalidad (guarda progreso) y se relanza con entorno limpio.
  2. Simular: compilar con `ATEMUSIC_BUILD_TAG=… cargo build -p app` y lanzar `APPDIR=$PWD/target/debug APPIMAGE=/tmp/su/copia.AppImage ATEMUSIC_UPDATE_URL=… target/debug/atemusic` (el ejecutable queda dentro de `APPDIR`).
- [ ] **`$APPIMAGE` heredado:** `APPIMAGE=/tmp/su/copia.AppImage target/debug/atemusic` (sin `APPDIR`, o desde otro AppImage) → solo enlace, nada se modifica.
- [ ] **Sin red:** `ATEMUSIC_UPDATE_URL=http://127.0.0.1:1/latest` → sin punto, sin errores ni diálogos.
- [ ] **Build de fuente con día antiguo** (sin `ATEMUSIC_BUILD_TAG`; aunque se defina `APPIMAGE`) → aviso; al pulsar, diálogo con el texto de «nueva versión» y botón para abrir la página de la release.
- [ ] **Directorio no escribible:** el AppImage simulado (caso 2 de «Instalar») en un directorio `0o555` → solo enlace, nada se modifica.
- [ ] **Digest incorrecto:** cambiar el `digest` del JSON → «No se pudo actualizar» con el motivo, botón de enlace, y el AppImage original intacto y sin temporales.
- [ ] **Release sin asset / sin digest:** quitar `assets` o `digest` → solo enlace.
- [ ] **Acerca de:** muestra el tag de la build (o la versión de Cargo en builds de fuente).
