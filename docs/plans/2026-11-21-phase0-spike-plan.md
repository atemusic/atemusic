# atemusic Fase 0 (spike de viabilidad) — Plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Un binario CLI `atemusic-spike` que reproduce de principio a fin una canción del catálogo de Apple Music (AAC-LC 256) usando el CDM Widevine instalado, y un documento de hallazgos con la decisión de seguir o parar.

**Architecture:** Workspace de Cargo con los crates definitivos del diseño, en versión mínima: `am-auth` (token web y Media-User-Token por variable de entorno), `am-api` (webPlayback y licencia), `widevine` (anfitrión del CDM Chromium por FFI), `player` (HLS, fMP4, AAC y PipeWire) y `spike-cli` (los une). Todo lo que se pueda probar sin la cuenta ni el CDM reales se prueba con tests unitarios; el extremo a extremo es manual.

**Tech Stack:** Rust stable (edition 2021), tokio, reqwest (rustls), serde/serde_json, base64, regex, async-trait, thiserror, libloading, symphonia (AAC), pipewire (pipewire-rs), url, tempfile (tests).

**Spec:** `docs/plans/2026-11-21-atemusic-design.md` (§5.1–5.4, §6 Fase 0, §7, §10).

## Global Constraints

- Todo el código propio en Rust; **nada de C++ propio**. Solo se carga por FFI `libwidevinecdm.so`.
- El CDM **nunca** se copia al repo ni se empaqueta; se localiza en el sistema.
- Kodi `inputstream.adaptive` (GPL-2.0) es **solo referencia de comportamiento**: no se copia código. `content_decryption_module.h` de Chromium (BSD) sí se puede traducir.
- Los tokens (developer JWT y Media-User-Token) **nunca** aparecen completos en logs ni en errores: como mucho, los 6 primeros caracteres seguidos de `…`.
- Variable de entorno del token de usuario en la Fase 0: `ATEMUSIC_MEDIA_USER_TOKEN`. Ruta opcional del CDM: `ATEMUSIC_WIDEVINE_PATH`.
- Flavor de audio: `28:ctrp256` (AAC-LC 256). Si no está disponible, se devuelve un error; nunca se cae en silencio a otro flavor.
- Cabeceras de Apple con token web: `Authorization: Bearer <dev>`, `Media-User-Token: <mut>`, `Origin: https://music.apple.com`.
- Los endpoints de Apple de este plan son **hipótesis** (§5.4 del diseño). Si la realidad difiere, el implementador adapta el código y lo anota en el documento de hallazgos (Tarea 8).
- Plataforma: Linux x86_64. Dependencias de sistema: `pkg-config`, `clang`, `libpipewire-0.3-dev`.
- `.gitignore` con `target/`, `.env` y `spike-dump/`.

## Review Focus

1. Media-User-Token caducado o inválido (401/403 de Apple) → error claro "token de usuario inválido o caducado", sin pánico. Test en la Tarea 2.
2. Canción sin flavor `28:ctrp256` (no disponible en el storefront) → error que lista los flavors recibidos. Test en la Tarea 2.
3. No hay CDM instalado → error que lista todas las rutas buscadas. Test en la Tarea 5.
4. Caja MP4 truncada o con tamaño mayor que el buffer → `Err`, nunca pánico ni lectura fuera de rango. Test en la Tarea 4.
5. `trun` y `senc` con distinto número de muestras → `Err`. Test en la Tarea 4.

## Ejecución (una sesión nueva por tarea)

| Tarea | Depende de | Modelo |
|---|---|---|
| 1. Workspace + `am-auth` | — | Haiku |
| 2. `am-api` (webPlayback + licencia) | 1 | Sonnet |
| 3. `player::hls` | 1 | Haiku |
| 4. `player::fmp4` | 1 | Sonnet |
| 5. `widevine`: localizar CDM, manifest y carga | 1 | Sonnet |
| 6. `widevine`: Host, sesión y descifrado | 5 | Sonnet (consejero Opus si se atasca) |
| 7. `player::decode` + `player::output` | 1 | Sonnet |
| 8. `spike-cli` + hallazgos + medición | 2, 3, 4, 6, 7 | Sonnet |

Las tareas 2, 3, 4, 5 y 7 pueden ir en paralelo tras la 1, siempre que cada una toque solo su crate o módulo. La 3, la 4 y la 7 comparten `crates/player/src/lib.rs`: cada una añade solo su línea `pub mod …;`.

---

### Task 1: Workspace + `am-auth`

**Files:**
- Create: `Cargo.toml` (workspace, `members = ["crates/*"]`, `resolver = "2"`), `.gitignore`, `crates/am-auth/Cargo.toml`, `crates/am-auth/src/lib.rs`, `crates/am-auth/src/jwt.rs`, `crates/am-auth/src/web_token.rs`, `crates/am-auth/src/session.rs`, `crates/am-auth/src/redact.rs`
- Create stubs: `crates/am-api`, `crates/player`, `crates/widevine`, `crates/spike-cli` (cada uno con `Cargo.toml` y `src/lib.rs` o `src/main.rs` vacío que compile)
- Test: `crates/am-auth/tests/web_token.rs`, `crates/am-auth/tests/fixtures/music_home.html`, `crates/am-auth/tests/fixtures/index.js`

