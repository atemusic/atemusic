# atemusic Fase 1 — Diseño del motor de reproducción

Fecha: 2026-11-21 · Estado: **aprobado por el usuario**
Base: `2026-11-21-atemusic-design.md` (§5.3, §5.4 y §6) y `2026-11-21-phase0-findings.md`.

## Intención
Convertir la tubería del spike en un **motor de reproducción completo, sin interfaz**. Debe reproducir una cola con siguiente/anterior, pausa, seek, volumen y gapless con precarga, aguantar 1 h sin fugas ni cortes, y exponer una API de comandos y eventos estable sobre la que se construirán la interfaz (Fase 3) y MPRIS (Fase 4).

## Objetivos
- **Cola:** cargar, añadir, "reproducir a continuación", quitar y mover; siguiente y anterior (anterior reinicia la canción si van más de 3 s).
- **Pausa/reanudar real** (el stream de PipeWire se detiene), seek con precisión de muestra y volumen.
- **Gapless:** recorte del retardo y del relleno del codificador según `edts/elst` del init, y precarga de la siguiente pista unos 20 s antes del final.
- **CDM:** varias sesiones simultáneas, una por pista, que se cierran al liberar la pista. Las promesas se emparejan por id y las renovaciones de licencia se gestionan.
- **Salida:** ring buffer sin bloqueos, `flush`, pausa y detección de atasco (si PipeWire deja de consumir, error en ≤ 2 s; nunca se cuelga).
- **Robustez:** fallos de red con reintentos y luego error más salto a la siguiente pista; el motor nunca se bloquea.
- **RAM:** desglosar los ~99 MiB y aplicar las reducciones baratas. Si el CDM por sí solo impide bajar de 80 MB, se lleva el dato al usuario para revisar el objetivo; no se fuerza.
- **Validación sin interfaz:** `atemusic-spike queue <ids…>` interactivo y `--measure` para 1 h.
- **Menores:** duración desde `assets[].metadata.duration` y claves por segmento en HLS.

## No-objetivos
- Interfaz gráfica, MPRIS, caché SQLite y login por navegador (fases 2–4).
- Caché de audio en disco, crossfade y ecualizador.

## Enfoque elegido
- `player` define dos traits para no depender de la red ni del hardware en los tests:
  - `TrackSource`: preparar pista, pedir segmento ya descifrado y liberar.
  - `AudioSink`: la salida de audio.
- Un crate nuevo, `apple-source`, implementa `TrackSource` con `am-api` + `widevine`.
- `player::Engine` corre en su propio hilo, recibe `Command` y emite `Event` por canales.

Descartado:
- Interfaz ya en esta fase: la API del motor tiene que estar estable antes.
- Precargar solo la licencia: no da gapless real.

## Decisiones del diseñador (revisables)
- Precarga a 20 s del final; reintentos de red 3× con backoff de 0,5 s, 1 s y 2 s.
- Umbral de "anterior reinicia la canción": 3 s.
- Atasco de la salida: 2 s sin consumo.
- Eventos de posición cada 500 ms.
- Ring buffer de unos 500 ms (crate `ringbuf`).
- Runtime tokio limitado a 2 hilos de trabajo.
