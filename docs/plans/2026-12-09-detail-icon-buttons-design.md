# Botones de icono en la cabecera de detalle — diseño corto

## Intención
Los botones de texto estándar de GNOME en la cabecera de detalle (playlist, álbum…) no gustan al usuario. Se sustituyen por iconos con tooltip.

## Decisión del usuario
Alternativa **B**: Reproducir como círculo grande con el acento; Aleatorio, Añadir a la biblioteca y Añadir a playlist como círculos pequeños, planos (`flat`, `circular`). Prototipo: `/tmp/atemusic-botones.html` (no se versiona).

## Alcance (decidido con el usuario)
- Cabecera de `header()` en `crates/app/src/views/detail.rs` (la comparten todas las vistas de detalle) y el botón «Suscribirse» de `crates/app/src/views/podcast_detail.rs`. Otros botones `pill` (selector de playlist, crear, login) no se tocan.
- **Leyenda debajo de cada icono, sin tooltip**: cada acción es una columna (botón circular + `gtk::Label` con clase `caption` debajo). La leyenda reutiliza los textos i18n existentes (`player-play`, `detail-shuffle`, `action-add-to-library`, `action-add-to-playlist`, `podcast-subscribe`); sin claves nuevas salvo que falte el texto de «suscrito».
- Reproducir: círculo grande con acento (`suggested-action`, `circular`). Resto: círculos pequeños `flat` `circular`.
- Aleatorio: **sigue desactivado** en este proyecto; se activará en el proyecto 2 (modos de reproducción).
- Añadir a la biblioteca: icono «+» que pasa a «✓» (`object-select-symbolic`) al añadirse.
- Suscribirse (podcasts): **campana** (icono relleno si ya suscrito) con leyenda «Suscribirse» / «Suscrito».
- Iconos simbólicos del tema; si falta alguno (p. ej. lista con «+», campana), se empaqueta un SVG simbólico propio en los recursos de la app.
- Prototipos visuales: `/tmp/atemusic-botones.html` y `/tmp/atemusic-suscribir.html` (no se versionan).

## Proyecto 2 (aparte, con su propio diseño)
Modos persistentes de reproducción como en Apple Music: aleatorio (interruptor) y repetir (cicla off → lista → canción), en el motor/cola, MPRIS y barra del reproductor; el botón «Aleatorio» de la cabecera reproduce mezclado y activa el modo.

## Approaches
A (círculos iguales), C (play en píldora), D (grupo segmentado): descartadas por el usuario en favor de B (jerarquía clara).

## Anti-objetivos
Perder la accesibilidad: cada botón de icono lleva su leyenda visible (que también es su etiqueta accesible).

## Verificación
Prueba visual vía Broadway/binario instalado; tests existentes (i18n, vistas) siguen verdes.
