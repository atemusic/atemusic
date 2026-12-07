# Tarea 5: informe

Estado: DONE

## Hecho
- `crates/radio/src/search.rs`: `parse_search` (descarta `hls == 1` y codecs fuera de MP3/AAC/AAC+; `url_resolved` o `url`; vacíos → `None`; bitrate 0 → `None`).
- `crates/radio/src/service.rs`: `RadioError`, `Radio` (`new`, `with_base`, `store`, `search`, `set_favorite`, `add_by_url`, `clicked`).
- `add_by_url`: GET de comprobación; lista → `first_stream` (máx. `MAX_LIST_HOPS`, cuerpo ≤ 64 KiB); audio → lee ≤ 4 KiB y suelta la conexión; HLS/Ogg/Opus → `Unsupported`; resto → `NotAudio`; HTTP no OK → `Status`.
- Criterio único de «qué es audio»: nueva `http_source::playlist::{classify, StreamKind, MAX_LIST_HOPS, MAX_LIST_BYTES}`; `live.rs::connect` la usa también (mismo orden: audio manda sobre extensión → HLS → lista → Ogg). Sin cambio de comportamiento en reproducción.
- `clicked`: `Handle::try_current` + `spawn`; solo si la emisora está en el almacén con origen `RadioBrowser`.
- Tests: `tests/search.rs`, `tests/service.rs`, `tests/support/mod.rs` (copia del de podcasts + `Route::Typed` con Content-Type), fixture `tests/fixtures/search.json` (4 entradas reales de «nectarine» recortadas + una HLS inventada), y `classify` en `http-source/tests/playlist.rs`.

## Verificación
- `cargo test -p radio -p http-source`: OK.
- `cargo clippy -p radio --tests`: sin avisos en radio; hay 1 aviso preexistente en `crates/player/src/decode.rs:94` (`map_or`).
- `cargo test --workspace`: sin fallos.

## Dudas
- Una URL sin `Content-Type` se rechaza como `NotAudio` en `add_by_url`, mientras que la reproducción (`connect`) la intenta abrir (`Other`). Es lo que pide el brief («no `audio/*` → NotAudio»); servidores Shoutcast v1 sin cabecera no se podrán dar de alta.
- El fixture HLS (`Ejemplo HLS`) es sintético; el resto son datos reales.
- La red de test solo cubre el camino de rechazo por Ogg/HLS/HTML; la comprobación de «no descargar el stream entero» se apoya en leer ≤ 4 KiB (no hay test de ello).

## Fix ronda 1
- `add_by_url` acepta `StreamKind::Other` sin `Content-Type` o con tipo genérico (`application/octet-stream`, `binary/octet-stream`); se guarda con `codec: None` y decide la reproducción. Un tipo concreto que no es audio (`text/*`, `application/json`) sigue siendo `NotAudio`.
- Test nuevo `add_by_url_accepts_missing_content_type` (sin tipo, `octet-stream` aceptados; `application/json` rechazado).
- Test nuevo `add_by_url_reads_little`: servidor de 10 MiB con contador de bytes escritos; debe enviar < 64 KiB antes del corte. El servidor escribe 1 KiB cada 2 ms: sin ese ritmo los búferes del kernel absorbían ~390 KiB y el contador no medía lo que lee el cliente.
- Verificación: `cargo test -p radio` OK (5 ejecuciones seguidas de `reads_little` OK); clippy sin avisos en radio (queda el de `player` preexistente).
