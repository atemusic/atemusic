use crate::feed::{parse_feed, FeedError, ParsedFeed};
use crate::model::{episode_of, Show};
use crate::search::{parse_search, SearchHit};
use crate::store::{Store, StoreError};
use http_source::{ResolvedAudio, UrlResolver};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Debug, thiserror::Error)]
pub enum NetError {
    /// Sin red de verdad: conexión rechazada, fallo de DNS o tiempo agotado.
    #[error("offline")]
    Offline,
    #[error("network error: {0}")]
    Http(String),
    #[error("HTTP response {0}")]
    Status(u16),
    #[error("invalid JSON: {0}")]
    Json(String),
    #[error(transparent)]
    Feed(#[from] FeedError),
    #[error(transparent)]
    Store(#[from] StoreError),
}

impl From<reqwest::Error> for NetError {
    fn from(e: reqwest::Error) -> Self {
        if e.is_connect() || e.is_timeout() {
            NetError::Offline
        } else {
            NetError::Http(e.to_string())
        }
    }
}

pub struct Podcasts {
    store: Arc<Store>,
    http: reqwest::Client,
    search_base: String,
}

impl Podcasts {
    pub fn new(store: Arc<Store>, http: reqwest::Client) -> Self {
        Podcasts { store, http, search_base: "https://itunes.apple.com".into() }
    }

    pub fn with_search_base(mut self, base: String) -> Self {
        self.search_base = base;
        self
    }

    pub fn store(&self) -> &Arc<Store> {
        &self.store
    }

    async fn get(&self, req: reqwest::RequestBuilder) -> Result<Vec<u8>, NetError> {
        let resp = req.send().await?;
        let status = resp.status();
        if !status.is_success() {
            return Err(NetError::Status(status.as_u16()));
        }
        Ok(resp.bytes().await?.to_vec())
    }

    pub async fn search(&self, term: &str, country: &str) -> Result<Vec<SearchHit>, NetError> {
        let req = self.http.get(format!("{}/search", self.search_base)).query(&[
            ("media", "podcast"),
            ("entity", "podcast"),
            ("limit", "30"),
            ("term", term),
            ("country", country),
        ]);
        parse_search(&self.get(req).await?)
    }

    async fn fetch(&self, feed_url: &str) -> Result<ParsedFeed, NetError> {
        let body = self.get(self.http.get(feed_url)).await?;
        Ok(parse_feed(&body, feed_url)?)
    }

    pub async fn refresh(&self, feed_url: &str) -> Result<Show, NetError> {
        let feed = self.fetch(feed_url).await?;
        self.store.upsert_feed(&feed)?;
        self.stored(&feed.show.id)
    }

    /// El programa tal como está en la base (con `subscribed` y carátula reales).
    fn stored(&self, id: &str) -> Result<Show, NetError> {
        self.store
            .show(id)?
            .ok_or_else(|| NetError::Http("the show is not in the database after saving it".into()))
    }

    pub async fn subscribe(&self, hit: &SearchHit) -> Result<Show, NetError> {
        let mut feed = self.fetch(&hit.feed_url).await?;
        if feed.show.artwork_url.is_none() {
            feed.show.artwork_url = hit.artwork_url.clone();
        }
        self.store.upsert_feed(&feed)?;
        self.store.set_subscribed(&feed.show.id, true)?;
        self.stored(&feed.show.id)
    }

    /// Refresca los suscritos cuya última actualización es más antigua que
    /// `max_age`. Los errores se ignoran: se conservan los datos anteriores.
    pub async fn refresh_stale(&self, max_age: Duration) {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
        let Ok(shows) = self.store.subscribed_shows() else { return };
        for s in shows.into_iter().filter(|s| now - s.updated_at >= max_age.as_secs() as i64) {
            let _ = self.refresh(&s.feed_url).await;
        }
    }
}

impl UrlResolver for Store {
    fn resolve(&self, id: &str) -> Option<ResolvedAudio> {
        let ep = self.episode(episode_of(id)?).ok()??;
        Some(ResolvedAudio { url: ep.audio_url, duration_hint: ep.duration })
    }
}
