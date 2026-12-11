# Elección de renderer (GPU / Cairo) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans (cada tarea en su propia sesión nueva, ver «Ejecución»). Steps use checkbox (`- [ ]`) syntax.

**Goal:** elegir desde el menú de la cuenta entre renderizar con GPU o con Cairo; la elección se guarda y se aplica al reiniciar.

**Architecture:** `renderer_store.rs` (análogo a `language_store.rs`) guarda la elección en `data_dir/renderer` y decide si hay que fijar `GSK_RENDERER=cairo`; `main()` lo aplica antes de cualquier hilo y de GTK. `views/renderer.rs` (análogo a `views/language.rs`) es el diálogo; entrada nueva en el menú de la cuenta.

**Tech Stack:** Rust, relm4/libadwaita, i18n con ficheros `.ftl` (es, en, fr, de, pt, ru).

**Spec:** `docs/plans/2026-12-11-renderer-choice-design.md`

## Global Constraints

- Valor por defecto: GPU = no tocar el entorno. Fichero ausente/ilegible/desconocido → GPU.
- Si `GSK_RENDERER` ya está definida (y no vacía) en el entorno, manda el entorno.
- Sin opción «Automático». Dos opciones: «GPU (predeterminado)» y «Cairo (menos memoria)».
- Textos en los seis idiomas; `cargo test -p app --test i18n_ids` y los tests de `i18n` deben pasar.
- Comentarios y mensajes en español, como el resto del repo.
- Antes de cerrar la rama: borrar artefactos de compilación de su worktree (`target/`) tras fusionar.

## Review Focus

- Fichero `renderer` con `CAIRO\n` o espacios → Cairo (tolerante, como `language`).
- Fichero con basura o bytes no UTF-8 → GPU, sin pánico.
- Elección Cairo + `GSK_RENDERER=gl` en el entorno → no se sobrescribe.
- Elección Cairo + `GSK_RENDERER=""` (vacía) → se trata como no definida y se fija `cairo`.
- Elegir GPU tras haber elegido Cairo borra el fichero (vuelve al estado inicial).

---

### Task 1: `renderer_store` y aplicación en el arranque

**Files:**
- Create: `crates/app/src/renderer_store.rs`
- Create: `crates/app/tests/renderer_store.rs`
- Modify: `crates/app/src/lib.rs` (declarar `pub mod renderer_store;` junto a `pub mod language_store;`)
- Modify: `crates/app/src/language_store.rs` (`write_atomic` pasa a `pub(crate)` para reutilizarlo)
- Modify: `crates/app/src/main.rs` (llamada al arranque)

**Interfaces:**
- Produces (`app::renderer_store`):
  - `#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum Renderer { Gpu, Cairo }`
  - `pub fn renderer_file(home: &Path) -> PathBuf` → `data_dir(home).join("renderer")`
  - `pub fn load(path: &Path) -> Renderer` — ausente/ilegible/no UTF-8/desconocido → `Gpu`; `trim` y sin distinguir mayúsculas; `"cairo"` → `Cairo`.
  - `pub fn save(path: &Path, r: Renderer)` — `Cairo` escribe `cairo` de forma atómica; `Gpu` borra el fichero. Errores de E/S ignorados.
  - `pub fn gsk_renderer_override(choice: Renderer, env_gsk: Option<&str>) -> Option<&'static str>` — `Some("cairo")` solo si `choice == Cairo` y `env_gsk` es `None` o vacío; si no, `None`.
  - `pub fn apply_at_startup(home: &Path)` — carga la elección, consulta `std::env::var("GSK_RENDERER")` y, si `gsk_renderer_override` devuelve `Some(v)`, hace `std::env::set_var("GSK_RENDERER", v)`.

- [ ] **Step 1: Write the failing tests** en `crates/app/tests/renderer_store.rs` (mismo estilo que `tests/language_store.rs`, con `tempfile`):
  - `guardar_y_cargar`: `save(f, Cairo)` → `load(f) == Cairo`; fichero en subdirectorio inexistente se crea.
  - `gpu_borra_el_fichero`: tras `save(f, Cairo)` y `save(f, Gpu)`, `!f.exists()` y `load(f) == Gpu`.
  - `contenido_corrupto_es_gpu`: ausente, `b""`, `b"xx"`, `b"\xff\xfe\x00\x80"` → `Gpu`; `b"CAIRO\n"` y `b" cairo "` → `Cairo`.
  - `el_entorno_manda`: `gsk_renderer_override(Cairo, None) == Some("cairo")`; `(Cairo, Some("")) == Some("cairo")`; `(Cairo, Some("gl")) == None`; `(Gpu, None) == None`; `(Gpu, Some("")) == None`.
