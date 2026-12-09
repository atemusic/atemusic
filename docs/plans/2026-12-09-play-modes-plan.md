# Modos de reproducción — plan

> Ejecutar con superpowers:executing-plans, una tarea por sesión (T1 → T2 → T3, en ese orden).

**Goal:** aleatorio y repetir (off/lista/canción) persistentes, en motor, MPRIS y UI, como Apple Music.
**Spec:** `docs/plans/2026-12-09-play-modes-design.md` (léelo entero).
**Tech:** crates `player` (motor), `mpris`, `app` (relm4/GTK4), `i18n`.

## Global Constraints
- Los modos viven en el motor; la UI y MPRIS solo envían órdenes y reflejan eventos.
- Cambiar de modo nunca corta ni reinicia la pista que suena.
- Desactivar aleatorio restaura el orden original (por `qid`) incluyendo altas/bajas posteriores.
- El mezclado usa un generador con semilla inyectable (tests deterministas).
- Respetar gapless: la precarga de la pista siguiente (`worker.rs` usa `queue.next_after` en varios sitios) debe obedecer al modo.
- Textos nuevos en los 6 idiomas (de, en, es, fr, pt, ru) y respetar `crates/app/tests/i18n_ids.rs`.
- Sin tooltips en botones de acción de cabecera, pero la barra del reproductor sigue su convención actual.
- Clippy: no introducir avisos nuevos (los de `desktop_install.rs`, `runtime.rs`, `views/actions.rs`, `views/search.rs`, `player`, `widevine`, `podcasts` son previos).
- Rama por tarea (`feat/modes-engine`, `feat/modes-mpris`, `feat/modes-ui`), commits en español con `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`; no fusionar; borrar `target/` del worktree al acabar.

## Review Focus
- Shuffle activado con cola vacía o de una pista; desactivado sin haberlo activado.
- `Remove` de la pista actual y `Move` con aleatorio activo; `Enqueue`/`PlayNext` con aleatorio activo y luego desactivarlo.
- Repetir-uno con `Next`/`Previous`; repetir-todos al llegar al final (con y sin aleatorio: se vuelve a mezclar); `EndOfQueue` solo con repetir off.
- Gapless: la pista precargada coincide con la que realmente suena tras cambiar de modo a mitad de pista.
- Pista en directo (`live`) con repetir-uno: no se repite (no tiene fin).

### Task 1: Motor
**Files:** Modify `crates/player/src/engine/{mod,queue,worker}.rs` (y `lib.rs` si exporta tipos); tests en esos módulos o `crates/player/tests/`.
**Produces:**
- `pub enum RepeatMode { Off, All, One }` (Debug, Clone, Copy, PartialEq, Eq, Default=Off), exportado desde `player`.
- `Command::SetShuffle(bool)`, `Command::SetRepeat(RepeatMode)`.
- `Event::Shuffle(bool)`, `Event::Repeat(RepeatMode)` (se emiten también al aplicarse un cambio ya igual, sin efectos secundarios, y tras cualquier cambio que la UI deba ver; `QueueChanged` tras reordenar).
- `EngineSnapshot { shuffle: bool, repeat: RepeatMode }` con Default `false`/`Off`.
- `Queue`: método para guardar el orden original por qid, mezclar la cola tras una posición con un RNG inyectable y restaurar el orden original; las altas/bajas posteriores se reflejan en ambos órdenes.
- [ ] Tests primero, y que fallen: orden restaurado al desactivar; actual intacta al activar; `Load` con aleatorio activo mezcla el resto; `Next`/`Previous`/fin de cola con `One`/`All`/`Off`; precarga gapless respeta el modo; `live` no se repite.
- [ ] Implementar en `queue.rs` y `worker.rs` (cambiar `next_after` por una función que dependa del modo), `mod.rs` (tipos, comandos, eventos, snapshot).
- [ ] `cargo test -p player` y clippy sin avisos nuevos. Si te atascas con el worker (1200 líneas, gapless), pide consejo a un agente superior (Opus).

### Task 2: MPRIS
**Depende de:** T1 (rama `feat/modes-engine` fusionada en master antes de empezar).
**Files:** Modify `crates/mpris/src/{server,map}.rs`.
- [ ] Tests primero: mapas `RepeatMode ↔ "None"/"Playlist"/"Track"`; `LoopStatus` y `Shuffle` leen del snapshot y escriben `Command::SetRepeat/SetShuffle`; `PropertiesChanged` al llegar `Event::Shuffle/Repeat`.
- [ ] Implementar y `cargo test -p mpris`.

### Task 3: App (persistencia, barra, cabecera)
**Depende de:** T1 y T2 fusionadas.
**Files:** `crates/app/src/vm/player.rs` (campos `shuffle`, `repeat` y funciones puras: `next_repeat(RepeatMode)->RepeatMode`, comandos), `views/player_bar.rs` (botón aleatorio = interruptor con acento suave; botón repetir con iconos `media-playlist-repeat-symbolic` / `media-playlist-repeat-song-symbolic`, acento si no es Off), `views/detail.rs` (Aleatorio activo: envía `SetShuffle(true)` y luego `Load` con `start` aleatorio; sensible como Reproducir), nuevo `crates/app/src/modes_store.rs` (carga/guarda aleatorio y repetir en un fichero de datos, atómico, mismo patrón que `volume_store.rs`, escritura fuera del hilo GTK) y su restauración en `runtime.rs` al arrancar (enviar `SetShuffle`/`SetRepeat` guardados). Textos de tooltip/accesibilidad de la barra en 6 idiomas.
- [ ] Tests primero: ciclo `Off→All→One→Off`; round-trip del fichero y valores ilegibles → defecto; el botón de cabecera genera la secuencia de comandos esperada (función pura).
- [ ] Implementar; `cargo test --workspace`; comprobación visual con Broadway de la barra (el reproductor no necesita login para mostrar los controles si se puede; si no, adjuntar lo que se pueda ver).
