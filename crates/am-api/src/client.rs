use std::sync::Arc;
use std::time::Duration;

use am_auth::{DeveloperTokenProvider, UserSession};
use reqwest::{header, RequestBuilder};
use serde_json::{json, Value};
use tokio::time::sleep;

use crate::error::{map_status, ApiError};
use crate::license::{license_body, parse_license, LicenseRequest};
use crate::playback::{parse_web_playback, PlaybackInfo};
use crate::tracks::{parse_track_page, Collection};

/// Bases de la API y de reproducción. `Default` apunta a producción.
#[derive(Debug, Clone, PartialEq)]
pub struct Endpoints {
    /// Base de la API, con versión: `https://api.music.apple.com/v1`.
    pub api: String,
    /// Base de webPlayback y licencias: `https://play.itunes.apple.com`.
    pub play: String,
    /// Base de los endpoints internos de la web: `https://amp-api.music.apple.com/v1`.
    pub amp: String,
}

impl Default for Endpoints {
    fn default() -> Self {
        Self {
            api: "https://api.music.apple.com/v1".into(),
            play: "https://play.itunes.apple.com".into(),
            amp: "https://amp-api.music.apple.com/v1".into(),
        }
    }
}

/// Esperas de 429 cuando no hay `Retry-After` válido, y tope de cualquier espera.
const RATE_LIMIT_DEFAULTS: [Duration; 3] = [Duration::from_secs(1), Duration::from_secs(2), Duration::from_secs(4)];
const RATE_LIMIT_MAX: Duration = Duration::from_secs(10);
/// Esperas antes de cada reintento tras un error de red.
const NETWORK_RETRY_DELAYS: [Duration; 2] = [Duration::from_millis(500), Duration::from_secs(1)];

/// `Retry-After` en segundos. Las fechas HTTP no se interpretan y dan `None`.
/// `ATEMUSIC_DEBUG_API=1` activa trazas de respuestas (estado, cabeceras seguras y cuerpo recortado).
fn debug_api() -> bool {
    std::env::var_os("ATEMUSIC_DEBUG_API").is_some_and(|v| v == "1")
}

fn format_headers(h: &reqwest::header::HeaderMap) -> String {
    const SENSITIVE: [&str; 5] = ["authorization", "cookie", "set-cookie", "media-user-token", "x-apple-music-user-token"];
    h.iter()
        .filter(|(k, _)| !SENSITIVE.contains(&k.as_str()))
        .map(|(k, v)| format!("{k}={}", v.to_str().unwrap_or("<binario>")))
        .collect::<Vec<_>>()
        .join("; ")
}

/// Quita la query de la URL (puede llevar ids pero nunca tokens; se omite por prudencia).
fn redact_url(url: &str) -> &str {
    url.split('?').next().unwrap_or(url)
}

/// Recorta a 600 caracteres y enmascara cualquier secuencia larga tipo token (JWT/base64).
fn redact_body(body: &str) -> String {
    let short: String = body.chars().take(600).collect();
    short
        .split(|c: char| c.is_whitespace() || "\"',:;{}[]()".contains(c))
        .filter(|w| w.len() >= 60 && w.chars().all(|c| c.is_ascii_alphanumeric() || "-_.=+/".contains(c)))
        .fold(short.clone(), |acc, w| acc.replace(w, "<redacted>"))
}

fn retry_after(resp: &reqwest::Response) -> Option<Duration> {
    resp.headers()
        .get(header::RETRY_AFTER)?
        .to_str()
        .ok()?
        .trim()
        .parse::<u64>()
        .ok()
        .map(Duration::from_secs)
}

const WEB_PLAYBACK_PATH: &str = "/WebObjects/MZPlay.woa/wa/webPlayback";
const LICENSE_PATH: &str = "/WebObjects/MZPlay.woa/wa/acquireWebPlaybackLicense";

/// `true` si `url` es https y su host es `apple.com` o un subdominio.
/// Las cabeceras y la cookie del Media-User-Token solo se envían a esos hosts.
pub(crate) fn is_apple_url(url: &str) -> bool {
    let Ok(u) = reqwest::Url::parse(url) else { return false };
    u.scheme() == "https"
        && u.host_str().is_some_and(|h| {
            let h = h.to_ascii_lowercase();
            h == "apple.com" || h.ends_with(".apple.com")
        })
}

