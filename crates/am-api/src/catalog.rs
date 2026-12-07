//! Catálogo de Apple Music: búsqueda y detalle de álbum, playlist y artista.
use std::collections::HashSet;

use serde_json::Value;

use crate::client::AppleMusicClient;
use crate::error::ApiError;
use crate::models::*;

pub(crate) const MAX_PAGES: usize = 100;
/// Máximo de ids por petición `GET /catalog/{sf}/songs?ids=…`.
pub const SONGS_BATCH: usize = 300;

impl AppleMusicClient {
    pub async fn search(&self, sf: &str, term: &str, limit: u32) -> Result<SearchResults, ApiError> {
        let mut url = self.catalog_url(sf, &["search"])?;
        url.query_pairs_mut()
            .append_pair("term", term)
            .append_pair("types", "songs,albums,artists,playlists")
            .append_pair("include", "artists,albums")
            .append_pair("limit", &limit.to_string());
        Ok(parse_search(&self.get_json(url.as_str()).await?))
    }

    /// Canción suelta del catálogo. Un 404 da `Ok(None)`.
    pub async fn song(&self, sf: &str, id: &str) -> Result<Option<Song>, ApiError> {
        let mut url = self.catalog_url(sf, &["songs", id])?;
        url.query_pairs_mut().append_pair("include", "artists,albums");
        let Some(v) = self.get_json_optional(url.as_str()).await? else {
            return Ok(None);
        };
        let doc = v.pointer("/data/0").ok_or_else(|| ApiError::Parse("missing data[0]".into()))?;
        Ok(Some(parse_song(doc)))
    }

    /// Canciones del catálogo por ids, en lotes de como mucho [`SONGS_BATCH`]. Los ids que no
    /// existen no aparecen en el resultado.
    pub async fn songs(&self, sf: &str, ids: &[String]) -> Result<Vec<Song>, ApiError> {
        let mut out = Vec::with_capacity(ids.len());
        for chunk in ids.chunks(SONGS_BATCH) {
            let mut url = self.catalog_url(sf, &["songs"])?;
            url.query_pairs_mut().append_pair("ids", &chunk.join(",")).append_pair("include", "artists,albums");
            out.extend(data_items(Some(&self.get_json(url.as_str()).await?), parse_song));
        }
        Ok(out)
    }

    pub async fn album(&self, sf: &str, id: &str) -> Result<(Album, Vec<Song>), ApiError> {
        let mut url = self.catalog_url(sf, &["albums", id])?;
        url.query_pairs_mut().append_pair("include", "tracks,artists").append_pair("include[songs]", "artists,albums");
        let (doc, node) = self.detail(url, "tracks").await?;
        let songs = self.collect(node, parse_song).await?;
        Ok((parse_album(&doc), songs))
    }

    pub async fn playlist(&self, sf: &str, id: &str) -> Result<(Playlist, Vec<Song>), ApiError> {
        let (doc, node) = self.detail(self.catalog_url(sf, &["playlists", id])?, "tracks").await?;
        let songs = self.collect(node, parse_song).await?;
        Ok((parse_playlist(&doc), songs))
    }

    pub async fn artist(&self, sf: &str, id: &str) -> Result<(Artist, Vec<Album>), ApiError> {
        let mut url = self.catalog_url(sf, &["artists", id])?;
        url.query_pairs_mut().append_pair("include", "albums");
        let (doc, node) = self.detail_url(url.as_str(), "albums").await?;
        let albums = self.collect(node, parse_album).await?;
        Ok((parse_artist(&doc), albums))
    }

    /// Artista del catálogo cuyo nombre coincide exactamente (sin distinguir mayúsculas) con
    /// `name` entre los 5 primeros resultados; `None` si ninguno coincide (fallback de «Ir al artista»).
    pub async fn artist_by_name(&self, sf: &str, name: &str) -> Result<Option<Artist>, ApiError> {
        let mut url = self.catalog_url(sf, &["search"])?;
        url.query_pairs_mut().append_pair("term", name).append_pair("types", "artists").append_pair("limit", "5");
        let wanted = name.trim().to_lowercase();
        Ok(parse_search(&self.get_json(url.as_str()).await?)
            .artists
            .into_iter()
            .find(|a| a.name.trim().to_lowercase() == wanted))
    }

