# atemusic — Diseño

Fecha: 2026-11-21 · Estado: borrador para aprobación

## 1. Intención

Sustituir **Cider** (cliente de Apple Music basado en Electron) por un reproductor **nativo para Ubuntu escrito en Rust**, sin Electron ni ningún navegador embebido, con el menor consumo posible de RAM y CPU, también durante la reproducción.

Uso real que debe cubrir (palabras del usuario): escuchar, buscar, crear playlists y añadir playlists a la colección, no solo de la propia biblioteca sino de todo el catálogo.

## 2. Objetivos, no-objetivos y anti-objetivos

### Objetivos (v1)
- Reproducción: play/pausa, siguiente/anterior, seek con barra de progreso, volumen, cola visible y editable.
- Búsqueda en el **catálogo completo**: canciones, álbumes, artistas y playlists.
- Biblioteca: ver playlists, álbumes y canciones guardadas; **añadir a la biblioteca** cualquier playlist o álbum del catálogo.
- Playlists propias: crear y añadir canciones.
- Integración con el escritorio: MPRIS (controles de GNOME y teclas multimedia).
- Caché local para que el arranque y la navegación sean instantáneos.
- Calidad: AAC-LC 256 kbps, la misma que Cider.

### Objetivos medibles
- RSS del proceso completo (con el CDM) **≤ 110 MiB** reproduciendo, y **≤ 30 MiB** para nuestro código sin el CDM (medible con `--no-cdm`); CPU media **< 2 %** reproduciendo. *(Revisado el 2026-11-21 por decisión del usuario: el objetivo original de < 80 MB era inalcanzable porque el CDM de Widevine ocupa ≈ 76 MiB por sí solo; ver `2026-11-21-phase1-findings.md`.)*
- Arranque hasta una interfaz usable en < 1 s con la caché caliente.

### No-objetivos (v1)
- Lossless/ALAC y Dolby Atmos.
- Letras, radio, "Para ti" y recomendaciones.
- Plataformas distintas de Linux (Ubuntu como objetivo principal).

### Anti-objetivos (aunque funcione, sería un fracaso)
- Embeber Chromium, Electron, CEF o cualquier webview para reproducir.
- Romper o eludir FairPlay. Se usa el CDM Widevine oficial de Google, igual que un navegador.
- Redistribuir `libwidevinecdm.so` con la app.
- Consumir del orden de Cider (cientos de MB).

## 3. Restricciones

- **Todo el código propio en Rust.** La única pieza no-Rust inevitable es `libwidevinecdm.so`, un binario cerrado de Google que se carga dinámicamente. También se aceptan las bibliotecas de sistema necesarias para la interfaz y el audio: GTK4, libadwaita y PipeWire.
- **Sin cuenta de desarrollador de Apple de momento.** El developer token se obtiene de la web de Apple Music (opción B). Esto va contra los términos de Apple y puede romperse en cualquier momento; es una decisión provisional y consciente del usuario. Se sustituirá por un token propio firmado con clave de desarrollador (opción A) cuando el usuario tenga cuenta. **Ese cambio debe limitarse a una sola pieza aislada.**
- Uso personal.

## 4. Enfoques considerados

| Enfoque | Resumen | Decisión |
|---|---|---|
| **1. Tubería propia en Rust** | HTTP/HLS propio → parseo fMP4 → descifrado con CDM Widevine → decodificación AAC (symphonia) → PipeWire | **Elegido por el usuario.** Menor consumo, mínimas dependencias, control total (gapless). Coste: más código propio, asumible porque el HLS de audio de Apple es un único flujo AAC-LC por canción. |
| 2. GStreamer + descifrador Rust | hlsdemux/qtdemux de GStreamer con un elemento descifrador propio | Descartado: dependencia grande (unos 20–30 MB más de RAM) e integración con los eventos de protección de GStreamer frágil y poco documentada. |
| 3. MusicKit JS en un webview | Embeber WebKitGTK y usar el reproductor web | Descartado: WebKitGTK no soporta Widevine; la otra opción es Chromium, que es un anti-objetivo. |
| Motor Go `musickit-sdk-linux` vía FFI (propuesta inicial) | Reutilizar un motor no oficial con FairPlay | Descartado: el usuario no necesita lossless, quiere todo en Rust y la vía FairPlay implica riesgo legal y de bloqueo de cuenta. |