/// Cliente HTTP para `AppleMusicClient`: solo sigue redirecciones a hosts de Apple (máx. 10),
/// para no filtrar `Media-User-Token` ni la cookie a otro host.
pub fn http_client() -> reqwest::Client {
    build_http_client(None)
}

/// Solo para tests: como `http_client`, pero permite además redirecciones al origen `origin`.
#[doc(hidden)]
pub fn http_client_allowing(origin: &str) -> reqwest::Client {
    build_http_client(reqwest::Url::parse(origin).ok())
}

fn build_http_client(extra: Option<reqwest::Url>) -> reqwest::Client {
    let policy = reqwest::redirect::Policy::custom(move |attempt| {
        let allowed = is_apple_url(attempt.url().as_str())
            || extra.as_ref().is_some_and(|b| b.origin() == attempt.url().origin());
        if attempt.previous().len() >= 10 {
            attempt.error("demasiadas redirecciones")
        } else if allowed {
            attempt.follow()
        } else {
            attempt.error("redirect to a disallowed host")
        }
    });
    reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (X11; Linux x86_64)")
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .redirect(policy)
        .build()
        .expect("cliente HTTP válido")
}

fn is_same_origin(u: &reqwest::Url, base: &str) -> bool {
    reqwest::Url::parse(base).is_ok_and(|b| b.origin() == u.origin())
}

/// Respuesta de `/v1/me/storefront`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Storefront {
    pub id: String,
    /// `data[0].attributes.defaultLanguageTag`, p. ej. `es-ES`.
    pub language: Option<String>,
}

pub struct AppleMusicClient {
    http: reqwest::Client,
    tokens: Arc<dyn DeveloperTokenProvider>,
    session: UserSession,
    endpoints: Endpoints,
}

impl AppleMusicClient {
    pub fn new(
        http: reqwest::Client,
        tokens: Arc<dyn DeveloperTokenProvider>,
        session: UserSession,
    ) -> Self {
        Self { http, tokens, session, endpoints: Endpoints::default() }
    }

    /// Solo para tests con `wiremock`: cambia las bases. Las credenciales solo se envían a
    /// hosts de Apple o, para estas bases inyectadas, a `127.0.0.1`.
    pub fn with_endpoints(mut self, endpoints: Endpoints) -> Self {
        self.endpoints = endpoints;
        self
    }

    /// `true` si `url` cuelga de una base inyectada cuyo host es exactamente `127.0.0.1`.
    fn is_injected_loopback(&self, url: &str) -> bool {
        let Ok(u) = reqwest::Url::parse(url) else { return false };
        u.scheme() == "http"
            && u.host_str() == Some("127.0.0.1")
            && [&self.endpoints.api, &self.endpoints.play, &self.endpoints.amp]
                .iter()
                .any(|b| url.starts_with(b.as_str()) || is_same_origin(&u, b))
    }

    /// URL completa a partir de una ruta relativa a la base de la API (`/catalog/…`).
    pub(crate) fn api_url(&self, path: &str) -> Result<reqwest::Url, ApiError> {
        reqwest::Url::parse(&format!("{}{}", self.endpoints.api, path))
            .map_err(|e| ApiError::Parse(format!("invalid URL: {e}")))
    }

    /// Resuelve un `next` de Apple (`/v1/…`, relativo al host de la API).
    pub(crate) fn resolve(&self, next: &str) -> Result<String, ApiError> {
        let base = reqwest::Url::parse(&self.endpoints.api)
            .map_err(|e| ApiError::Parse(format!("invalid URL: {e}")))?;
        base.join(next)
            .map(String::from)
            .map_err(|e| ApiError::Parse(format!("invalid next link: {e}")))
    }

    pub(crate) async fn get_json(&self, url: &str) -> Result<Value, ApiError> {
        let body = self.send(url, self.http.get(url)).await?;
        serde_json::from_str(&body).map_err(|e| ApiError::Parse(e.to_string()))
    }

    /// Como `get_json`, pero un 404 da `Ok(None)`.
    pub(crate) async fn get_json_optional(&self, url: &str) -> Result<Option<Value>, ApiError> {
        match self.send_inner(url, self.http.get(url), ApiError::UserTokenInvalid, true, true, true).await? {
            Some(body) => serde_json::from_str(&body).map(Some).map_err(|e| ApiError::Parse(e.to_string())),
            None => Ok(None),
        }
    }