**Interfaces:**
- Produces:
  - `pub struct DevToken { pub jwt: String, pub expires_at: i64 }` (Unix, segundos)
  - `#[async_trait] pub trait DeveloperTokenProvider: Send + Sync { async fn token(&self) -> Result<DevToken, AuthError>; }`
  - `pub struct WebTokenProvider` con `pub fn new(http: reqwest::Client) -> Self`; cachea el token en memoria hasta `expires_at - 60`.
  - `pub fn find_index_script(html: &str) -> Option<String>` (ruta del script `/assets/index…js`)
  - `pub fn extract_jwt(js: &str) -> Option<String>` (primer match de `eyJh[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+`)
  - `pub fn jwt_exp(jwt: &str) -> Result<i64, AuthError>` (decodifica en base64url el payload y lee `exp`)
  - `pub struct UserSession { pub media_user_token: String }` con `pub fn from_env() -> Result<UserSession, AuthError>` (lee `ATEMUSIC_MEDIA_USER_TOKEN`)
  - `pub fn redact(secret: &str) -> String`
  - `pub enum AuthError` (thiserror): `Http`, `TokenNotFound`, `BadJwt`, `MissingEnv(&'static str)`

- [ ] **Step 1: Preparación.** `git init`; comprobar `cargo --version`, `pkg-config --modversion libpipewire-0.3` y `clang --version`. Si falta algo, anotarlo en el informe de la tarea y seguir (solo afecta a la Tarea 7).
- [ ] **Step 2: Escribir los tests que fallan** (los fixtures son sintéticos: un HTML con `<script type="module" src="/assets/index~a1b2c3.js">` y un JS con un JWT de prueba cuyo payload es `{"iss":"X","iat":1700000000,"exp":1715000000}`):

```rust
#[test] fn finds_index_script() {
    let html = include_str!("fixtures/music_home.html");
    assert_eq!(find_index_script(html).as_deref(), Some("/assets/index~a1b2c3.js"));
}
#[test] fn extracts_jwt_and_exp() {
    let jwt = extract_jwt(include_str!("fixtures/index.js")).unwrap();
    assert!(jwt.starts_with("eyJh"));
    assert_eq!(jwt_exp(&jwt).unwrap(), 1715000000);
}
#[test] fn bad_jwt_is_error() { assert!(matches!(jwt_exp("eyJhbad"), Err(AuthError::BadJwt))); }
#[test] fn missing_env_is_error() {
    std::env::remove_var("ATEMUSIC_MEDIA_USER_TOKEN");
    assert!(matches!(UserSession::from_env(), Err(AuthError::MissingEnv(_))));
}
#[test] fn redacts() { assert_eq!(redact("abcdefghijkl"), "abcdef…"); }
```

- [ ] **Step 3:** `cargo test -p am-auth` → FAIL (símbolos no definidos).
- [ ] **Step 4: Implementar.** `WebTokenProvider::token` hace GET `https://music.apple.com/us/browse`, aplica `find_index_script`, hace GET del script con la URL absoluta y aplica `extract_jwt` y `jwt_exp`.
- [ ] **Step 5:** `cargo test -p am-auth` → PASS; `cargo build --workspace` → OK.
- [ ] **Step 6: Prueba manual** (red real), con un test `#[ignore] live_web_token` que imprime `redact(jwt)` y `expires_at`: `cargo test -p am-auth -- --ignored live_web_token --nocapture` → token obtenido.
- [ ] **Step 7: Commit** de `docs/`, `Cargo.toml`, `.gitignore` y `crates/`, con el mensaje `feat(am-auth): workspace and web developer token provider`.

### Task 2: `am-api` — webPlayback y licencia

**Files:**
- Create: `crates/am-api/src/lib.rs`, `crates/am-api/src/client.rs`, `crates/am-api/src/playback.rs`, `crates/am-api/src/license.rs`, `crates/am-api/src/error.rs`
- Test: `crates/am-api/tests/playback.rs`, `crates/am-api/tests/license.rs`, `crates/am-api/tests/fixtures/web_playback.json`, `crates/am-api/tests/fixtures/web_playback_no_ctrp.json`

