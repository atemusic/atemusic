//! Servicio de radios: búsqueda, alta por URL y aviso de escucha.
use crate::model::{url_station_id, Station, StationSource};
use crate::search::parse_search;
use crate::store::{Store, StoreError};
use http_source::playlist::StreamKind;
use http_source::resolve::{resolve_stream, ResolveError};
use reqwest::Response;
use std::sync::Arc;
use std::time::Duration;

const API_USER_AGENT: &str = "atemusic/0.1";

/// Lo máximo que se lee de un stream para comprobarlo.
const PROBE_BYTES: usize = 4096;

#[derive(Debug, thiserror::Error)]
pub enum RadioError {
    /// Sin red de verdad: conexión rechazada, fallo de DNS o tiempo agotado.
    #[error("offline")]
    Offline,
    #[error("network error: {0}")]
    Http(String),
    #[error("HTTP response {0}")]
    Status(u16),
    #[error("invalid JSON: {0}")]
    Json(String),
    #[error("unsupported format")]
    Unsupported,
    #[error("the URL is not audio")]
    NotAudio,
    #[error(transparent)]
    Store(#[from] StoreError),
}

impl From<reqwest::Error> for RadioError {
    fn from(e: reqwest::Error) -> Self {
        if e.is_connect() || e.is_timeout() {
            RadioError::Offline
        } else {
            RadioError::Http(e.to_string())
        }
    }
}

pub struct Radio {
    store: Arc<Store>,
    /// Cliente para la API de radio-browser (con el User-Agent de atemusic).
    api: reqwest::Client,
    /// Cliente para comprobar streams en el alta por URL.
    http: reqwest::Client,
    base: String,
}

impl Radio {
    /// `http` se usa para comprobar streams; la API de radio-browser usa un cliente propio que se
    /// identifica como `atemusic/0.1`.
    pub fn new(store: Arc<Store>, http: reqwest::Client) -> Self {
        let api = reqwest::Client::builder()
            .user_agent(API_USER_AGENT)
            .connect_timeout(Duration::from_secs(10))
            .read_timeout(Duration::from_secs(30))
            .build()
            .expect("cliente HTTP de radio-browser");
        Radio { store, api, http, base: "https://all.api.radio-browser.info".into() }
    }

    pub fn with_base(mut self, base: String) -> Self {
        self.base = base;
        self
    }

    pub fn store(&self) -> &Arc<Store> {
        &self.store
    }

    pub async fn search(&self, term: &str) -> Result<Vec<Station>, RadioError> {
        let resp = self
            .api
            .get(format!("{}/json/stations/search", self.base))
            .query(&[("name", term), ("hidebroken", "true"), ("order", "votes"), ("reverse", "true"), ("limit", "30")])
            .send()
            .await?;
        if !resp.status().is_success() {
            return Err(RadioError::Status(resp.status().as_u16()));
        }
        let mut found = parse_search(&resp.bytes().await?)?;
        for s in &mut found {
            if let Some(known) = self.store.station(&s.id)? {
                s.favorite = known.favorite;
            }
        }
        Ok(found)
    }

    pub fn set_favorite(&self, st: &Station, fav: bool) -> Result<(), RadioError> {
        self.store.upsert(st)?;
        self.store.set_favorite(&st.id, fav)?;
        Ok(())
    }

    /// Comprueba la URL con literalmente la misma resolución que la reproducción
    /// (`http_source::resolve`: redirecciones y listas) y la guarda como favorita.
    pub async fn add_by_url(&self, name: &str, url: &str) -> Result<Station, RadioError> {
        // Se guarda lo que escribió el usuario (p. ej. la lista `.pls`): al reproducir se vuelve a resolver.
        let typed_url = url.trim().to_string();
        let mut resolved = resolve_stream(&self.http, &typed_url).await.map_err(|e| match e {
            ResolveError::Status(c) => RadioError::Status(c),
            ResolveError::Unsupported | ResolveError::TooManyHops | ResolveError::ListTooBig => {
                RadioError::Unsupported
            }
            ResolveError::EmptyList => RadioError::NotAudio,
            ResolveError::Http(e) => RadioError::from(e),
        })?;
        let codec = match resolved.kind {
            StreamKind::Audio => {
                // Basta con unos KiB: al soltar la respuesta se cierra la conexión.
                read_up_to(&mut resolved.response, PROBE_BYTES).await?;
                Some(match resolved.content_type.as_deref() {
                    Some("audio/mpeg" | "audio/mp3") => "MP3",
                    _ => "AAC",
                })
            }
            // Sin tipo o genérico (Shoutcast v1, `octet-stream`): se acepta y decide la reproducción.
            _ if is_generic(resolved.content_type.as_deref()) => None,
            _ => return Err(RadioError::NotAudio),
        };
        let station = Station {
            id: url_station_id(&typed_url),
            name: name.trim().to_string(),
            url: typed_url,
            homepage: None,
            favicon_url: None,
            codec: codec.map(String::from),
            bitrate: None,
            country: None,
            source: StationSource::Url,
            favorite: true,
            added_at: 0,
        };
        self.store.upsert(&station)?;
        self.store.set_favorite(&station.id, true)?;
        Ok(self.store.station(&station.id)?.unwrap_or(station))
    }

    /// Avisa a radio-browser de una escucha (`GET /json/url/{uuid}`), sin bloquear ni propagar
    /// errores. Solo para emisoras de radio-browser; sin runtime no hace nada.
    pub fn clicked(&self, station_id: &str) {
        let Ok(rt) = tokio::runtime::Handle::try_current() else { return };
        if !matches!(self.store.station(station_id), Ok(Some(s)) if s.source == StationSource::RadioBrowser) {
            return;
        }
        let req = self.api.get(format!("{}/json/url/{station_id}", self.base));
        rt.spawn(async move {
            let _ = req.send().await;
        });
    }
}

/// Sin `Content-Type` o con uno genérico: no dice qué es.
fn is_generic(ct: Option<&str>) -> bool {
    matches!(ct, None | Some("" | "application/octet-stream" | "binary/octet-stream"))
}

/// Lee como mucho `max` bytes del cuerpo (los que lleguen en bloques enteros).
async fn read_up_to(resp: &mut Response, max: usize) -> Result<Vec<u8>, RadioError> {
    let mut body = Vec::new();
    while body.len() < max {
        match resp.chunk().await? {
            Some(c) => body.extend_from_slice(&c),
            None => break,
        }
    }
    body.truncate(max);
    Ok(body)
}