- [ ] **Step 2: Run** `cargo test -p app --test renderer_store` → falla (módulo inexistente).
- [ ] **Step 3: Implement** `renderer_store.rs` con las firmas de Interfaces; reutilizar `language_store::write_atomic` (hacerlo `pub(crate)`), no duplicarlo. Declarar el módulo en `lib.rs`.
- [ ] **Step 4: Run** `cargo test -p app --test renderer_store` → PASS.
- [ ] **Step 5: Wire en `main()`**: primera sentencia de `main()` tras leer `argv` y **antes** del bloque `--measure` (que lanza un hilo): `if let Some(h) = std::env::var_os("HOME") { app::renderer_store::apply_at_startup(Path::new(&h)); }`. Si el crate fuese edición 2024, `set_var` requiere `unsafe` con un comentario `// SAFETY:` (aún no hay otros hilos).
- [ ] **Step 6: Verify** `cargo build -p app` compila; `cargo test -p app` pasa.
- [ ] **Step 7: Commit** `feat(app): guardar la elección de renderer y aplicarla al arrancar`.

### Task 2: diálogo «Renderizado» y entrada de menú

**Files:**
- Create: `crates/app/src/views/renderer.rs`
- Modify: `crates/app/src/views/mod.rs` (`pub mod renderer;` tras `pub mod radio;`)
- Modify: `crates/app/src/views/sidebar.rs` (campo `on_renderer: Callback` en `UserFooter`, entrada `tr("renderer-menu")` entre «Idioma» y «Cerrar sesión» en el array del menú, `pub fn connect_renderer(&self, f: impl Fn() + 'static)` análogo a `connect_language`)
- Modify: `crates/app/src/views/profile.rs` (`sidebar.connect_renderer(move || super::renderer::open(&ctx))`, como `connect_language`)
- Modify: `crates/app/tests/i18n_ids.rs` (añadir `"renderer-"` a `ZONES` y subir la longitud del array a 25)
- Modify: `crates/i18n/locales/{es,en,fr,de,pt,ru}/atemusic.ftl` (ids nuevos al final del bloque de idioma)

**Interfaces:**
- Consumes (Task 1): `renderer_store::{Renderer, renderer_file, load, save}`.
- Produces: `pub fn open(ctx: &Ctx)` en `views::renderer`.
- Ids i18n nuevos (en los seis idiomas): `renderer-menu` (es «Renderizado»), `renderer-dialog-heading`, `renderer-dialog-body` (explica que GPU es el predeterminado y Cairo usa menos memoria pero puede ir peor en pantallas grandes), `renderer-gpu` («GPU (predeterminado)»), `renderer-cairo` («Cairo (menos memoria)»), `renderer-cancel`, `renderer-apply`, `renderer-restart-toast` («El renderizado se aplicará al reiniciar atemusic»).

- [ ] **Step 1: Failing test** en `i18n_ids.rs`: añadir `"renderer-"` a `ZONES` (25 elementos). Ejecutar `cargo test -p app --test i18n_ids` → debe fallar al añadir el código que usa los ids sin definirlos (hacerlo tras escribir Step 2, o comprobar el fallo con un id temporal).
- [ ] **Step 2: Implement** `views::renderer::open(ctx: &Ctx)` copiando la estructura de `views::language::open`: `adw::AlertDialog` con dos `CheckButton` agrupados («GPU», «Cairo»), seleccionado el que devuelve `load(&renderer_file(&home))`; respuesta `apply` → `save(...)` y `ctx.shell.toast(&tr("renderer-restart-toast"))`; `cancel` no hace nada. Sin tests de GTK (como `language.rs`, solo lógica pura ya cubierta en Task 1).
- [ ] **Step 3: Menú**: cambios en `sidebar.rs` y `profile.rs` como arriba.
- [ ] **Step 4: Textos**: añadir los ocho ids en los seis `.ftl`, con traducciones naturales (los `.ftl` de es y en ya tienen el bloque `language-*` como referencia de tono).
- [ ] **Step 5: Verify** `cargo test -p app` y `cargo test -p i18n` pasan; `cargo clippy -p app` sin avisos nuevos.
- [ ] **Step 6: Prueba manual** (anotar en el informe, sin automatizar): arrancar la app, menú de cuenta → «Renderizado», elegir Cairo, reiniciar y comprobar con `cargo run -p app --release -- --measure 15` que el RSS baja (~215 MiB frente a ~375 MiB); volver a GPU y comprobar que sube.
- [ ] **Step 7: Commit** `feat(app): elegir renderer GPU o Cairo desde el menú de la cuenta`.

## Ejecución

Dos tareas secuenciales (la 2 consume el módulo de la 1). Cada una en una sesión nueva con agente codificador Sonnet, effort medium, en un worktree propio; el orquestador revisa y verifica. Tras fusionar en master: borrar `target/` del worktree y regenerar `dist/` (`packaging/make-dist.sh`) para la prueba manual.