    /// `DELETE` sobre la base amp-api (endpoint interno de la web). 403 y 405 dan `NotSupported`.
    pub(crate) async fn delete_amp(&self, path: &str) -> Result<(), ApiError> {
        let url = format!("{}{}", self.endpoints.amp, path);
        self.send_with(&url, self.http.delete(&url), ApiError::NotSupported).await?;
        Ok(())
    }

    pub(crate) async fn post_json(&self, url: &str, body: &Value) -> Result<Value, ApiError> {
        self.post_json_with(url, body, ApiError::UserTokenInvalid).await
    }

    pub(crate) async fn post_json_with(&self, url: &str, body: &Value, on_403: ApiError) -> Result<Value, ApiError> {
        let text = self.send_with(url, self.http.post(url).json_body(body), on_403).await?;
        if text.trim().is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_str(&text).map_err(|e| ApiError::Parse(e.to_string()))
    }

    /// GET de una URL de Apple para sondeos: devuelve estado y cuerpo sin interpretar el error.
    /// Usa las mismas cabeceras (y la comprobación de host) que el resto; sin reintentos.
    pub async fn get_raw_status(&self, url: &str) -> Result<(u16, String), ApiError> {
        let resp = self
            .with_headers(self.http.get(url), url)
            .await?
            .send()
            .await
            .map_err(|e| ApiError::Http(e.without_url().to_string()))?;
        let status = resp.status().as_u16();
        let body = resp.text().await.map_err(|e| ApiError::Http(e.without_url().to_string()))?;
        Ok((status, body))
    }

    /// Base de los endpoints internos de la web (`https://amp-api.music.apple.com/v1`).
    pub fn amp_base(&self) -> &str {
        &self.endpoints.amp
    }

    /// Única función que construye las cabeceras de Apple.
    async fn with_headers(&self, rb: RequestBuilder, url: &str) -> Result<RequestBuilder, ApiError> {
        if !is_apple_url(url) && !self.is_injected_loopback(url) {
            let host = reqwest::Url::parse(url)
                .ok()
                .and_then(|u| u.host_str().map(String::from))
                .unwrap_or_else(|| "unknown".into());
            return Err(ApiError::ForeignHost(host));
        }
        let dev = self.tokens.token().await?;
        Ok(rb
            .header(header::AUTHORIZATION, format!("Bearer {}", dev.jwt))
            .header("Media-User-Token", &self.session.media_user_token)
            .header("x-apple-music-user-token", &self.session.media_user_token)
            .header("x-apple-renewal", "true")
            .header(header::COOKIE, format!("media-user-token={}", self.session.media_user_token))
            .header(header::ORIGIN, "https://music.apple.com"))
    }

    /// Envía la petición; toda respuesta no 2xx pasa por `map_status`.
    async fn send(&self, url: &str, rb: RequestBuilder) -> Result<String, ApiError> {
        self.send_with(url, rb, ApiError::UserTokenInvalid).await
    }

    /// Como `send`, pero un 403 se devuelve como `on_403` (p. ej. `NotEditable`).
    async fn send_with(&self, url: &str, rb: RequestBuilder, on_403: ApiError) -> Result<String, ApiError> {
        self.send_policy(url, rb, on_403, true).await
    }

    /// Envío con la política de reintentos: 401 → invalidar el developer token y 1 reintento
    /// (si `retry_401`); 429 → hasta 3 reintentos con `Retry-After` (por defecto 1, 2 y 4 s,
    /// máximo 10 s); error de red → 2 reintentos (0,5 s y 1 s).
    async fn send_policy(
        &self,
        url: &str,
        rb: RequestBuilder,
        on_403: ApiError,
        retry_401: bool,
    ) -> Result<String, ApiError> {
        Ok(self.send_inner(url, rb, on_403, retry_401, false, false).await?.unwrap_or_default())
    }