## 5. Arquitectura

```
┌──────────────────────── atemusic (un solo proceso) ────────────────────────┐
│  ui        GTK4 + libadwaita + Relm4 (hilo principal)                       │
│  mpris     servidor D-Bus MPRIS2                                            │
│  ─────────────────────────── mensajes / canales ──────────────────────────  │
│  library   casos de uso: buscar, biblioteca, playlists  ← cache (SQLite)    │
│  am-api    cliente REST api.music.apple.com                                 │
│  am-auth   TokenProvider (developer token) + Media-User-Token               │
│  player    cola · HLS · fMP4 · descifrado · AAC · salida PipeWire            │
│  widevine  anfitrión del CDM (FFI a libwidevinecdm.so)                      │
└─────────────────────────────────────────────────────────────────────────────┘
```

Workspace de Cargo con un crate por pieza. Las dependencias van en una sola dirección: `ui` → `library`/`player` → `am-api`/`widevine` → `am-auth`. Ni `player` ni `widevine` saben nada de GTK.

### 5.1 `am-auth` — tokens (pieza aislada, decisión del usuario)

- `trait DeveloperTokenProvider { async fn token(&self) -> Result<DevToken>; }`. El resto de la app solo conoce este trait.
  - `WebTokenProvider` (ahora): descarga `https://music.apple.com`, localiza el bundle JS principal y extrae el JWT del developer token. Lo cachea hasta su `exp` y lo refresca si la API devuelve 401.
  - `SignedKeyProvider` (futuro, opción A): firma un JWT ES256 con la clave `.p8`, Team ID y Key ID del usuario. Implementarlo no es parte de la v1, pero el trait debe permitirlo sin tocar otras piezas.
  - La selección se hace por configuración.
- **Media-User-Token** (sesión del usuario):
  - Flujo principal: la app levanta un servidor HTTP efímero en `127.0.0.1`, abre el **navegador del sistema** con una página local que carga MusicKit JS con el developer token y llama a `authorize()`, y la página devuelve el token a la app vía localhost. No se usa webview.
  - Alternativa si la página local no autoriza (por ejemplo, por restricciones de origen del token web): permitir pegar manualmente la cookie `media-user-token` de music.apple.com.
  - Se guarda en el **Secret Service** del escritorio (GNOME Keyring), nunca en texto plano.
- Cabeceras que necesitan las peticiones con el token web: `Authorization: Bearer <dev>`, `Media-User-Token`, `Origin: https://music.apple.com`. Esto queda encapsulado aquí para que la opción A pueda omitirlo.

### 5.2 `am-api` — Apple Music API

Cliente tipado sobre `api.music.apple.com/v1`:
- Búsqueda en el catálogo: `GET /catalog/{storefront}/search`.
- Detalles de álbum, playlist y artista del catálogo.
- Biblioteca: `GET /me/library/playlists`, `/me/library/albums`, `/me/library/songs`, con paginación.
- Añadir a la biblioteca: `POST /me/library?ids[playlists]=…&ids[albums]=…`.
- Playlists propias: `POST /me/library/playlists` y `POST /me/library/playlists/{id}/tracks`.
- Storefront: `GET /me/storefront`.
- Manejo de 401 (refrescar token), 429 (backoff) y paginación.

### 5.3 `widevine` — anfitrión del CDM (la pieza de mayor riesgo)

- Carga `libwidevinecdm.so` con `libloading` e implementa el lado anfitrión de la interfaz **Chromium CDM** (`content_decryption_module.h`): `InitializeCdmModule_4`, `CreateCdmInstance`, `GetCdmVersion`, `DeinitializeCdmModule`, la interfaz `Host` (temporizadores, almacenamiento `FileIO`, callbacks de sesión y mensajes) y la llamada a `Decrypt`.
- Es una ABI C++ con vtables. Cómo se modela en Rust (vtables `#[repr(C)]` a mano, o con ayuda de `bindgen`/`autocxx`) lo decide el implementador, **sin introducir código C++ propio**.
- Localización del CDM: se busca uno ya instalado (Google Chrome en `/opt/google/chrome/WidevineCdm/…`, o el plugin GMP de Firefox en el perfil del usuario). Si no hay ninguno, se muestra un mensaje claro con instrucciones. Nunca se empaqueta.
- Licencias: el reto del CDM se envía al endpoint de licencias de Apple usado por la web (`acquireWebPlaybackLicense`) y la respuesta se devuelve al CDM.
- Expone una API Rust segura: `Session::new(pssh) → challenge`, `update(license)`, `decrypt(sample, iv, subsamples) → Vec<u8>`.

