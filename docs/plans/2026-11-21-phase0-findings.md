# atemusic Fase 0 — Hallazgos y veredicto

Fecha: 2026-11-21. Canción de prueba: adam-id 299116865 (storefront `es`, 3:38, 22 segmentos).
Resultado: **la canción suena completa, sin cortes, hasta el final** con el CDM Widevine oficial cargado por FFI y salida PipeWire.

## Veredicto: **SEGUIR**

El criterio de abandono (§6) era reproducir una canción completa con el CDM oficial por FFI, y se cumple: licencia concedida, descifrado, decodificación AAC-LC y salida. No hizo falta VMP, provisioning ni nada fuera del CDM instalado.

Reserva: **el RSS medido (≈ 99 MiB) supera el objetivo de 80 MB**; la CPU (≈ 1,5 %) sí cumple. Es un punto de partida sin optimizar y con el CDM cargado; se investiga en la Fase 1 (ver «Medición»), no cambia el veredicto.

## Endpoints y formatos reales frente a las hipótesis

| Aspecto | Hipótesis | Realidad |
|---|---|---|
| Token de desarrollador | JWT extraído del JS de music.apple.com | Confirmado; el catálogo responde 200 solo con él. |
| Token de usuario | cabecera `Media-User-Token` | `/v1/me/storefront` lo acepta. Para `webPlayback` se envía además `x-apple-music-user-token`, `x-apple-renewal: true` y la cookie `media-user-token` (no se aisló cuál es imprescindible; se dejan las tres). Un token inválido da `failureType 2002` («Your session has ended») → ahora `UserTokenInvalid`. |
| webPlayback | POST `…/MZPlay.woa/wa/webPlayback`, `{salableAdamId}` | Confirmado (se añade `language`). Devuelve `songList[0]` con `assets[]` por flavor (`30:cbcp256`, `34:cbcp64`, `28:ctrp256`, `32:ctrp64`, `37:ibhp256`, `38:ibhp64`), `hls-key-cert-url` (FairPlay), **`widevine-cert-url`**, `hls-key-server-url`. `duration` está en `assets[].metadata.duration`, no en `songList[0]`. |
| Flavor | `28:ctrp256` (AAC-LC 256) | Existe. «ctrp» = CTR (`cenc`), «cbcp» = CBC. |
| HLS | master → variante `mp4a.40.2` | La URL del flavor ya es una **media playlist** (no master): `EXT-X-MAP` con byterange (init de 1006 B) y segmentos byterange sobre un único `.mp4`. |
| `EXT-X-KEY` | `KEYFORMAT` de Widevine con PSSH | **No hay KEYFORMAT**: `METHOD=ISO-23001-7,URI="data:;base64,<16 bytes>"`, que es solo el key id. El init data para el CDM se construye como `WidevineCencHeader` (`08 01 12 10 <kid>`). |
| Licencia | POST `acquireWebPlaybackLicense` con `uri` = URI de la clave | Confirmado: el reto de 1704 B se aceptó y devolvió licencia de 797 B. |
| Service certificate | `hls-key-cert-url` | **Incorrecto**: ese es de FairPlay. El de Widevine es `widevine-cert-url` (705 B binarios, petición autenticada). |

## CDM

- Versión 4.10.3112.0 (Chrome en `/opt/google/chrome/WidevineCdm/_platform_specific/linux_x64/libwidevinecdm.so`).
- Interfaz usada: **10** (única que ofrece el manifest). Cumple la decisión del §10: v1 soporta solo la 10.
- Esquema de cifrado real: **`cenc`** (AES-CTR, sin patrón), 44100 Hz, 2 canales, `default_kid` presente.
- Service certificate: **sí se usa** (el de `widevine-cert-url`). Provisioning: no fue necesario en esta máquina.
- Sin VMP ni revocación observados.

## Medición (`pidstat -r -u -p … 5`, ~3 min de reproducción)

- RSS: 99 916 kB al inicio → **máximo 101 324 kB (≈ 99 MiB)**; crece ~1,4 MB en 3 min (sin fuga evidente, pero a vigilar en la medición de 1 h de la Fase 1).
- CPU media: **≈ 1,45 %** (rango 1,0–1,8 %). Cumple < 2 %.
- RSS > 80 MB: probable contribución grande del CDM cargado y de las dependencias TLS; falta desglosarlo (`/proc/<pid>/smaps_rollup`, medir sin CDM). Es la acción pendiente nº 1.

## Problemas encontrados

1. El `media-user-token` inicial era inválido (403 `Invalid authentication`, código 40300 en `/v1/me/storefront`); se obtuvo uno válido y todo siguió. Para ello se añadieron sondas de diagnóstico en el CLI (`probe_*`).
2. `EXT-X-KEY` sin `KEYFORMAT` y solo con key id (parser y test actualizados).
3. Certificado de Widevine tomado de la clave equivocada del JSON de webPlayback (parser y fixture actualizados).
4. `PlaybackInfo.duration_ms` queda en `None` (leer de `assets[].metadata.duration` en la Fase 2).
5. Un fragmento del token del usuario se pegó por error en el chat durante la depuración; la política de no imprimirlo se respeta en el código, pero conviene invalidar esa sesión.

## Pendiente para la Fase 1

- Reducir RSS por debajo de 80 MB o revisar el objetivo con datos.
- Medición de 1 h, seek, gapless, precarga y cola.
- Leer la duración desde el metadata del asset; decidir qué cabeceras de `webPlayback` son imprescindibles.
- Quitar las sondas de diagnóstico del CLI cuando ya no se necesiten.
