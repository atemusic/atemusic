# BrowseList Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Un módulo puro `BrowseList` que sustituya la máquina duplicada (modo, tickets, debounce, resultado→mostrar) de las páginas Radio y Podcasts.

**Architecture:** Nuevo `crates/app/src/vm/browse.rs`. Las páginas conservan widgets, timer de GTK y llamadas a SQLite/red, y consultan a `BrowseList` para decidir. Se borran `GridMode`/`mode_for`/`empty_text` de `vm/radio.rs` y `vm/podcasts.rs`.

**Tech Stack:** Rust, crate `app` (`cargo test -p app`).

**Spec:** `docs/plans/2026-12-02-browse-list-design.md` (leer entero; decisiones y esbozo de interfaz vinculantes). Precedente de estilo: `crates/app/src/vm/session.rs`.

## Global Constraints

- Comportamiento observable idéntico; textos sin cambios; `tr` sigue en la vista.
- El ticket se incrementa al empezar una carga (`begin_default`/`begin_search`/`on_query_changed` en modo por defecto), no al agendar el debounce.
- Debounce = 300 ms (`DEBOUNCE`).
- `cargo test --workspace` y `cargo clippy --workspace --all-targets` sin avisos nuevos. Commits en español con `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`.
- Rama/worktree `feat/browse-list`; al fusionar, borrar `target/` del worktree.

## Review Focus

- Respuesta de una búsqueda anterior llega tras empezar otra (o tras recargar el modo por defecto) → se descarta (`None`) → Tarea 1.
- Campo con solo espacios → modo por defecto, sin debounce → Tarea 1.
- Error de búsqueda: rejilla vacía en modo `Results` y toast, no en modo por defecto → Tarea 1.
- Cambio de favorita/suscripción con el campo vacío recarga el modo por defecto; con texto no (usa `mode(query)`) → Tareas 2 y 3.
- Teclear rápido: solo la última consulta llega a ejecutarse (el ejecutor cancela el timer anterior en cada `on_query_changed`) → Tareas 2 y 3.

---

### Task 1: Módulo `BrowseList`

**Files:**
- Create: `crates/app/src/vm/browse.rs`
- Modify: `crates/app/src/vm/mod.rs` (`pub mod browse;`)
- Test: `mod tests` de `browse.rs`

**Interfaces:**
- Produces: exactamente la interfaz del diseño (`Mode`, `Ticket`, `QueryAction`, `Shown<T>`, `DEBOUNCE`, `BrowseList` con `new`, `mode`, `empty_text`, `on_query_changed`, `begin_default`, `begin_search`, `on_default_result`, `on_search_result`). `Ticket` solo se crea dentro del módulo (campo privado).

- [ ] **Step 1: Tests que fallan** (prefijo `browse_`): `browse_mode_ignores_spaces` (`""`, `"  "` → `Default`; `" jazz "` → `Results`), `browse_empty_text_per_mode` (Default → el de `new`, Results → «Sin resultados»), `browse_empty_query_reloads_default_with_new_ticket`, `browse_text_query_debounces_with_trimmed_query_and_300ms`, `browse_stale_search_result_is_dropped` (ticket de `begin_search`, luego otro `begin_search`; el primero → `None`, el segundo → `Some`), `browse_default_reload_invalidates_pending_search`, `browse_search_error_shows_empty_results_with_toast` (`Shown{items:[], mode:Results, toast:Some(texto del closure)}`), `browse_ok_results_have_no_toast`, `browse_default_result_has_default_mode_and_text`.
- [ ] **Step 2:** `cargo test -p app browse_` → falla.
- [ ] **Step 3: Implementar** `browse.rs` según la interfaz (estado: contador `u64` y `default_empty`). Sin GTK ni dependencias nuevas.
- [ ] **Step 4:** `cargo test -p app` y clippy sin avisos nuevos (`#[allow(dead_code)] // TODO tarea 2` solo si hace falta).
- [ ] **Step 5: Commit** `feat(app): BrowseList — modo, tickets, debounce y resultado de listas navegables`.

---

### Task 2: Migrar la página Radio