### 5.4 `player` — tubería de reproducción

```
webPlayback(adamId) → URL m3u8 (variante AAC-LC 256)
  → descargar segmentos fMP4 (reqwest, con buffer por delante)
  → parsear moov/moof/senc/saiz → muestras cifradas + IV/subsamples
  → widevine.decrypt
  → decodificador AAC de symphonia (con la configuración de esds)
  → remuestreo si hace falta → salida PipeWire (pipewire-rs)
```

- Hilo de audio dedicado con un ring buffer. La red y el descifrado van en tokio, por delante del hilo de audio.
- Precarga de la siguiente canción de la cola para conseguir **gapless**.
- Seek: se calcula el segmento a partir de la duración de los segmentos y se descarta hasta la muestra exacta.
- Volumen por software en la salida.
- La cola (`Queue`) vive aquí: añadir, quitar, reordenar, siguiente/anterior y "reproducir a continuación".
- Eventos hacia fuera por canal: posición, cambio de pista, estado y errores.
- Los endpoints concretos de reproducción web (`webPlayback`, la estructura del m3u8 y el `EXT-X-KEY` con KEYFORMAT de Widevine, y el esquema `cenc` o `cbcs`) **deben confirmarse en la Fase 0**. Este documento los da como hipótesis.

### 5.5 `cache` — SQLite (`rusqlite`)

- Metadatos de biblioteca, playlists, álbumes y búsquedas recientes, con marca de tiempo. Al arrancar se pinta desde la caché y se refresca en segundo plano.
- Las carátulas se guardan en disco en `~/.cache/atemusic/artwork/`, al tamaño que muestra la interfaz.
- Nunca se cachea audio en v1.

### 5.6 `mpris`

Servidor MPRIS2 por D-Bus (`zbus` o `mpris-server`): play/pausa, siguiente/anterior, seek, metadatos con carátula y estado. Esto da integración con los controles de GNOME y las teclas multimedia.

### 5.7 `ui` — GTK4 + libadwaita + Relm4

- Navegación lateral: **Buscar**, **Biblioteca** (Playlists, Álbumes, Canciones) y **Mis playlists**.
- Vistas de detalle de álbum, playlist y artista, con acciones "Reproducir", "Añadir a la biblioteca" y "Añadir a playlist…".
- Barra inferior de reproducción y panel de cola.
- Diálogo de primer inicio para iniciar sesión y detectar el CDM.
- Listas largas con `gtk::ListView` (virtualizadas) para mantener la RAM baja.
- El diseño visual concreto se deja al implementador, dentro de las guías de GNOME/libadwaita.

## 6. Plan por fases (para writing-plans)

0. **Spike de viabilidad (con criterio de abandono).** Un binario CLI que, con el token web y un Media-User-Token pegado a mano, reproduce una canción completa de principio a fin a través del CDM. Confirma los endpoints y el esquema de cifrado. Si no se consigue, **se para el proyecto y se reevalúa** (decisión del usuario): no hay plan B con navegador ni con Chromium. Las Fases 1–4 se planifican como provisionales y solo se ejecutan si la Fase 0 sale bien.
1. `player` + `widevine` robustos: cola, gapless, seek y precarga. Medición de RAM y CPU durante 1 h por CLI.
2. `am-auth` (flujo por navegador + keyring) y `am-api` completos.
3. `cache` + `ui`: búsqueda, biblioteca, playlists y añadir a la biblioteca.
4. `mpris` y pulido. Medición final contra los objetivos del §2.

## 7. Riesgos