**Interfaces:**
- Consumes: `am_auth::{DeveloperTokenProvider, DevToken, UserSession, redact}`
- Produces:
  - `pub struct AppleMusicClient` con `pub fn new(http: reqwest::Client, tokens: Arc<dyn DeveloperTokenProvider>, session: UserSession) -> Self`
  - `pub async fn storefront(&self) -> Result<String, ApiError>` — GET `https://api.music.apple.com/v1/me/storefront` → `data[0].id`
  - `pub async fn web_playback(&self, adam_id: &str) -> Result<PlaybackInfo, ApiError>` — POST `https://play.itunes.apple.com/WebObjects/MZPlay.woa/wa/webPlayback` con body `{"salableAdamId": adam_id}`
  - `pub struct PlaybackInfo { pub hls_url: String, pub cert_url: Option<String>, pub duration_ms: Option<u64> }`
  - `pub fn parse_web_playback(json: &str) -> Result<PlaybackInfo, ApiError>` — busca `songList[0].assets[]` con `flavor == "28:ctrp256"` y toma su `URL`; `cert_url` sale de `songList[0]["hls-key-cert-url"]` si existe
  - `pub struct LicenseRequest { pub challenge: Vec<u8>, pub key_uri: String, pub adam_id: String }`
  - `pub fn license_body(req: &LicenseRequest) -> serde_json::Value` → `{"challenge": b64, "key-system": "com.widevine.alpha", "uri": key_uri, "adamId": adam_id, "isLibrary": false, "user-initiated": true}`
  - `pub fn parse_license(json: &str) -> Result<Vec<u8>, ApiError>` — `license` en base64 → bytes; si `status != 0`, `ApiError::LicenseDenied(status)`
  - `pub async fn acquire_license(&self, req: &LicenseRequest) -> Result<Vec<u8>, ApiError>` — POST `https://play.itunes.apple.com/WebObjects/MZPlay.woa/wa/acquireWebPlaybackLicense`
  - `pub fn map_status(status: u16) -> Option<ApiError>` — 401/403 → `ApiError::UserTokenInvalid`, 429 → `ApiError::RateLimited`
  - `pub enum ApiError`: `Http(String)`, `UserTokenInvalid`, `RateLimited`, `FlavorUnavailable { available: Vec<String> }`, `LicenseDenied(i64)`, `Parse(String)`, `Auth(am_auth::AuthError)`
  - El texto de `UserTokenInvalid` es exactamente `token de usuario inválido o caducado`. Ningún `Display` incluye tokens.

- [ ] **Step 1: Escribir los tests que fallan:**

```rust
#[test] fn picks_ctrp256() {
    let p = parse_web_playback(include_str!("fixtures/web_playback.json")).unwrap();
    assert_eq!(p.hls_url, "https://aod.itunes.apple.com/x/ctrp256.m3u8");
}
#[test] fn no_ctrp256_lists_flavors() {
    match parse_web_playback(include_str!("fixtures/web_playback_no_ctrp.json")) {
        Err(ApiError::FlavorUnavailable { available }) => assert_eq!(available, vec!["30:cbcp64"]),
        other => panic!("{other:?}"),
    }
}
#[test] fn user_token_errors() {
    assert!(matches!(map_status(401), Some(ApiError::UserTokenInvalid)));
    assert!(matches!(map_status(403), Some(ApiError::UserTokenInvalid)));
    assert_eq!(ApiError::UserTokenInvalid.to_string(), "token de usuario inválido o caducado");
}
#[test] fn license_roundtrip() {
    let req = LicenseRequest { challenge: vec![1,2,3], key_uri: "data:;base64,AAAA".into(), adam_id: "123".into() };
    let b = license_body(&req);
    assert_eq!(b["challenge"], "AQID"); assert_eq!(b["key-system"], "com.widevine.alpha");
    assert_eq!(parse_license(r#"{"license":"AQID","status":0}"#).unwrap(), vec![1,2,3]);
    assert!(matches!(parse_license(r#"{"status":-1002}"#), Err(ApiError::LicenseDenied(-1002))));
}
```

- [ ] **Step 2:** `cargo test -p am-api` → FAIL.
- [ ] **Step 3: Implementar** el cliente. Las cabeceras de Apple se construyen en una sola función privada de `client.rs`. Antes de devolver una respuesta, se aplica `map_status` a toda respuesta no 2xx.
- [ ] **Step 4:** `cargo test -p am-api` → PASS.
- [ ] **Step 5: Prueba manual** con un test `#[ignore] live_web_playback` que llama a `storefront()` y a `web_playback(<ATEMUSIC_TEST_ADAM_ID>)` e imprime el host de `hls_url`. Si la forma del JSON real difiere, se ajusta `parse_web_playback` y su fixture, y se anota en el informe.
- [ ] **Step 6: Commit** con `feat(am-api): web playback and license endpoints`.

### Task 3: `player::hls` — parseo de m3u8

**Files:**
- Create: `crates/player/src/hls.rs` (y `pub mod hls;` en `crates/player/src/lib.rs`)
- Test: `crates/player/tests/hls.rs`