**Files:**
- Modify: `crates/app/src/views/radio.rs`, `crates/app/src/vm/radio.rs`, `crates/app/tests/radio_vm.rs`

**Interfaces:**
- Consumes: Tarea 1. Produces: `Page` con `list: RefCell<BrowseList>` (creada con `"Busca una emisora o añade una URL"`) en lugar de `gen`; `Page::show(&self, Shown<Station>)`.

- [ ] **Step 1:** En `Page`: quitar `gen`; añadir `list`. `on_changed`: cancelar el timer previo; `match list.on_query_changed(&entry.text())` → `Default(t)` = cargar favoritas con ese ticket; `Debounce{query, delay}` = agendar `timeout_add_local_once(delay, …)` que al dispararse llama `begin_search()` y lanza la búsqueda. `load_favorites` usa `begin_default()`; los resultados pasan por `on_default_result`/`on_search_result` (el closure de error da el texto actual: Offline → `tr("Sin conexión")`, otro → `tr("No se pudo buscar emisoras")`); si devuelve `Some(shown)` → `show` (título de vacío con `tr(shown.empty_text)`, stack, `fill_store`, y toast si lo hay). Sustituir todos los `mode_for(&…text()) == GridMode::Favorites` (líneas ~86, 116, 273, 360) por `list.borrow().mode(&text) == Mode::Default`, y `empty_text(GridMode::Favorites)` (~293) por `tr` del texto por defecto.
- [ ] **Step 2:** Borrar `GridMode`, `mode_for`, `empty_text` de `vm/radio.rs` (conservar `card_subtitle`, `error_text`, `playback_error_text`). Migrar `radio_mode_for_trims` de `tests/radio_vm.rs` a un test equivalente de `BrowseList` ya cubierto por Tarea 1 → borrarlo, anotando la correspondencia.
- [ ] **Step 3:** `cargo build -p app`, `cargo test --workspace`, clippy sin avisos nuevos; `grep -n "GridMode\|mode_for" crates/app/src/views/radio.rs crates/app/src/vm/radio.rs` vacío.
- [ ] **Step 4: Commit** `refactor(app): página Radio usa BrowseList`.

---

### Task 3: Migrar la página Podcasts y limpiar

**Files:**
- Modify: `crates/app/src/views/podcasts.rs`, `crates/app/src/vm/podcasts.rs`, `crates/app/tests/podcast_vm.rs`

**Interfaces:**
- Consumes: Tarea 1 (y el patrón de la Tarea 2). `BrowseList::new("Busca un podcast para suscribirte")`.

- [ ] **Step 1:** Misma migración que la Tarea 2: `Page.list`, `on_changed(country)` con `on_query_changed`/`begin_search`, `load_subscribed` con `begin_default`, errores con `net_error_text(&e, NetAction::Search)` como closure de `on_search_result`; sustituir los `mode_for(...) == GridMode::Subscribed` (líneas ~106, 193, 208, 216) y `empty_text(GridMode::Subscribed)` (~173).
- [ ] **Step 2:** Borrar `vm/podcasts.rs` si queda vacío (y su `pub mod` en `vm/mod.rs` y referencias) o dejar lo que no sea el modo; migrar/borrar `mode_for_trims_spaces` y `empty_texts_depend_on_mode` de `tests/podcast_vm.rs` (cubiertos por `browse_*`). Quitar `#[allow(dead_code)]` temporales de `browse.rs`. Añadir a `GLOSSARY.md` «Lista navegable» (breve).
- [ ] **Step 3:** `cargo test --workspace`, clippy sin avisos nuevos; `grep -rn "GridMode" crates/app` vacío.
- [ ] **Step 4: Commit** `refactor(app): página Podcasts usa BrowseList y se retiran los GridMode duplicados`.

---

## Cierre (orquestador)

Verificación (`cargo test --workspace`, clippy, greps) → merge local a `master` sin push → borrar worktree y `target/` → regenerar `dist/` con `packaging/make-dist.sh` → prueba manual: en Radio y Podcasts, teclear rápido y ver que solo aparece el último resultado; vaciar el campo muestra favoritas/suscritos; marcar favorita/suscribir con el campo vacío recarga la rejilla; buscar sin red muestra el aviso y rejilla vacía.
