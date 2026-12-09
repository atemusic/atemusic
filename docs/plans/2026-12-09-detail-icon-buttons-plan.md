# Botones de icono con leyenda — plan

> Ejecutar con superpowers:executing-plans, una sola tarea.

**Goal:** sustituir los botones `pill` de texto de la cabecera de detalle y el de «Suscribirse» por botones circulares con icono y leyenda debajo.
**Spec:** `docs/plans/2026-12-09-detail-icon-buttons-design.md` (léelo entero; las decisiones de alcance están ahí).
**Tech:** relm4/GTK4/libadwaita, crate `i18n` (Fluent, 6 idiomas).

## Global Constraints
- Sin tooltips: la leyenda es un `gtk::Label` (clase `caption`) bajo cada botón.
- Sin claves i18n nuevas si bastan las existentes; si añades alguna, en los 6 idiomas y respetando `crates/app/tests/i18n_ids.rs`.
- Aleatorio permanece `sensitive(false)`.
- No tocar el motor, MPRIS ni la barra del reproductor.
- Iconos simbólicos del tema; si falta alguno (lista con «+», campana, campana rellena), SVG simbólico propio en los recursos de la app (mirar cómo se empaqueta el icono de la app y `packaging/`).

## Review Focus
- Teclado: cada botón sigue siendo enfocable y activable; su etiqueta accesible es el texto de la leyenda.
- Reproducir con la lista sin canciones reproducibles: botón desactivado (`can_play()`).
- «Añadir a la biblioteca»: tras añadir queda desactivado y con «✓», como hoy.
- Podcasts: el icono y la leyenda pasan entre «Suscribirse» y «Suscrito» al cambiar `subscribed`, y no se queda la clase `suggested-action`.
- Ventana estrecha: las columnas se reparten en `FlowBox` sin cortarse.

### Task 1: Botones de icono con leyenda
**Files:** Modify `crates/app/src/views/detail.rs` (`header()`), `crates/app/src/views/podcast_detail.rs` (botón `subscribe` y su refresco, ~líneas 120-125 y 372); posibles recursos de icono nuevos; CSS de la app si hace falta.
**Produces:** helper `fn action_button(icon: &str, label: &str, style: ActionStyle) -> (gtk::Box, gtk::Button)` (columna botón+leyenda; `ActionStyle::{Primary, Secondary}`) en un módulo de vistas reutilizable por ambas páginas.

- [ ] **Step 1:** escribe un test (de lo que sea testeable sin display; p. ej. la elección de icono/leyenda según estado como función pura) y verifica que falla.
- [ ] **Step 2:** implementa el helper y aplica en `header()` los cuatro botones (Reproducir primario con acento; Aleatorio, Biblioteca, Playlist secundarios `flat`).
- [ ] **Step 3:** podcasts: «Suscribirse» con campana (rellena si suscrito) y leyenda según estado.
- [ ] **Step 4:** `cargo test --workspace` y `cargo clippy` sin avisos nuevos (los existentes de `desktop_install.rs`, `runtime.rs`, `views/actions.rs`, `views/search.rs` y crates `player`/`widevine`/`podcasts` son previos).
- [ ] **Step 5:** comprobación visual con Broadway y captura de pantalla de una playlist, un álbum y un podcast; adjunta las rutas en el informe.
- [ ] **Step 6:** commit en rama `feat/icon-buttons` (worktree), mensaje en español estilo repo. Al terminar, borrar `target/` del worktree.