**Interfaces:**
- Produces:
  - `pub enum Playlist { Master(Vec<Variant>), Media(MediaPlaylist) }`
  - `pub struct Variant { pub uri: url::Url, pub bandwidth: u64, pub codecs: Option<String> }`
  - `pub struct MediaPlaylist { pub init: ByteRangeUri, pub key: Option<KeyInfo>, pub segments: Vec<Segment> }`
  - `pub struct ByteRangeUri { pub uri: url::Url, pub range: Option<std::ops::Range<u64>> }`
  - `pub struct Segment { pub resource: ByteRangeUri, pub duration: f64 }`
  - `pub struct KeyInfo { pub method: String, pub uri: String, pub keyformat: Option<String> }`
  - `pub const WIDEVINE_KEYFORMAT: &str = "urn:uuid:edef8ba9-79d6-4ace-a3c8-27dcd51d21ed";`
  - `pub fn parse(text: &str, base: &url::Url) -> Result<Playlist, HlsError>`. Resuelve URIs relativas contra `base`. `EXT-X-BYTERANGE:len@off` → `off..off+len`; sin `@`, continúa donde terminó el rango anterior del mismo URI. Entre varias `EXT-X-KEY`, se queda con la de `KEYFORMAT == WIDEVINE_KEYFORMAT`.
  - `pub fn widevine_init_data(key: &KeyInfo) -> Option<Vec<u8>>` — decodifica el base64 tras la última `,` de un URI `data:`

- [ ] **Step 1: Escribir los tests que fallan** con playlists sintéticas en línea:

```rust
#[test] fn media_with_byteranges_and_widevine_key() {
    let t = "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-KEY:METHOD=SAMPLE-AES,URI=\"skd://x\",KEYFORMAT=\"com.apple.streamingkeydelivery\"\n#EXT-X-KEY:METHOD=SAMPLE-AES-CTR,URI=\"data:text/plain;base64,AQID\",KEYFORMAT=\"urn:uuid:edef8ba9-79d6-4ace-a3c8-27dcd51d21ed\"\n#EXT-X-MAP:URI=\"a.mp4\",BYTERANGE=\"700@0\"\n#EXTINF:10.0,\n#EXT-X-BYTERANGE:1000@700\na.mp4\n#EXTINF:5.5,\n#EXT-X-BYTERANGE:500\na.mp4\n#EXT-X-ENDLIST\n";
    let base = url::Url::parse("https://h/p/x.m3u8").unwrap();
    let Playlist::Media(m) = parse(t, &base).unwrap() else { panic!() };
    assert_eq!(m.init.range, Some(0..700));
    assert_eq!(m.segments[1].resource.range, Some(1700..2200));
    assert_eq!(m.segments[1].duration, 5.5);
    assert_eq!(m.segments[0].resource.uri.as_str(), "https://h/p/a.mp4");
    assert_eq!(widevine_init_data(m.key.as_ref().unwrap()), Some(vec![1,2,3]));
}
#[test] fn master_variants() {
    let t = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=256000,CODECS=\"mp4a.40.2\"\nv.m3u8\n";
    let Playlist::Master(v) = parse(t, &url::Url::parse("https://h/m.m3u8").unwrap()).unwrap() else { panic!() };
    assert_eq!(v[0].bandwidth, 256000);
}
#[test] fn not_m3u8_is_error() { assert!(parse("hola", &url::Url::parse("https://h/").unwrap()).is_err()); }
```

- [ ] **Step 2:** `cargo test -p player --test hls` → FAIL.
- [ ] **Step 3: Implementar** el parser a mano, sin depender de crates de m3u8.
- [ ] **Step 4:** `cargo test -p player --test hls` → PASS.
- [ ] **Step 5: Commit** con `feat(player): hls playlist parser`.

### Task 4: `player::fmp4` — init y fragmentos cifrados

**Files:**
- Create: `crates/player/src/fmp4.rs` (y `pub mod fmp4;` en `lib.rs`)
- Test: `crates/player/tests/fmp4.rs`, `crates/player/tests/support/boxes.rs` (helper `fn bx(kind: &[u8; 4], payload: &[u8]) -> Vec<u8>` y `fn full(kind, version, flags, payload)`)