    /// Núcleo de `send_policy`. Con `missing_ok`, un 404 da `Ok(None)` en vez de error.
    /// Tras un error de red solo se reintenta si `idempotent` (GET, webPlayback) o, en los
    /// demás casos, si el fallo fue al conectar (la petición no llegó a enviarse).
    async fn send_inner(
        &self,
        url: &str,
        rb: RequestBuilder,
        on_403: ApiError,
        retry_401: bool,
        missing_ok: bool,
        idempotent: bool,
    ) -> Result<Option<String>, ApiError> {
        let idempotent = idempotent
            || rb
                .try_clone()
                .and_then(|r| r.build().ok())
                .is_some_and(|r| r.method() == reqwest::Method::GET);
        let method = rb
            .try_clone()
            .and_then(|r| r.build().ok())
            .map(|r| r.method().to_string())
            .unwrap_or_default();
        let mut retried_401 = false;
        let mut rate_limited = 0usize;
        let mut net_errors = 0usize;
        loop {
            let req = rb
                .try_clone()
                .ok_or_else(|| ApiError::Http("request cannot be retried".into()))?;
            let resp = match self.with_headers(req, url).await?.send().await {
                Ok(r) => r,
                Err(e) => match NETWORK_RETRY_DELAYS
                    .get(net_errors)
                    .filter(|_| idempotent || e.is_connect())
                {
                    Some(delay) => {
                        net_errors += 1;
                        sleep(*delay).await;
                        continue;
                    }
                    None => return Err(ApiError::Http(e.without_url().to_string())),
                },
            };
            let status = resp.status();
            match status.as_u16() {
                401 if retry_401 && !retried_401 => {
                    retried_401 = true;
                    self.tokens.invalidate().await;
                    continue;
                }
                403 => return Err(on_403),
                405 => return Err(ApiError::NotSupported),
                404 if missing_ok => return Ok(None),
                429 if rate_limited < RATE_LIMIT_DEFAULTS.len() => {
                    let wait = retry_after(&resp)
                        .unwrap_or(RATE_LIMIT_DEFAULTS[rate_limited])
                        .min(RATE_LIMIT_MAX);
                    rate_limited += 1;
                    sleep(wait).await;
                    continue;
                }
                _ => {}
            }
            let debug_headers = debug_api().then(|| format_headers(resp.headers()));
            let text = if debug_api() || status.is_success() {
                Some(resp.text().await.map_err(|e| ApiError::Http(e.without_url().to_string())))
            } else {
                None
            };
            if let (Some(h), Some(t)) = (&debug_headers, &text) {
                let body = t.as_deref().unwrap_or("<error reading body>");
                eprintln!("[api-debug] {method} {} -> {status}\n  cabeceras: {h}\n  cuerpo: {}", redact_url(url), redact_body(body));
            }
            if !status.is_success() {
                return Err(map_status(status.as_u16())
                    .unwrap_or_else(|| ApiError::Http(format!("HTTP status {status}"))));
            }
            return text.expect("cuerpo leído en éxito").map(Some);
        }
    }

    /// Diagnóstico (`--diag`): solo el código HTTP de /v1/me/storefront, sin mapear errores.
    pub async fn probe_storefront(&self) -> Result<u16, ApiError> {
        let url = format!("{}/me/storefront", self.endpoints.api);
        let resp = self
            .with_headers(self.http.get(&url), &url)
            .await?
            .send()
            .await
            .map_err(|e| ApiError::Http(e.without_url().to_string()))?;
        Ok(resp.status().as_u16())
    }

    /// Diagnóstico (`--diag`): código HTTP del catálogo solo con el token de desarrollador.
    pub async fn probe_catalog_dev_only(&self, storefront: &str, adam_id: &str) -> Result<u16, ApiError> {
        let dev = self.tokens.token().await?;
        let url = format!("{}/catalog/{storefront}/songs/{adam_id}", self.endpoints.api);
        let resp = self
            .http
            .get(url)
            .header(header::AUTHORIZATION, format!("Bearer {}", dev.jwt))
            .header(header::ORIGIN, "https://music.apple.com")
            .send()
            .await
            .map_err(|e| ApiError::Http(e.without_url().to_string()))?;
        Ok(resp.status().as_u16())
    }

    /// Descarga el service certificate de Widevine (`widevine-cert-url`). La respuesta puede ser
    /// binaria o JSON con `certificate` en base64; se prueba GET y, si falla, POST. Devuelve
    /// también la respuesta cruda para depurar.
    pub async fn widevine_certificate(&self, url: &str) -> Result<(Vec<u8>, Vec<u8>), ApiError> {
        let mut last = ApiError::Http("no response".into());
        for post in [false, true] {
            let rb = if post {
                self.http.post(url).json_body(&json!({}))
            } else {
                self.http.get(url)
            };
            let resp = match self.with_headers(rb, url).await?.send().await {
                Ok(r) => r,
                Err(e) => {
                    last = ApiError::Http(e.without_url().to_string());
                    continue;
                }
            };
            let status = resp.status();
            if !status.is_success() {
                last = ApiError::Http(format!("estado HTTP {status} ({})", if post { "POST" } else { "GET" }));
                continue;
            }
            let raw = resp.bytes().await.map_err(|e| ApiError::Http(e.without_url().to_string()))?.to_vec();
            return Ok((crate::license::parse_certificate(&raw)?, raw));
        }
        Err(last)
    }

