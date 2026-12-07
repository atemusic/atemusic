# resolve_stream Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Un único módulo `resolve_stream` (siguiendo redirecciones y listas) que usen la conexión de reproducción (`http-source`) y el alta por URL (`radio`).

**Architecture:** Nuevo `crates/http-source/src/resolve.rs`; `live.rs::connect` y `radio::Radio::add_by_url` lo invocan y traducen `ResolveError` a su propio vocabulario de errores.

**Tech Stack:** Rust, `reqwest` (async), `tokio`, tests con el servidor HTTP local de `crates/http-source/tests/support` y `crates/radio/tests/support`.

**Spec:** `docs/plans/2026-12-02-stream-resolve-design.md` (leer entero; interfaz, reglas y tabla de mapeo de errores vinculantes).

## Global Constraints

- Comportamiento idéntico salvo la excepción deliberada del diseño (lista > `MAX_LIST_BYTES` en el alta por URL ahora se rechaza → `RadioError::Unsupported`).
- No cambiar `MAX_LIST_HOPS`, `MAX_LIST_BYTES`, `classify`, `first_stream`, ni el sondeo de audio (`open` en `live.rs`, `read_up_to(PROBE_BYTES)` en `add_by_url`).
- `cargo test --workspace` y `cargo clippy --workspace --all-targets` sin avisos nuevos. Commits en español con `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`.
- Rama/worktree `feat/stream-resolve`; al fusionar, borrar `target/` del worktree.

## Review Focus

- Playlist que apunta a otra playlist hasta superar `MAX_LIST_HOPS` → `TooManyHops` (no bucle infinito) → Tarea 1.
- Lista vacía o sin streams → `EmptyList`; cuerpo > `MAX_LIST_BYTES` → `ListTooBig` → Tarea 1.
- 404 y 429/408 distinguidos por el llamador, no por el módulo (`Status(code)`) → Tareas 1 y 2.
- `Content-Type` genérico/ausente llega como `kind: Other` y `connect` sigue dejándolo pasar → Tarea 2.
- El alta por URL sigue rechazando HTML (`NotAudio`) y aceptando Shoutcast v1 sin tipo → Tarea 3.

---

### Task 1: Módulo `resolve_stream`

**Files:**
- Create: `crates/http-source/src/resolve.rs`
- Modify: `crates/http-source/src/lib.rs` (`pub mod resolve;`)
- Test: `crates/http-source/tests/resolve.rs` (usa `tests/support`)

**Interfaces:**
- Produces: `pub struct Resolved { pub response: reqwest::Response, pub content_type: Option<String>, pub final_url: String, pub kind: StreamKind }`, `#[derive(Debug)] pub enum ResolveError { Http(reqwest::Error), Status(u16), Unsupported, TooManyHops, ListTooBig, EmptyList }`, `pub async fn resolve_stream(http: &reqwest::Client, url: &str) -> Result<Resolved, ResolveError>`. `StreamKind` ya existe en `playlist.rs` (`kind` solo vale `Audio` u `Other`).

- [ ] **Step 1: Tests que fallan** (`resolve_*`, aserciones exactas contra el servidor local): audio directo → `kind==Audio`, `content_type==Some("audio/mpeg")`; lista `.pls`/`.m3u` que apunta a audio → `Resolved` con `final_url` del stream; lista que apunta a lista que apunta a audio dentro del límite → ok; más saltos que `MAX_LIST_HOPS` → `TooManyHops`; lista vacía/sin entradas → `EmptyList`; cuerpo de lista > `MAX_LIST_BYTES` → `ListTooBig`; 404 → `Status(404)`; 429 → `Status(429)`; tipo no soportado → `Unsupported`; sin tipo o genérico → `kind==Other`; se envía la cabecera `Icy-MetaData: 1`.
- [ ] **Step 2:** `cargo test -p http-source resolve_` → falla.
- [ ] **Step 3: Implementar** `resolve.rs` copiando la lógica de `connect` (`live.rs:~145-181`) en versión async; lectura de lista por chunks con tope (como `read_list`, async). Sin tocar aún `live.rs` ni `radio`.
- [ ] **Step 4:** `cargo test -p http-source` y clippy sin avisos nuevos (`#[allow(dead_code)]` no debería hacer falta: es `pub`).
- [ ] **Step 5: Commit** `feat(http-source): resolve_stream — redirecciones y listas hasta el stream`.

