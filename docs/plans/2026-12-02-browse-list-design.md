# Módulo `BrowseList` — diseño

Fecha: 2026-12-02. Origen: revisión `improve-codebase-architecture`, candidato 3 («One browse-list
module for Radio / Podcasts»). Vocabulario: **módulo**, **interfaz**, **profundidad**, **seam**,
**adaptador**, **apalancamiento**, **localidad**. Dominio en `GLOSSARY.md`.

## Problema

`views/radio.rs` y `views/podcasts.rs` reimplementan la misma máquina: contador `gen` para
descartar respuestas obsoletas, `debounce` de 300 ms, elección de modo según el campo de búsqueda
(`mode_for`), texto de «vacío» según modo y «error de búsqueda → toast + rejilla vacía». Además
`vm/radio.rs` y `vm/podcasts.rs` duplican `GridMode`/`mode_for`/`empty_text`, que son **shallow**
(borrarlos solo mueve 10 líneas). El guard de generación y la decisión de debounce no tienen tests
(viven en código GTK). `mode_for(&entry.text()) == Favorites/Subscribed` se repite en 8 sitios de las
vistas (recargar tras un cambio de favorita/suscripción).

## Objetivos / no-objetivos

- **Objetivo:** un módulo `BrowseList` (puro) que concentre modo, tickets de generación, decisión
  de debounce y paso de resultado a «qué mostrar»; probado sin GTK; las dos páginas son sus
  adaptadores.
- **No-objetivos:** widgets, `fill_store`, menús, el toggle de favoritas de `search.rs`, la edición
  de tarjetas de `on_station_changed`, funciones nuevas, cambiar textos.
- **Comportamiento observable idéntico.**

## Decisiones (acordadas con el usuario)

1. Se hace el candidato 3 ahora; el 4 (resolución de streams) queda para después.
2. **Alcance:** modo según consulta, guard de generación, decisión de debounce y resultado →
   «qué mostrar» (items, modo, texto de vacío y toast de error).
3. **Forma:** valores/decisiones puras; el timer de GTK y las llamadas a SQLite/red se quedan en
   la página (ejecutor). Dos adaptadores reales: radio y podcasts.
4. **Modos:** un único `Mode { Default, Results }` (reemplaza `GridMode::{Favorites,Subscribed,Results}`);
   el texto de «vacío» del modo por defecto lo aporta el adaptador. Los tests de `mode_for`/
   `empty_text` migran a `BrowseList`; las piezas viejas se borran.

## Interfaz objetivo (esbozo; lo concreta el plan)

```rust
// crates/app/src/vm/browse.rs
#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum Mode { Default, Results }
#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub struct Ticket(u64);
#[derive(Debug, PartialEq)] pub enum QueryAction { Default(Ticket), Debounce { query: String, delay: Duration } }
#[derive(Debug, PartialEq)] pub struct Shown<T> { pub items: Vec<T>, pub mode: Mode, pub empty_text: &'static str, pub toast: Option<String> }
pub const DEBOUNCE: Duration = Duration::from_millis(300);
pub struct BrowseList { /* gen, default_empty */ }
impl BrowseList {
    pub fn new(default_empty: &'static str) -> Self;
    pub fn mode(&self, query: &str) -> Mode;                  // espacios no cuentan
    pub fn empty_text(&self, mode: Mode) -> &'static str;     // Default → default_empty; Results → "Sin resultados"
    pub fn on_query_changed(&mut self, raw: &str) -> QueryAction; // Default(ticket nuevo) | Debounce{query recortada, DEBOUNCE}
    pub fn begin_default(&mut self) -> Ticket;                // recarga por defecto (nuevo ticket)
    pub fn begin_search(&mut self) -> Ticket;                 // al disparar el debounce (nuevo ticket)
    pub fn on_default_result<T>(&self, t: Ticket, items: Vec<T>) -> Option<Shown<T>>; // None si obsoleto
    pub fn on_search_result<T, E>(&self, t: Ticket, res: Result<Vec<T>, E>, err_toast: impl FnOnce(&E) -> String) -> Option<Shown<T>>;
}
```

`on_search_result` con error: `Shown { items: vec![], mode: Results, toast: Some(err_toast(&e)), .. }`.
El ticket se incrementa al empezar una carga (no al agendar el debounce), igual que hoy.

## Restricciones

- Textos sin cambios («Busca una emisora o añade una URL», «Busca un podcast para suscribirte»,
  «Sin resultados»); la traducción (`tr`) sigue en la vista.
- `cargo test --workspace` y clippy sin avisos nuevos.
- Flujo: tareas en sesión nueva con Haiku/Sonnet; al fusionar, borrar `target/` del worktree.
