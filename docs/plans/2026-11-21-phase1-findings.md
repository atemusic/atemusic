# atemusic Fase 1 — Hallazgos

Fecha: 2026-11-21. Herramienta: `atemusic-spike queue` (release). Prueba real con cuenta del usuario, salida PipeWire.

## Resumen

- El motor (`player::Engine` + `AppleSource` + `PipeWireOutput`) reproduce una cola real de Apple Music desde el CLI interactivo.
- **RSS reproduciendo: máximo 101,1 MiB; CPU media 1,07 %.** La CPU cumple (< 2 %). El RSS **no** cumple 80 MB y, con el CDM dentro del proceso, **no puede cumplirlo** (ver «RAM»).
- Medición de **10 min, no de 1 h**: el usuario decidió acortarla. Cubre la tendencia, no un fallo muy lento.

## Comprobaciones manuales (Step 3)

| Comprobación | Resultado |
|---|---|
| Cola real, pista tras pista (`[3/70]` alcanzado en la medición) | OK |
| Pausa/reanudar, siguiente/anterior, seek ±10 s, volumen | OK (el usuario confirma «los controles funcionan») |
| Gapless entre pistas de un mismo álbum | OK: el usuario confirma de oído que fue limpio, sin silencio ni clic |
| Restauración de la terminal al salir (`q`, Ctrl+C) | La medición terminó y devolvió la terminal con normalidad; no se probó un pánico a propósito |
| Cola desde playlist (`--playlist`, `--album`) | Añadido a petición del usuario; se usó una playlist de 70 pistas |

## Medición de 10 min (`--measure 600`, playlist de 70 pistas)

- RSS máximo **103 504 kB (101,1 MiB)**, pico transitorio a los ~490 s; final 102 804 kB. PSS 96,9 MiB.
- CPU media **1,07 %** (muestras de 0,6 a 1,1 %).
- Tendencia (`measure.csv`, 60 muestras): 101 088 kB a los 20 s → 102 804 kB al final. Crece ~1,1 MB en los primeros 5 min y queda **plano** de 310 s a 600 s (102,4–102,8 MB, salvo el pico de ~1 MB). Es coherente con una meseta, no con una fuga; un crecimiento de unos pocos kB/min no se descarta con solo 10 min.
- Nota: `measure.csv` se **añade** entre ejecuciones; las primeras filas pueden mezclar una prueba corta anterior.

## Desglose de la RAM

Reposo, release, sin reproducir, token falso (no toca el catálogo):

| Configuración | RSS | Cambio |
|---|---|---|
| `--no-cdm` (tokio con 2 hilos, reqwest/rustls, PipeWire abierto) | 11,5 MiB | base |
| CDM cargado, sin sesión | 87,5 MiB | **+76 MiB por el CDM** |
| + `MALLOC_ARENA_MAX=2` | 87,0 MiB | −0,5 MiB (ruido) → **descartado** |
| + `malloc_trim(0)` tras iniciar el CDM | 85,5 MiB | −1,4 MiB (1,6 %) → **descartado** |

Reproduciendo (pico 101,1 MiB):

- 58,4 MB en **un único mapeo anónimo** (el heap del hilo del CDM; en reposo eran 55,5 MB).
- 13,9 MB de datos de solo lectura de `libwidevinecdm.so` + 6,9 MB de su código (en reposo, 2 MB de código: al descifrar se tocan más páginas).
- 4,3 MB de código del binario, 1,6 MB de libc, resto pequeño (buffers de segmentos, ring de audio, decodificador, TLS: ~7 MB anónimos extra).
- Reproducir añade ≈ **+13 MiB** sobre el reposo con CDM.

Reducciones aplicadas: **ninguna**. `MALLOC_ARENA_MAX` y `malloc_trim` no producen efecto relevante porque la memoria grande es memoria **viva** del CDM, no fragmentación de nuestro asignador. No se tocaron features de reqwest/rustls: la base sin CDM es 11,5 MiB, y el binario completo sin CDM no deja margen apreciable.

## Recomendación sobre el objetivo de 80 MB

**Revisar el objetivo.** *(Decisión del usuario, 2026-11-21: adoptados los puntos 1 y 2 de abajo como objetivos vigentes.)* Con el CDM en el proceso, el suelo medido es 87,5 MiB en reposo y ~101 MiB reproduciendo; los ~76 MiB del CDM (55 MB de su heap) no se pueden reducir desde nuestro código. La parte propia de atemusic cuesta ~11,5 MiB base y ~25 MiB reproduciendo.

Propuesta con datos:
1. Objetivo del **proceso completo con CDM, reproduciendo: ≤ 110 MiB RSS** (hoy 101,1, y la interfaz de la Fase 3 sumará). CPU **< 2 %** se mantiene (1,07 %).
2. Presupuesto aparte para **nuestro código sin CDM: ≤ 30 MiB**, medible con `--no-cdm`.
3. Palanca real si se quiere bajar más: sacar el CDM a un **proceso auxiliar** que se cierre tras unos minutos en pausa. El CDM solo admite una inicialización por proceso, así que cerrarlo y volver a abrirlo exige proceso nuevo. Es trabajo de arquitectura, no una optimización barata; se deja a decisión del usuario.

## Problemas encontrados

1. Con el CDM, el pico de CPU de arranque (~0,7 s) infla la media de ejecuciones cortas (6–7 % en 12 s); en reproducción estable la media es 1,07 %.
2. El CLI dibujaba la línea de estado aunque no hubiera terminal; corregido (`259eaf7`).
3. `--measure` no distingue segundos de arranque de segundos de reproducción; el CSV incluye ambos.
4. Queda una medición más larga (1 h) si se quiere descartar una fuga lenta.

## Pendiente de verificar tras las correcciones

Las correcciones de la revisión de código se probaron con fakes y con el CDM/PipeWire locales, pero no con la cuenta de Apple Music del usuario. Comprobar a mano con `atemusic-spike queue` (release):

1. **Claves por segmento**: reproducir una pista cuya playlist rote la clave (varios `EXT-X-KEY`). El key id ahora sale del `EXT-X-KEY` de cada segmento (con `default_kid` del `tenc` como respaldo); confirmar que no hay `NoKey` ni silencios al cruzar la rotación.
2. **Renovación de licencia**: dejar sonar una pista larga (o pausar y reanudar tras un rato) y comprobar que la renovación ocurre una vez y sin sesiones colgadas.
3. **Seek** en una pista larga (p. ej. 2/3 de la duración): la posición mostrada y el audio deben coincidir (ahora se ajusta con el `tfdt` del fragmento).
4. **Gapless con edición de cola**: durante los últimos segundos de una pista, insertar con `PlayNext`/mover; la pista siguiente debe ser la insertada. Con `Next` en esa ventana no debe haber espera de preparación.
5. **Salida atascada**: al final de la cola, con la salida bloqueada (p. ej. suspender el sink en PipeWire), el motor debe pausar con un error de salida en ~2 s en vez de colgarse.
6. **Salida del CLI**: `q` y Ctrl+C esperan al motor y a los `release` (sin sesiones del CDM abiertas); comprobar que no tarda más de unos segundos.
7. **Búfer de PipeWire**: oír que no hay cortes ni clics con `buffer.requested()` aplicado en el callback.