    /// Álbum del catálogo cuyo nombre coincide exactamente (sin distinguir mayúsculas) con `album`
    /// entre los 5 primeros resultados y, si `artist` no está vacío, también su artista; `None` si
    /// ninguno coincide (fallback de «Ir al álbum»).
    pub async fn album_by_name(&self, sf: &str, album: &str, artist: &str) -> Result<Option<Album>, ApiError> {
        let mut url = self.catalog_url(sf, &["search"])?;
        url.query_pairs_mut().append_pair("term", album).append_pair("types", "albums").append_pair("limit", "5");
        let wanted = album.trim().to_lowercase();
        let wanted_artist = artist.trim().to_lowercase();
        Ok(parse_search(&self.get_json(url.as_str()).await?).albums.into_iter().find(|a| {
            a.name.trim().to_lowercase() == wanted
                && (wanted_artist.is_empty() || a.artist_name.trim().to_lowercase() == wanted_artist)
        }))
    }

    /// `{api}/catalog/{sf}/{segments…}` con cada segmento codificado.
    pub(crate) fn catalog_url(&self, sf: &str, segments: &[&str]) -> Result<reqwest::Url, ApiError> {
        let mut url = self.api_url("/catalog")?;
        url.path_segments_mut()
            .map_err(|_| ApiError::Parse("invalid base URL".into()))?
            .push(sf)
            .extend(segments);
        Ok(url)
    }

    async fn detail(&self, url: reqwest::Url, rel: &str) -> Result<(Value, Value), ApiError> {
        self.detail_url(url.as_str(), rel).await
    }

    /// `data[0]` del recurso y su relación `rel` (`{data, next}`).
    pub(crate) async fn detail_url(&self, url: &str, rel: &str) -> Result<(Value, Value), ApiError> {
        let v = self.get_json(url).await?;
        let doc = v
            .pointer("/data/0")
            .cloned()
            .ok_or_else(|| ApiError::Parse("missing data[0]".into()))?;
        let node = doc.pointer(&format!("/relationships/{rel}")).cloned().unwrap_or(Value::Null);
        Ok((doc, node))
    }

    /// Elementos de la primera página (`node`) y de las siguientes vía `next`.
    pub(crate) async fn collect<T>(&self, node: Value, f: impl Fn(&Value) -> T) -> Result<Vec<T>, ApiError> {
        let mut out = data_items(Some(&node), &f);
        if let Some(next) = node.get("next").and_then(Value::as_str) {
            let url = self.resolve(next)?;
            out.extend(self.paginate_url(url, |p| data_items(Some(p), &f)).await?);
        }
        Ok(out)
    }

    /// Sigue `next` (relativo al host de la API) desde `first_path` (relativo a la base de la API).
    /// Se detiene si `next` se repite o tras 100 páginas.
    pub(crate) async fn paginate<T>(
        &self,
        first_path: &str,
        extract: impl Fn(&Value) -> Vec<T>,
    ) -> Result<Vec<T>, ApiError> {
        let first = self.api_url(first_path)?.to_string();
        self.paginate_url(first, extract).await
    }

    pub(crate) async fn paginate_url<T>(
        &self,
        first: String,
        extract: impl Fn(&Value) -> Vec<T>,
    ) -> Result<Vec<T>, ApiError> {
        self.paginate_url_max(first, MAX_PAGES, extract).await
    }

