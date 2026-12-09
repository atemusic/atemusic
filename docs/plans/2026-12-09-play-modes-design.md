# Modos de reproducción: aleatorio y repetir — diseño

## Intención
Que atemusic se comporte como Apple Music: aleatorio (interruptor) y repetir (cicla desactivado → repetir lista → repetir canción), como **modos persistentes del reproductor**. El botón «Aleatorio» de la cabecera de detalle (hoy desactivado) pasa a funcionar.

## Estado actual (leído del código)
- Motor: `crates/player/src/engine/{mod,queue,worker}.rs`. `Command` no tiene modos; `Queue` guarda entradas con `qid` estable y `next_after(qid)`; `EngineSnapshot` y `Event` tampoco los tienen.
- MPRIS (`crates/mpris/src/server.rs`): `LoopStatus` devuelve siempre `"None"`, `Shuffle` siempre `false`.
- UI: la barra del reproductor (`views/player_bar.rs`) no tiene esos controles; la cabecera (`views/detail.rs`) tiene el botón Aleatorio desactivado.

## Objetivos
- Aleatorio: al activarlo, la pista actual sigue sonando y el **resto de la cola se reordena al azar**; al desactivarlo, la cola vuelve al orden original (el que tenía al cargarse, más lo añadido después).
- Repetir: `Off → All → One → Off`. All: al terminar la cola vuelve a empezar (con aleatorio, se vuelve a mezclar). One: la pista se repite; «Siguiente» y «Anterior» siguen saltando de pista y mantienen el modo.
- Botón «Aleatorio» de la cabecera: carga la lista, empieza por una pista al azar y activa el modo aleatorio (igual que Apple Music).
- Barra del reproductor: botón de aleatorio (interruptor, acento suave si activo) y botón de repetir (icono cambia entre repetir y repetir-una, acento si activo), con tooltip/leyenda según la convención de la barra actual.
- MPRIS: `LoopStatus` (`None`/`Playlist`/`Track`) y `Shuffle` con lectura, escritura y `PropertiesChanged`.
- Funcionamiento sin saltos con gapless: la pista precargada debe respetar el modo (repetir-una precarga la misma; aleatorio, la siguiente de la cola ya mezclada).

## No objetivos
- Aleatorio «inteligente» (evitar mismo artista seguido), historial de reproducidas, atajos de teclado nuevos, entradas en el menú de la bandeja.

## Anti-objetivos
- Perder la cola original: desactivar aleatorio debe devolver el orden anterior, no uno arbitrario.
- Que cambiar de modo corte o reinicie la pista que suena.

## Approaches
1. **Reordenar la cola físicamente** (elegida): al activar, se guarda el orden original (por `qid`) y se permutan las pistas posteriores a la actual; se emite `QueueChanged`, así la UI muestra lo que de verdad va a sonar, como Apple Music («A continuación»). Al desactivar se restaura el orden original con las altas/bajas posteriores aplicadas. Cabe en la estructura actual (`qid` estables).
2. Mantener la cola intacta y una permutación de reproducción aparte: no toca la cola visible, pero la lista «a continuación» mentiría y `Move`/`Remove`/`Enqueue` tendrían que mantener dos órdenes. Descartada.
3. Mezclar solo en la capa de app enviando `Load` con la lista mezclada: sin modo persistente ni MPRIS, y repetir no sería del motor. Descartada.

## Decisiones mías (a corregir)
- Los modos viven en el motor: `Command::{SetShuffle(bool), SetRepeat(RepeatMode)}`, `Event::{Shuffle(bool), Repeat(RepeatMode)}`, y campos en `EngineSnapshot`. `RepeatMode::{Off, All, One}`.
- Alta mientras suena en aleatorio: `Enqueue` añade al final de la cola mezclada y al final del orden original; `PlayNext` inserta tras la actual en ambas. `Remove`/`Move` actúan sobre la cola visible; el orden original se mantiene por `qid`.
- Repetir-todos con aleatorio: al dar la vuelta se vuelve a mezclar.
- **Persistencia (decidida por el usuario: «igual que Apple Music»):** aleatorio y repetir se guardan entre ejecuciones (fichero de texto en el directorio de datos, mismo patrón que `volume_store`, escritura fuera del hilo GTK) y se restauran al arrancar.
- Con aleatorio activo, **cualquier `Load`/`LoadAt` nuevo** deja la pista de `start` como actual y mezcla el resto (como Apple Music al reproducir un álbum con aleatorio puesto).
- Iconos de la barra: `media-playlist-shuffle-symbolic`, `media-playlist-repeat-symbolic`, `media-playlist-repeat-song-symbolic` (del tema; comprobar que existen).
- El mezclado usa un generador con semilla inyectable para poder probarlo de forma determinista.

## Verificación
Pruebas unitarias del motor (orden restaurado, current intacta, repetir-uno/todos, `next_after` con modos, eventos), de MPRIS (propiedades y señales) y del modelo de la barra; prueba manual con música real para gapless y el botón de la cabecera.
