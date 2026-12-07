# Aviso y actualización automática de versión — diseño

## Intención

Que atemusic avise al usuario cuando hay una versión nueva y le deje actualizarse sin salir de la app. Hoy cada release de GitHub trae un AppImage nuevo, pero la app no sabe nada de ello.

## Alcance

**Objetivos**
- La app consulta periódicamente la última release de GitHub.
- Si hay una más nueva: punto rojo sobre el usuario del pie de la barra lateral y, en su menú, una entrada «Actualizar a la versión X» junto a «Acerca de».
- AppImage: descarga, verifica, sustituye el fichero y relanza.
- Compilado desde el fuente: solo avisa y enlaza a la release; no descarga nada.

**No objetivos**
- No actualiza en silencio ni sin que el usuario lo pida.
- No gestiona versiones intermedias, canales ni rollback.

**Anti-objetivos**
- Enviar datos del usuario (la consulta es un GET anónimo).
- Dejar un AppImage a medias si algo falla.

## Decisiones (elegidas por el usuario)

1. **Identificador de versión = tag de la release** (`build-AAAAMMDD-sha7`). El CI lo incrusta en el binario al compilar. Alternativa descartada: subir `CARGO_PKG_VERSION` a mano en cada publicación.
2. **Reemplazo atómico del AppImage.** Alternativa descartada: descargar a `~/Descargas` para que el usuario lo sustituya.

## Diseño

### Identidad de la build
- El workflow calcula el tag antes de compilar y lo pasa como variable de entorno `ATEMUSIC_BUILD_TAG`. El paso de publicación usa ese mismo tag.
- El día del tag (`AAAAMMDD`) es el del **commit** de origen, no el de la hora de publicación de la release.
- La app lee el tag con `option_env!("ATEMUSIC_BUILD_TAG")` en compilación. Un `build.rs` incrusta además `ATEMUSIC_COMMIT_DAY` (día `AAAAMMDD` UTC del commit, vía `git log`). Si no hay git, se omite.

### Módulo `update` (nuevo, en el crate `app`)
Interfaz pequeña y testeable sin red real:
- `check(client, current) -> Option<Release>`: GET `https://api.github.com/repos/atemusic/atemusic/releases/latest`; devuelve `tag`, `html_url`, y el asset `atemusic-x86_64.AppImage` (`browser_download_url`, `digest` sha256).
- Decisión de «hay nueva»:
  - Build con tag (AppImage de CI): `release.tag != current_tag`.
  - Build sin tag (fuente): día del tag de la release `>` `ATEMUSIC_COMMIT_DAY` (granularidad de día); sin día, no avisa.
- `apply(release, appimage_path)`: descarga a un fichero temporal en el mismo directorio que `$APPIMAGE`, comprueba el sha256, `chmod +x`, `rename` sobre el original y relanza el proceso.
- Cualquier fallo (red, 403 por límite de la API, sha distinto, directorio no escribible) deja el AppImage actual intacto y cae al aviso con enlace a la release.

### Cuándo comprueba
Una vez al arrancar y luego cada 6 h mientras la app esté abierta, en el runtime tokio existente. Sin red o con error: silencio, se reintenta en el siguiente ciclo. Se guarda el último resultado solo en memoria.

### Interfaz
- `Sidebar` gana `set_update_available(Option<&str>)`: muestra/oculta el punto rojo sobre el avatar y añade/quita la entrada del menú «Actualizar a la versión X» (misma lista que Acerca de / Idioma / Cerrar sesión).
- «Acerca de» muestra también la versión instalada (tag si lo hay, si no `CARGO_PKG_VERSION`).
- Pulsar «Actualizar»: si `$APPIMAGE` está definido y es escribible → `apply` con un diálogo de progreso corto y relanzado; si no → abre la URL de la release con el navegador.
- Textos nuevos en los 6 `.ftl` (es/en/fr/de/ru/pt).

### CI
Cambios mínimos en `appimage.yml`: calcular el tag antes de `Build AppImage`, exportarlo como `ATEMUSIC_BUILD_TAG` y reutilizarlo al crear la release.

## Pruebas
- `update`: decisión de nueva versión (con tag, sin tag, fecha), parseo del JSON de la API y del `digest`, con `wiremock` (ya está en dev-dependencies). `apply` en un directorio temporal: éxito, sha incorrecto, directorio de solo lectura.
- UI: lógica de visibilidad del punto/entrada probada como las demás utilidades de `sidebar.rs`; resto con checklist manual.

## Lo que queda para quien construya
Forma exacta del diálogo de progreso, el estilo CSS del punto rojo, el relanzado (`exec` del nuevo AppImage con los mismos argumentos) y el mensaje de error visible cuando la actualización cae al aviso.
