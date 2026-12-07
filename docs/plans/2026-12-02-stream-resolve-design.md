# Módulo `resolve_stream` — diseño

Fecha: 2026-12-02. Origen: revisión `improve-codebase-architecture`, candidato 4 («Single
stream-resolution module»). Vocabulario: **módulo**, **interfaz**, **profundidad**, **seam**,
**adaptador**, **apalancamiento**, **localidad**. Dominio en `GLOSSARY.md`.

> Nota de proceso: las decisiones de este diseño las tomó el orquestador con sus recomendaciones
> por defecto mientras el usuario estaba ausente («continúa hasta acabar»). Son revisables.

## Problema

«Seguir redirecciones y listas hasta llegar al stream» está escrito dos veces:
`radio/src/service.rs::add_by_url` (async, comprueba la URL al dar de alta una emisora) y
`http-source/src/live.rs::connect` (síncrono con `rt.block_on`, abre el stream al reproducir). El
comentario de `add_by_url` dice «con las mismas reglas que la reproducción», pero la igualdad la
mantienen dos bucles copiados con solo los helpers puros (`classify`, `first_stream`) compartidos, y
ya difieren: el límite de tamaño de la lista (`connect` falla con «lista demasiado grande»;
`add_by_url` trunca con `read_up_to`), los estados HTTP y el vocabulario de errores (`SourceError`
frente a `RadioError`). Un arreglo hay que hacerlo dos veces.

## Objetivos / no-objetivos

- **Objetivo:** un módulo que resuelva «URL escrita → respuesta de stream concreta» (siguiendo
  redirecciones y listas con los límites existentes), usado por el alta por URL y por la conexión de
  reproducción; cada llamador conserva su propio mapeo de errores.
- **No-objetivos:** cambiar cómo se prueba el audio (sondeo de symphonia en `open`, sondeo de 4 KiB
  en `add_by_url`), el reintento/reconexión de `live.rs`, o los textos de error visibles.
- **Comportamiento observable idéntico**, con una única excepción deliberada: una lista de más de
  `MAX_LIST_BYTES` en el alta por URL pasa a rechazarse (hoy se trunca), igual que en reproducción,
  porque el propósito documentado de `add_by_url` es aplicar las reglas de reproducción.

## Decisiones

1. **Ubicación:** `crates/http-source/src/resolve.rs` (pub); `radio` ya depende de `http-source`.
2. **Interfaz async:** `connect` la invoca con `ctx.rt.block_on(...)`. La lectura de listas pasa a ser
   asíncrona y única (se retira `read_list` síncrono de `live.rs`).
3. **Errores:** `ResolveError` neutro (`Http(reqwest::Error)`, `Status(u16)`, `Unsupported`,
   `TooManyHops`, `ListTooBig`, `EmptyList`); cada llamador lo traduce a `SourceError` / `RadioError`
   con la tabla actual.
4. **El resultado es la respuesta viva** (`Resolved`), para que `connect` siga leyendo el stream y
   `add_by_url` lo sondee y lo suelte.
5. **Tests:** nuevos tests de `resolve` contra el servidor HTTP local de `http-source/tests/support`;
   los tests existentes de `live_source` y de `radio/tests/service.rs` siguen como regresión.

## Interfaz objetivo (esbozo; lo concreta el plan)

```rust
// crates/http-source/src/resolve.rs
pub struct Resolved { pub response: reqwest::Response, pub content_type: Option<String>, pub final_url: String, pub kind: StreamKind /* Audio | Other */ }
#[derive(Debug)] pub enum ResolveError { Http(reqwest::Error), Status(u16), Unsupported, TooManyHops, ListTooBig, EmptyList }
pub async fn resolve_stream(http: &reqwest::Client, url: &str) -> Result<Resolved, ResolveError>;
```

Reglas (idénticas a `connect` actual): cabecera `Icy-MetaData: 1`; estado no exitoso →
`Status(code)`; `classify(final_url, content_type)`: `Unsupported` → `Unsupported`; `Playlist` →
lee el cuerpo con tope `MAX_LIST_BYTES` (`ListTooBig` si se excede), `first_stream` (`EmptyList` si
no hay), como máximo `MAX_LIST_HOPS` saltos (`TooManyHops`); `Audio` y `Other` → devuelve `Resolved`.

Mapeo en los llamadores (conserva el actual): `connect` — `Status(c)`: 408/429 y 5xx → `Network("HTTP c")`,
otro 4xx → `Unavailable("HTTP c")`; `Unsupported` → `Format(UNSUPPORTED)`; `TooManyHops` →
`Format("demasiados saltos de lista")`; `ListTooBig` → `Format("lista demasiado grande")`; `EmptyList` →
`Format("lista sin streams")`; `Http(e)` → `Network(e.to_string())`. `add_by_url` — `Status(c)` →
`Status(c)`; `Unsupported` y `TooManyHops` y `ListTooBig` → `Unsupported`; `EmptyList` → `NotAudio`;
`Http(e)` → `RadioError::from(e)` (Offline/Http); `Audio` → sondeo y códec; `Other` genérico → sin
códec; `Other` no genérico → `NotAudio`.

## Restricciones

- `cargo test --workspace` y clippy sin avisos nuevos.
- No cambiar `MAX_LIST_HOPS`/`MAX_LIST_BYTES`/`classify`/`first_stream`.
- Flujo: tareas en sesión nueva con Haiku/Sonnet; al fusionar, borrar `target/` del worktree.