**Interfaces:**
- Produces:
  - `pub enum Scheme { None, Cenc, Cbcs }` (por `schm`: `cenc`/`cens` → `Cenc`, `cbcs`/`cbc1` → `Cbcs`)
  - `pub struct InitInfo { pub audio_specific_config: Vec<u8>, pub sample_rate: u32, pub channels: u16, pub timescale: u32, pub scheme: Scheme, pub default_kid: Option<[u8; 16]>, pub default_iv_size: u8, pub constant_iv: Option<Vec<u8>>, pub pattern: Option<(u8, u8)>, pub default_sample_duration: u32, pub default_sample_size: u32 }`
  - `pub fn parse_init(bytes: &[u8]) -> Result<InitInfo, Mp4Error>` — `moov/trak/mdia/mdhd` (timescale), `stsd` con `mp4a` o `enca` (`esds` → DecoderSpecificInfo = ASC; en `enca`, `sinf/frma` + `schm` + `schi/tenc`), y `mvex/trex` (valores por defecto)
  - `pub struct Sample { pub data: Vec<u8>, pub iv: Vec<u8>, pub subsamples: Vec<(u16, u32)>, pub duration: u32 }`
  - `pub fn parse_fragment(bytes: &[u8], init: &InitInfo) -> Result<Vec<Sample>, Mp4Error>` — itera pares `moof`+`mdat`; `tfhd` (defaults y base-data-offset / default-base-is-moof), `trun` (tamaños, duraciones y `data_offset` relativo al `moof`), `senc` (IV por muestra de `default_iv_size` bytes, o `constant_iv` si `default_iv_size == 0`; subsamples si flags & 0x2)
  - `pub enum Mp4Error`: `Truncated { kind: String }`, `Missing(&'static str)`, `SampleCountMismatch { trun: usize, senc: usize }`, `Unsupported(String)`
  - Toda lectura comprueba límites; ningún `unwrap` ni índice sin comprobar sobre datos de entrada.

- [ ] **Step 1: Escribir los tests que fallan** construyendo cajas con el helper:
  - `parses_enca_init`: un init con `enca` → `frma=mp4a`, `schm=cbcs`, `tenc` con KID `[7;16]`, `default_iv_size=0`, constant IV de 16 bytes y patrón `1:9`, y `esds` con ASC `[0x12, 0x10]` → asserts sobre `scheme == Cbcs`, `default_kid == Some([7;16])`, `pattern == Some((1,9))`, `audio_specific_config == [0x12,0x10]`, `sample_rate == 44100` y `channels == 2`.
  - `parses_clear_mp4a_init`: `mp4a` sin `sinf` → `scheme == Scheme::None`.
  - `parses_fragment_samples`: un `moof` con `trun` de 2 muestras (tamaños 3 y 2, `data_offset` que apunta a `mdat`) y `senc` con IVs de 8 bytes y subsamples `[(1,2)]` y `[(0,2)]`, más un `mdat` `[1,2,3,4,5]` → `samples[0].data == [1,2,3]`, `samples[1].data == [4,5]`, `samples[0].subsamples == [(1,2)]` y `iv.len() == 8`.
  - `truncated_box_is_error`: una caja con tamaño declarado 1000 en un buffer de 20 bytes → `Err(Mp4Error::Truncated{..})`.
  - `trun_senc_mismatch_is_error`: `trun` con 2 muestras y `senc` con 1 → `Err(Mp4Error::SampleCountMismatch{trun:2, senc:1})`.
- [ ] **Step 2:** `cargo test -p player --test fmp4` → FAIL.
- [ ] **Step 3: Implementar** un lector de cajas propio con `&[u8]` y offsets comprobados.
- [ ] **Step 4:** `cargo test -p player --test fmp4` → PASS.
- [ ] **Step 5: Commit** con `feat(player): fragmented mp4 parser with cenc/cbcs metadata`.

### Task 5: `widevine` — localizar el CDM, manifest y carga

**Files:**
- Create: `crates/widevine/src/lib.rs`, `crates/widevine/src/locate.rs`, `crates/widevine/src/manifest.rs`, `crates/widevine/src/library.rs`, `crates/widevine/src/ffi.rs` (traducción de `content_decryption_module.h`: tipos, enums y funciones exportadas; las vtables se dejan para la Tarea 6)
- Test: `crates/widevine/tests/locate.rs`, `crates/widevine/tests/manifest.rs`, `crates/widevine/tests/fixtures/manifest.json`

**Interfaces:**
- Produces:
  - `pub fn candidate_paths(root: &Path, home: &Path) -> Vec<PathBuf>`, en este orden:
    1. `{root}/opt/google/chrome/WidevineCdm/_platform_specific/linux_x64/libwidevinecdm.so`
    2. `{home}/.config/google-chrome/WidevineCdm/*/_platform_specific/linux_x64/libwidevinecdm.so` (por versión descendente)
    3. `{home}/snap/firefox/common/.mozilla/firefox/*/gmp-widevinecdm/*/libwidevinecdm.so`
    4. `{home}/.mozilla/firefox/*/gmp-widevinecdm/*/libwidevinecdm.so`
    
    Los globs se expanden leyendo directorios, sin crate de glob.
  - `pub fn locate_cdm(root: &Path, home: &Path, env_override: Option<PathBuf>) -> Result<PathBuf, LocateError>` — `env_override` gana si existe; si no, devuelve el primer candidato existente
  - `pub struct LocateError { pub searched: Vec<PathBuf> }`; su `Display` lista cada ruta buscada en una línea
  - `pub struct CdmManifest { pub version: String, pub interface_versions: Vec<u32>, pub host_versions: Vec<u32>, pub module_versions: Vec<u32> }`
  - `pub fn read_manifest(cdm_path: &Path) -> Result<CdmManifest, WidevineError>` — busca `manifest.json` hasta 3 directorios por encima de la `.so`; lee `version`, `x-cdm-interface-versions`, `x-cdm-host-versions` y `x-cdm-module-versions` (cadenas con números separados por comas)
  - `pub struct CdmLibrary` con `pub fn load(path: &Path) -> Result<CdmLibrary, WidevineError>` (resuelve `InitializeCdmModule_4`, `CreateCdmInstance`, `GetCdmVersion` y `DeinitializeCdmModule`, y llama a `InitializeCdmModule_4()`), `pub fn version(&self) -> String` y `Drop` (llama a `DeinitializeCdmModule`)
  - `pub fn choose_interface(manifest: &CdmManifest, supported: &[u32]) -> Option<u32>` — la mayor versión común; `supported` = las que implementa la Tarea 6 (`&[10, 11]`)
  - `pub enum WidevineError` (thiserror)

