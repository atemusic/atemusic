# Spike: radios en directo de Apple Music (2026-12-02)

Rama `spike/live-radio` (descartable). Sonda: `atemusic-spike live-radio-probe` (cuenta real, storefront `es`, mismas credenciales ya gestionadas; ningún token impreso ni guardado). Ids recortados.

## 1. Recurso de una station en directo

`GET /catalog/es/stations?filter[featured]=apple-music-live-radio` devuelve 7 stations: Éxitos festivos, Apple Music 1, Hits, Country, Música Uno, Club y Chill. Todas tienen la misma forma:

- Nivel superior: `id` (`ra.<número>`), `type: "stations"`, `href`, `attributes`. No hay `relationships` salvo que se pida `include`.
- `attributes`: `name`, `kind: "streaming"`, `isLive: true`, `mediaKind: "audio"`, `stationProviderName: "Apple Music"`, `requiresSubscription: false`, `supportedDrms: ["fairplay","playready","widevine"]`, `editorialNotes{name}`, `artwork{url,...}`, `url` (página web `music.apple.com/es/station/...`), `radioUrl` (`itsradio://music.apple.com/es/station/ra`, esquema de la app nativa) y `playParams`.
- `playParams`: `{format:"stream", hasDrm:true, id:"ra.…", kind:"radioStation", mediaType:0, stationHash:"CgkI…"}`. El `stationHash` es un protobuf en base64 que incluye el id numérico.
- No hay ningún campo con URL de stream, manifiesto ni assets. Las únicas URLs de `attributes` son la carátula y la página web.
- `include=radio-show` añade `relationships.radio-show` con `data: []` (vacío).

## 2. Intentos para obtener la URL del stream

| Endpoint / intento | Status | Forma | Viable |
|---|---|---|---|
| Campos `url` / `radioUrl` de attributes | 200 | Página web y esquema `itsradio://`; no son streams | No |
| `GET /catalog/es/stations/{id}` (+ `include=tracks`, `extend=streams`, `extend=assets,streamUrl,hlsUrl`, `views=live-stream`) | 200 | Mismo recurso (12 attributes); los parámetros se ignoran | No |
| `GET /catalog/es/stations/{id}/assets` | 400 | `No relationship found matching 'assets'` | No |
| `GET /me/stations/{id}` y `/me/stations/{id}/assets` | 404 | Path Not Found | No |
| `POST /me/stations/next-tracks/{id}` | 200 | `{data: []}` (las live no son de canciones) | No |
| `GET /v1/play/assets?stationId=` | 400 | Vacío | No |
| `webPlayback` con `salableAdamId` = `ra.…` (también con `kind` o `isLiveRadioStation`) | 200 | `failureType 1010` (`NoSalableAdamId`) | No |
| `webPlayback` con `salableAdamId` numérico, `radio-id`, `streamId`, `station-id`, `radioStationId`, `stationHash` (con `ra.` o numérico) | 200 | `failureType 3077` (`ItemNotFoundForFuse`) | No |
| `POST MZPlay.woa/wa/{subPlaybackInfo,radioPlayback,liveRadioPlayback,radioStreamUrl}` | 404 | Vacío (rutas inexistentes) | No |

Resultado: con la cuenta real no se obtiene ninguna URL de manifiesto, así que las preguntas 3 y 5 (HLS, cifrado, segmentos, ICY/ID3, descarga del primer segmento) **no se han podido responder empíricamente**.

Interpretación de los errores: con `ra.…` webPlayback ni siquiera reconoce el id (1010); con id numérico lo reconoce como formato válido pero no encuentra un "item" descargable (3077). Es decir, webPlayback es el endpoint de canciones y no sirve para estaciones. Lo más probable, no verificado, es que el reproductor web de Apple use otro endpoint no público, ligado a `stationHash` y a FairPlay, o que las radios en directo solo se sirvan a las apps nativas (`radioUrl` es `itsradio://`). No he podido inspeccionar el tráfico del cliente web real (no hay navegador con sesión en este entorno), y no he inventado endpoints más allá de los de arriba.

## 3. Manifiesto

Sin URL no hay datos. `supportedDrms` (fairplay, playready, widevine) y `hasDrm: true` indican que el stream estaría cifrado. Widevine está soportado en teoría, y es el mecanismo que `crates/widevine` ya implementa.

## 4. Encaje en `crates/player`

Suponiendo que se encontrase la URL, un stream HLS cifrado con Widevine encajaría en la **ruta de canciones** (HLS fMP4 + descifrado Widevine), con estas diferencias, que son trabajo nuevo:

- Playlist HLS **viva** (sin `EXT-X-ENDLIST`): recargar el manifiesto periódicamente, deslizar la ventana de segmentos y gestionar la clave por segmento o rotada.
- Flag `live: true` en `Event::TrackChanged` (ya existe para radios de internet) sin duración ni seek.
- Obtener y renovar licencias sin un `salableAdamId` de canción (el endpoint de licencia de `am-api` espera datos de canción).
- Metadatos de la canción en curso, que habría que descubrir (no se sabe si van por ID3 en banda o por una API aparte).

Tamaño estimado, condicionado a conocer el endpoint: **medio** (el motor ya sabe HLS fMP4, Widevine y live de internet). Sin ese endpoint, el tamaño es **indeterminado** (investigación, no ingeniería).

## 5. Prueba mínima de reproducción

No realizable: no hay URL de stream.

## Conclusiones

- Viable hoy: **no**. La API pública del catálogo no expone el stream, y webPlayback no lo sirve.
- Riesgos: depender de un endpoint no documentado que habría que descubrir (con ingeniería inversa del cliente web o del tráfico de la app nativa) y que puede cambiar o estar restringido a FairPlay en apps nativas; posible incumplimiento de condiciones del servicio; sin forma de verificar sin esa captura de tráfico.
- Lo único que se podría hacer sin riesgo es mostrar las radios en directo como enlaces: abrir `attributes.url` en el navegador del sistema (el reproductor web de Apple las reproduce), sin tocar el motor. Tamaño pequeño.

**Recomendación: aplazar** la reproducción integrada. Reabrir solo si se captura el flujo real del cliente web (DevTools: la petición que sigue a pulsar una radio en `music.apple.com`), lo que daría el endpoint y permitiría reestimar. Opcional, a bajo coste: botón "Abrir en el navegador" para las stations en directo.

Código del spike (descartable): `crates/spike-cli/src/commands/live_radio_probe.rs`, más `play_base` y `post_raw_status` en `crates/am-api/src/client.rs`.