    /// Como [`paginate_url`](Self::paginate_url) con un máximo de páginas propio.
    pub(crate) async fn paginate_url_max<T>(
        &self,
        first: String,
        max_pages: usize,
        extract: impl Fn(&Value) -> Vec<T>,
    ) -> Result<Vec<T>, ApiError> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        // Apple no conserva `limit` en `next` (vuelve a 25 por página): se reaplica en cada página.
        let limit = reqwest::Url::parse(&first)
            .ok()
            .and_then(|u| u.query_pairs().find(|(k, _)| k == "limit").map(|(_, v)| v.into_owned()));
        let mut url = first;
        for _ in 0..max_pages {
            if !seen.insert(url.clone()) {
                break;
            }
            let page = self.get_json(&url).await?;
            out.extend(extract(&page));
            match page.get("next").and_then(Value::as_str) {
                Some(n) => url = with_limit(self.resolve(n)?, limit.as_deref()),
                None => break,
            }
        }
        Ok(out)
    }
}

/// Añade `limit` a `url` si no lo trae ya.
fn with_limit(url: String, limit: Option<&str>) -> String {
    let Some(limit) = limit else { return url };
    match reqwest::Url::parse(&url) {
        Ok(mut u) if !u.query_pairs().any(|(k, _)| k == "limit") => {
            u.query_pairs_mut().append_pair("limit", limit);
            u.to_string()
        }
        _ => url,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use am_auth::{AuthError, DevToken, DeveloperTokenProvider, UserSession};
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use crate::{AppleMusicClient, Endpoints};

    struct T;
    #[async_trait::async_trait]
    impl DeveloperTokenProvider for T {
        async fn token(&self) -> Result<DevToken, AuthError> {
            Ok(DevToken { jwt: "j".into(), expires_at: i64::MAX })
        }
    }

    #[tokio::test]
    async fn paginate_stops_on_repeated_next() {
        let s = MockServer::start().await;
        let page = r#"{"data":[{"id":"1"}],"next":"/v1/loop?offset=1"}"#;
        Mock::given(method("GET"))
            .and(path("/v1/loop"))
            .respond_with(ResponseTemplate::new(200).set_body_raw(page, "application/json"))
            .expect(1)
            .mount(&s)
            .await;
        let c = AppleMusicClient::new(
            reqwest::Client::new(),
            Arc::new(T),
            UserSession { media_user_token: "m".into() },
        )
        .with_endpoints(Endpoints { api: format!("{}/v1", s.uri()), play: s.uri(), ..Default::default() });
        let out = c
            .paginate("/loop?offset=1", |v| {
                v["data"].as_array().unwrap().iter().map(|d| d["id"].as_str().unwrap().to_string()).collect()
            })
            .await
            .unwrap();
        assert_eq!(out, vec!["1"]);
    }

    #[tokio::test]
    async fn paginate_keeps_limit_on_next_pages() {
        let s = MockServer::start().await;
        let p1 = r#"{"data":[{"id":"1"}],"next":"/v1/lib?offset=1"}"#;
        let p2 = r#"{"data":[{"id":"2"}]}"#;
        Mock::given(method("GET"))
            .and(path("/v1/lib"))
            .and(wiremock::matchers::query_param("limit", "100"))
            .and(wiremock::matchers::query_param("offset", "1"))
            .respond_with(ResponseTemplate::new(200).set_body_raw(p2, "application/json"))
            .expect(1)
            .mount(&s)
            .await;
        Mock::given(method("GET"))
            .and(path("/v1/lib"))
            .and(wiremock::matchers::query_param("limit", "100"))
            .respond_with(ResponseTemplate::new(200).set_body_raw(p1, "application/json"))
            .mount(&s)
            .await;
        let c = AppleMusicClient::new(
            reqwest::Client::new(),
            Arc::new(T),
            UserSession { media_user_token: "m".into() },
        )
        .with_endpoints(Endpoints { api: format!("{}/v1", s.uri()), play: s.uri(), ..Default::default() });
        let out = c
            .paginate("/lib?limit=100", |v| {
                v["data"].as_array().unwrap().iter().map(|d| d["id"].as_str().unwrap().to_string()).collect()
            })
            .await
            .unwrap();
        assert_eq!(out, vec!["1", "2"]);
    }
}