- [ ] **Step 1: Escribir los tests que fallan:**

```rust
#[test] fn prefers_env_then_system_chrome() {
    let root = tempfile::tempdir().unwrap(); let home = tempfile::tempdir().unwrap();
    let chrome = root.path().join("opt/google/chrome/WidevineCdm/_platform_specific/linux_x64");
    std::fs::create_dir_all(&chrome).unwrap(); std::fs::write(chrome.join("libwidevinecdm.so"), b"").unwrap();
    assert_eq!(locate_cdm(root.path(), home.path(), None).unwrap(), chrome.join("libwidevinecdm.so"));
}
#[test] fn finds_snap_firefox() { /* crear {home}/snap/firefox/common/.mozilla/firefox/abc.default/gmp-widevinecdm/4.10.2830.0/libwidevinecdm.so y assert */ }
#[test] fn none_lists_searched_paths() {
    let root = tempfile::tempdir().unwrap(); let home = tempfile::tempdir().unwrap();
    let e = locate_cdm(root.path(), home.path(), None).unwrap_err();
    assert!(e.to_string().contains("opt/google/chrome/WidevineCdm"));
}
#[test] fn parses_manifest_and_chooses_interface() {
    let m: CdmManifest = /* read_manifest sobre fixture con "x-cdm-interface-versions": "10,11" */;
    assert_eq!(m.interface_versions, vec![10, 11]);
    assert_eq!(choose_interface(&m, &[10, 11]), Some(11));
    assert_eq!(choose_interface(&m, &[9]), None);
}
#[test] #[ignore] fn live_load_cdm() { /* locate_cdm sobre "/" y $HOME, CdmLibrary::load, imprimir version() y el manifest */ }
```

- [ ] **Step 2:** `cargo test -p widevine` → FAIL.
- [ ] **Step 3: Implementar**, traduciendo de `content_decryption_module.h` en `ffi.rs` solo los tipos y firmas exportadas que se usan.
- [ ] **Step 4:** `cargo test -p widevine` → PASS. Después `cargo test -p widevine -- --ignored live_load_cdm --nocapture` → imprime la versión del CDM real. Si no hay CDM instalado, indicar al usuario que instale Google Chrome o abra Firefox con DRM activado una vez.
- [ ] **Step 5: Commit** con `feat(widevine): locate, manifest and load CDM module`.

### Task 6: `widevine` — Host, sesión y descifrado

**Files:**
- Create: `crates/widevine/src/vtables.rs` (vtables `#[repr(C)]` de `ContentDecryptionModule_10/_11`, `Host_10/_11`, `Buffer` y `DecryptedBlock`, en el orden exacto de declaración de la cabecera; en x86_64 SysV el puntero `this` va como primer argumento `extern "C"`), `crates/widevine/src/host.rs`, `crates/widevine/src/cdm.rs`, `crates/widevine/src/types.rs`
- Test: `crates/widevine/tests/live_cdm.rs` (todos `#[ignore]`), `crates/widevine/tests/types.rs`

**Interfaces:**
- Consumes: `CdmLibrary`, `choose_interface`, `read_manifest` (Tarea 5)
- Produces:
  - `pub struct EncryptedSample<'a> { pub data: &'a [u8], pub key_id: [u8; 16], pub iv: &'a [u8], pub subsamples: &'a [(u16, u32)], pub scheme: EncryptionScheme, pub pattern: Option<(u8, u8)> }`
  - `pub enum EncryptionScheme { Cenc, Cbcs }`
  - `pub trait Decryptor: Send { fn decrypt(&mut self, s: &EncryptedSample) -> Result<Vec<u8>, WidevineError>; }`
  - `pub struct Cdm` con:
    - `pub fn new(lib: Arc<CdmLibrary>, interface: u32, storage_dir: &Path) -> Result<Cdm, WidevineError>`
    - `pub fn set_server_certificate(&mut self, cert: &[u8]) -> Result<(), WidevineError>`
    - `pub fn create_session(&mut self, init_data: &[u8]) -> Result<(String, Vec<u8>), WidevineError>` (init data type `cenc`; si `init_data` no empieza por una caja `pssh`, se envuelve en una con el system ID de Widevine `edef8ba9-79d6-4ace-a3c8-27dcd51d21ed`; devuelve el id de sesión y el reto)
    - `pub fn update_session(&mut self, session_id: &str, license: &[u8]) -> Result<(), WidevineError>`
    - `impl Decryptor for Cdm`
  - `pub fn wrap_pssh(system_id: [u8; 16], data: &[u8]) -> Vec<u8>` y `pub fn is_pssh_box(b: &[u8]) -> bool`