    /// Storefront de la cuenta y su idioma por defecto (`defaultLanguageTag`, si Apple lo manda).
    pub async fn storefront(&self) -> Result<Storefront, ApiError> {
        let v = self.get_json(&format!("{}/me/storefront", self.endpoints.api)).await?;
        let id = v
            .pointer("/data/0/id")
            .and_then(Value::as_str)
            .map(String::from)
            .ok_or_else(|| ApiError::Parse("missing data[0].id".into()))?;
        let language = v
            .pointer("/data/0/attributes/defaultLanguageTag")
            .and_then(Value::as_str)
            .map(String::from);
        Ok(Storefront { id, language })
    }

    /// Ids de canción de una playlist o álbum, en orden, siguiendo la paginación.
    /// Playlists `p.…` son de la biblioteca del usuario; el resto, del catálogo.
    pub async fn collection_track_ids(&self, storefront: &str, c: &Collection) -> Result<Vec<String>, ApiError> {
        let (path, id) = match c {
            Collection::Playlist(id) if id.starts_with("p.") => ("/me/library/playlists".to_string(), id),
            Collection::Playlist(id) => (format!("/catalog/{storefront}/playlists"), id),
            Collection::Album(id) => (format!("/catalog/{storefront}/albums"), id),
        };
        let mut u = self.api_url(&path)?;
        u.path_segments_mut()
            .map_err(|_| ApiError::Parse("invalid base URL".into()))?
            .extend([id.as_str(), "tracks"]);
        u.query_pairs_mut().append_pair("limit", "100");
        let mut url = u.to_string();
        let mut out = Vec::new();
        for _ in 0..crate::catalog::MAX_PAGES {
            let body = self.send(&url, self.http.get(&url)).await?;
            let (ids, next) = parse_track_page(&body)?;
            out.extend(ids);
            match next {
                Some(n) if n.starts_with('/') => url = self.resolve(&n)?,
                _ => break,
            }
        }
        Ok(out)
    }

    pub async fn web_playback(&self, adam_id: &str) -> Result<PlaybackInfo, ApiError> {
        parse_web_playback(&self.web_playback_raw(adam_id).await?)
    }

    /// Respuesta JSON cruda de webPlayback (para depurar con `--dump-dir`).
    pub async fn web_playback_raw(&self, adam_id: &str) -> Result<String, ApiError> {
        let url = format!("{}{WEB_PLAYBACK_PATH}", self.endpoints.play);
        let rb = self
            .http
            .post(&url)
            .json_body(&json!({"salableAdamId": adam_id, "language": "en-US"}));
        // webPlayback no tiene efectos: se puede reintentar tras un error de red.
        let body = self.send_inner(&url, rb, ApiError::UserTokenInvalid, true, false, true).await?;
        Ok(body.unwrap_or_default())
    }

    pub async fn acquire_license(&self, req: &LicenseRequest) -> Result<Vec<u8>, ApiError> {
        let url = format!("{}{LICENSE_PATH}", self.endpoints.play);
        let rb = self.http.post(&url).json_body(&license_body(req));
        // Sin reintento en 401: reenviar el mismo reto del CDM no es válido.
        parse_license(&self.send_policy(&url, rb, ApiError::UserTokenInvalid, false).await?)
    }
}

// reqwest sin la feature `json`: cuerpo JSON manual.
trait JsonBody {
    fn json_body(self, v: &Value) -> Self;
}
impl JsonBody for RequestBuilder {
    fn json_body(self, v: &Value) -> Self {
        self.header(header::CONTENT_TYPE, "application/json")
            .body(v.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::is_apple_url;

    #[test]
    fn only_apple_hosts_get_credentials() {
        assert!(is_apple_url("https://play.itunes.apple.com/x"));
        assert!(is_apple_url("https://apple.com/"));
        assert!(is_apple_url("https://API.Music.Apple.com/v1"));
        assert!(!is_apple_url("https://evilapple.com/"));
        assert!(!is_apple_url("https://apple.com.evil.com/"));
        assert!(!is_apple_url("https://evil.com/?h=apple.com"));
        assert!(!is_apple_url("https://user@evil.com@apple.com.evil.com/"));
        assert!(!is_apple_url("http://play.itunes.apple.com/x"));
        assert!(!is_apple_url("not a url"));
    }
}