| Riesgo | Mitigación |
|---|---|
| Implementar el anfitrión del CDM es complejo (ABI C++ y requisitos del Host) | Fase 0 dedicada; Kodi `inputstream.adaptive` como referencia de comportamiento. |
| Google podría exigir VMP o revocar CDMs en anfitriones no oficiales | Detectarlo en la Fase 0; no hay mitigación técnica, sería criterio de abandono. |
| Apple cambia la web y rompe el token web | Pieza aislada (`WebTokenProvider`); migrar a la opción A. |
| El token web no autoriza MusicKit JS desde localhost | Alternativa de pegar la cookie `media-user-token`. |
| Apple sirve HE-AAC en lugar de AAC-LC | Elegir explícitamente la variante AAC-LC 256 del m3u8; verificarlo en la Fase 0. |

## 8. Decisiones del usuario
- Sustituir Cider; sin Electron; todo el código propio en Rust.
- Sin lossless.
- Alcance: escuchar, buscar en el catálogo, crear playlists y añadir playlists o álbumes a la biblioteca.
- Opción B (token web) ahora, aislada y sustituible por A.
- Enfoque 1 (tubería propia en Rust).
- Si la Fase 0 fracasa: parar y reevaluar, sin plan B con navegador.

## 9. Decisiones del diseñador (revisables)
- GTK4 + libadwaita + Relm4; tokio; SQLite con rusqlite; salida con pipewire-rs; AAC con symphonia.
- Login por navegador del sistema más callback en localhost, sin webview; sesión en el Secret Service.
- CDM localizado desde Chrome o Firefox instalados, nunca empaquetado.
- Objetivos numéricos de RAM, CPU y arranque.
- Fase 0 con criterio de abandono.

## 10. Precisiones tras la revisión (decisiones del diseñador, revisables)

- **Versión de la interfaz del CDM:** se apunta a la versión que exponga el CDM instalado en la máquina del usuario (se detecta con `GetCdmVersion` y probando las interfaces exportadas; hoy es previsiblemente `CDM_10`/`CDM_11`). En la v1 se soporta una sola versión, la que confirme la Fase 0. Si el CDM instalado cambia de versión, el error debe ser claro.
- **Provisioning y `FileIO`:** el Host implementa `FileIO` persistiendo en `~/.local/share/atemusic/widevine/` y soporta el flujo de provisioning del CDM si lo pide. La Fase 0 confirma si hace falta.
- **Código de referencia:** Kodi `inputstream.adaptive` (GPL-2.0) y la cabecera pública de Chromium se usan **solo como referencia de comportamiento**. No se copia código GPL. La cabecera `content_decryption_module.h` (licencia BSD de Chromium) sí puede traducirse.
- **Pruebas:** tests unitarios con fixtures grabados (respuestas de la API, m3u8, segmentos fMP4 *sin* contenido protegido real o sintéticos) y un trait `Decryptor` con una implementación falsa para probar `player` sin CDM. La verificación de extremo a extremo (cuenta real y CDM real) es **manual**, con un checklist por fase. No hay CI en v1.
- **Gapless:** con precisión de muestra cuando el fMP4 traiga `edts/elst` o metadatos de encoder delay/padding; en caso contrario, best-effort sin silencio añadido.
- **Salida de audio:** a la frecuencia del stream; el remuestreo, si hace falta, lo hace PipeWire. La app no lleva remuestreador.
- **Caducidad de la sesión:** ante un 401/403 se reintenta una vez refrescando el developer token. Si persiste, se muestra un aviso "Vuelve a iniciar sesión" que relanza el flujo del §5.1. No hay re-autenticación silenciosa.
- **`cache`** es un crate propio que usa `library`. No hay modo offline: se pinta desde la caché y se refresca en segundo plano (stale-while-revalidate), con un TTL configurable para búsquedas.
- **Empaquetado v1:** binario nativo (`cargo install` o un `.deb` sencillo). Flatpak queda fuera de la v1 porque su sandbox complica localizar el CDM.

## 11. Lo que queda al implementador
- Elección exacta de crates secundarios (HTTP, parseo MP4, D-Bus).
- Cómo modelar las vtables del CDM en Rust.
- Disposición visual detallada de la interfaz.
- Tamaños de buffer, política de precarga y reintentos.