- Diseño fijado:
  - El CDM no es thread-safe. `Cdm` posee un **hilo dedicado** y todas las llamadas al CDM (incluido `TimerExpired`) pasan por un canal de comandos hacia ese hilo.
  - Los callbacks del Host (`OnResolveNewSessionPromise`, `OnSessionMessage`, `OnResolvePromise`, `OnRejectPromise`, `OnSessionKeysChange`) se recogen en el estado del hilo y resuelven la llamada en curso.
  - `Host::Allocate` devuelve un `Buffer` implementado en Rust.
  - `FileIO` persiste en `storage_dir` (`~/.local/share/atemusic/widevine/` en la Tarea 8).
  - Si el CDM pide un service certificate o provisioning (mensaje de tipo `kIndividualizationRequest` o equivalente), se devuelve como error tipado `WidevineError::NeedsProvisioning(Vec<u8>)`, para que la Tarea 8 lo resuelva o lo anote.

- [ ] **Step 1: Escribir los tests que fallan:**

```rust
#[test] fn wraps_raw_widevine_data_in_pssh() {
    let wv = [0xed,0xef,0x8b,0xa9,0x79,0xd6,0x4a,0xce,0xa3,0xc8,0x27,0xdc,0xd5,0x1d,0x21,0xed];
    let b = wrap_pssh(wv, &[9, 9]);
    assert_eq!(&b[4..8], b"pssh"); assert_eq!(b.len(), 34); // 8 cabecera + 4 versión/flags + 16 system ID + 4 tamaño + 2 datos
    assert!(is_pssh_box(&b)); assert!(!is_pssh_box(&[9, 9]));
}
#[test] #[ignore] fn live_creates_session_with_public_test_pssh() {
    // PSSH público de los contenidos de prueba de Widevine (Shaka/ExoPlayer "Tears of Steel" o similar, puesto como constante en el test)
    // Cdm::new(...) → create_session(PSSH) → assert!(challenge.len() > 100)
}
```

- [ ] **Step 2:** `cargo test -p widevine --test types` → FAIL.
- [ ] **Step 3: Implementar** las vtables, el Host, el hilo del CDM, la sesión y el descifrado. Para `Decrypt`, se construye `InputBuffer_2` con `encryption_scheme`, `key_id`, `iv`, `subsamples` y `pattern`. En `Cbcs` sin IV por muestra, `iv` es el constant IV. El `DecryptedBlock` lo implementa el Host.
- [ ] **Step 4:** `cargo test -p widevine` → PASS, y `cargo test -p widevine -- --ignored live_creates_session --nocapture` → reto generado con el CDM real. **Este es el primer punto de abandono.** Si el CDM se niega a crear sesiones en un anfitrión no-Chrome (por VMP, verificación de host u otra causa), se documenta el error exacto y se detiene la fase, avisando al orquestador.
- [ ] **Step 5: Commit** con `feat(widevine): CDM host, sessions and decryption`.

### Task 7: `player::decode` + `player::output`

**Files:**
- Create: `crates/player/src/decode.rs`, `crates/player/src/output.rs` (y sus `pub mod`), `crates/player/examples/tone.rs`, `crates/player/tests/fixtures/sine440.aac` (ADTS, generado una vez con `ffmpeg -f lavfi -i sine=frequency=440:duration=1:sample_rate=44100 -ac 2 -c:a aac -b:a 256k -f adts sine440.aac` y versionado)
- Test: `crates/player/tests/decode.rs`

**Interfaces:**
- Produces:
  - `pub struct AacDecoder` con `pub fn new(audio_specific_config: &[u8]) -> Result<AacDecoder, DecodeError>`, `pub fn decode(&mut self, raw_frame: &[u8]) -> Result<Vec<f32>, DecodeError>` (PCM entrelazado), `pub fn sample_rate(&self) -> u32` y `pub fn channels(&self) -> u16`
  - `pub fn asc_from_adts(header: &[u8]) -> [u8; 2]` (solo para tests y el ejemplo)
  - `pub struct PipeWireOutput` con `pub fn open(sample_rate: u32, channels: u16) -> Result<PipeWireOutput, OutputError>` (hilo propio con el main loop de PipeWire y ring buffer de unos 500 ms), `pub fn write(&self, pcm: &[f32])` (bloquea si el buffer está lleno), `pub fn set_volume(&self, v: f32)` (0.0–1.0, ganancia software) y `pub fn drain(&self)`
  - El nombre del stream en PipeWire es `"atemusic"`.