---

### Task 2: `connect` usa `resolve_stream`

**Files:**
- Modify: `crates/http-source/src/live.rs` (`connect`, borrar `read_list` síncrono si queda sin uso)
- Test: `crates/http-source/tests/live_source.rs` (regresión; añadir solo si falta cobertura del mapeo)

**Interfaces:**
- Consumes: Tarea 1. `connect(ctx: &Ctx) -> Result<Response, SourceError>` mantiene firma y errores.

- [ ] **Step 1:** Reescribir `connect`: resolver la URL con `ctx.resolver.resolve(&ctx.id)` (igual que ahora), luego `ctx.rt.block_on(resolve_stream(&ctx.http, &url))` y devolver `resolved.response`. Mapeo según la tabla del diseño (408/429/5xx → `Network("HTTP c")`; otro 4xx → `Unavailable("HTTP c")`; textos de `Format` idénticos).
- [ ] **Step 2:** Si falta un test que pruebe el mapeo `Status`→`Unavailable`/`Network`, añadirlo a `live_source.rs` antes del cambio y comprobar que pasa con el código viejo y con el nuevo.
- [ ] **Step 3:** `cargo test -p http-source` y `cargo test --workspace`, clippy sin avisos nuevos; `grep -n "fn read_list" crates/http-source/src/live.rs` vacío.
- [ ] **Step 4: Commit** `refactor(http-source): connect usa resolve_stream`.

---

### Task 3: `add_by_url` usa `resolve_stream`

**Files:**
- Modify: `crates/radio/src/service.rs` (`add_by_url`)
- Test: `crates/radio/tests/service.rs` (regresión + un test nuevo del caso de la excepción)

**Interfaces:**
- Consumes: Tarea 1. `add_by_url(&self, name: &str, url: &str) -> Result<Station, RadioError>` mantiene firma.

- [ ] **Step 1: Test nuevo que falla/pasa según el diseño:** `add_by_url_rejects_oversized_playlist` (lista > `MAX_LIST_BYTES` → `Err(RadioError::Unsupported)`).
- [ ] **Step 2:** Reescribir el bucle de `add_by_url` con `resolve_stream(&self.http, &typed_url)`; mapear según la tabla (`Status(c)`→`Status(c)`; `Unsupported`/`TooManyHops`/`ListTooBig`→`Unsupported`; `EmptyList`→`NotAudio`; `Http(e)`→`RadioError::from(e)`); `Audio` → `read_up_to(PROBE_BYTES)` + códec por `content_type` (`audio/mpeg|audio/mp3` → MP3, resto AAC); `Other` genérico (`is_generic`) → sin códec; `Other` no genérico → `NotAudio`. Se conserva guardar `typed_url`. Borrar imports y constantes que queden sin uso.
- [ ] **Step 3:** `cargo test --workspace`, clippy sin avisos nuevos; los tests existentes de `radio/tests/service.rs` pasan sin modificarse.
- [ ] **Step 4:** Actualizar el comentario de `add_by_url` («las mismas reglas que la reproducción», ahora literal) y el apartado de excepción en el diseño si algo difiere.
- [ ] **Step 5: Commit** `refactor(radio): add_by_url usa resolve_stream`.

---

## Cierre (orquestador)

Verificación → merge local a `master` sin push → borrar worktree y `target/` → regenerar `dist/` → prueba manual: añadir una emisora por URL (directa, `.pls`, `.m3u`), reproducirla y comprobar que una URL HTML se rechaza con «La URL no es una emisora de audio».