- [ ] **Step 1: Escribir los tests que fallan:**

```rust
#[test] fn decodes_one_second_of_sine() {
    let data = include_bytes!("fixtures/sine440.aac");
    let frames = split_adts(data); // helper local del test: devuelve los payloads sin cabecera
    let mut d = AacDecoder::new(&asc_from_adts(&data[..7])).unwrap();
    let pcm: Vec<f32> = frames.iter().flat_map(|f| d.decode(f).unwrap()).collect();
    assert_eq!(d.sample_rate(), 44100); assert_eq!(d.channels(), 2);
    let per_ch = pcm.len() / 2; assert!((43000..47000).contains(&per_ch));
    let rms = (pcm.iter().map(|x| x * x).sum::<f32>() / pcm.len() as f32).sqrt();
    assert!(rms > 0.1);
}
#[test] fn garbage_frame_is_error_not_panic() {
    let mut d = AacDecoder::new(&[0x12, 0x10]).unwrap();
    assert!(d.decode(&[0xff; 3]).is_err());
}
```

- [ ] **Step 2:** `cargo test -p player --test decode` → FAIL.
- [ ] **Step 3: Implementar** con el decodificador AAC de symphonia (`symphonia-codec-aac`) y `pipewire` (pipewire-rs).
- [ ] **Step 4:** `cargo test -p player --test decode` → PASS. Después `cargo run -p player --example tone` → se oye 1 s de tono a 440 Hz (comprobación manual del usuario o del orquestador).
- [ ] **Step 5: Commit** con `feat(player): aac decoder and pipewire output`.

### Task 8: `spike-cli` + hallazgos + medición

**Files:**
- Create: `crates/spike-cli/src/main.rs` (binario `atemusic-spike`), `docs/plans/2026-11-21-phase0-findings.md`
- Modify: (si la realidad lo exige) los parsers de las Tareas 2, 3 y 4, actualizando sus fixtures y tests

**Interfaces:**
- Consumes: todo lo anterior.
- CLI: `atemusic-spike play <adam-id> [--dump-dir <dir>]`
- Flujo:
  1. `WebTokenProvider` + `UserSession::from_env`
  2. `web_playback`
  3. GET y `hls::parse`; si es `Master`, se toma la variante de mayor `bandwidth` cuyo `codecs` contenga `mp4a.40.2`
  4. `widevine_init_data` → `locate_cdm` (`root="/"`, `home=$HOME`, `env_override=ATEMUSIC_WIDEVINE_PATH`) → `CdmLibrary::load` → `choose_interface(&manifest, &[10, 11])` → `Cdm::new(…, ~/.local/share/atemusic/widevine/)`
  5. Si `cert_url` existe: GET + `set_server_certificate`
  6. `create_session` → `acquire_license { key_uri: KeyInfo.uri }` → `update_session`
  7. Init → `parse_init`
  8. Por cada segmento (prefetch de 2 por delante en tokio): `parse_fragment` → `decrypt` (key_id = `default_kid`, scheme y patrón de `InitInfo`) → `AacDecoder::decode` → `PipeWireOutput::write`
  9. `drain`
- Imprime cada etapa con un prefijo `[n/9]` y sin secretos. Con `--dump-dir` guarda el m3u8, el init y el primer segmento (cifrados) para depurar; `spike-dump/` está en `.gitignore`.

- [ ] **Step 1: Implementar el CLI.** Cuando un error de cualquier crate es tipado, se muestra su `Display` y se sale con código 1.
- [ ] **Step 2:** `cargo build -p spike-cli --release` → OK.
- [ ] **Step 3: Prueba E2E manual** (requiere al usuario: pegar `ATEMUSIC_MEDIA_USER_TOKEN` desde la cookie `media-user-token` de music.apple.com y dar un adam-id de canción). Se ejecuta `ATEMUSIC_MEDIA_USER_TOKEN=… ./target/release/atemusic-spike play <id>`. **Criterio de éxito de la Fase 0:** la canción suena completa, sin cortes audibles, hasta el final.
- [ ] **Step 4: Medición** durante la reproducción: `pidstat -r -u -p $(pgrep atemusic-spike) 5` → anotar el RSS máximo y la CPU media.
- [ ] **Step 5: Escribir `docs/plans/2026-11-21-phase0-findings.md`** con:
  - endpoints y formatos reales frente a las hipótesis;
  - versión del CDM y de la interfaz usada;
  - esquema de cifrado real (`cenc` o `cbcs`);
  - si hizo falta service certificate o provisioning;
  - RSS y CPU medidos;
  - problemas encontrados;
  - **veredicto: SEGUIR o PARAR** (§6 del diseño).
- [ ] **Step 6: Commit** con `feat(spike): end-to-end playback CLI and phase 0 findings`.
