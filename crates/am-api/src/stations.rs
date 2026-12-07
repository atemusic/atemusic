//! Stations (radio): emisora de una canción o artista y lotes de `next-tracks`.
//! Hechos verificados en `docs/plans/2026-12-02-stations-findings.md`.
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::client::AppleMusicClient;
use crate::error::ApiError;
use crate::models::{artwork, parse_song, Artwork, Song};

/// Station de Apple Music (`ra.{…}`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Station {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub is_live: bool,
    pub artwork: Option<Artwork>,
}

/// Convierte un recurso `stations`; otros tipos dan `None`.
pub(crate) fn parse_station(v: &Value) -> Option<Station> {
    if v.get("type").and_then(Value::as_str)? != "stations" {
        return None;
    }
    let text = |ptr: &str| v.pointer(ptr).and_then(Value::as_str).unwrap_or_default().to_string();
    Some(Station {
        id: v.get("id").and_then(Value::as_str)?.to_string(),
        name: text("/attributes/name"),
        kind: text("/attributes/kind"),
        is_live: v.pointer("/attributes/isLive").and_then(Value::as_bool).unwrap_or(false),
        artwork: artwork(v),
    })
}

/// Canciones (`type == "songs"`) de una página `{data:[…]}` de next-tracks.
pub fn parse_next_tracks(page: &Value) -> Vec<Song> {
    page.get("data")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter(|v| v.get("type").and_then(Value::as_str) == Some("songs"))
                .map(parse_song)
                .collect()
        })
        .unwrap_or_default()
}

impl AppleMusicClient {
    /// `GET /catalog/{sf}/songs/{id}/station`. Un 404 da `Ok(None)`.
    pub async fn station_of_song(&self, sf: &str, id: &str) -> Result<Option<Station>, ApiError> {
        self.station_of(sf, "songs", id).await
    }

    /// `GET /catalog/{sf}/artists/{id}/station`. Un 404 da `Ok(None)`.
    pub async fn station_of_artist(&self, sf: &str, id: &str) -> Result<Option<Station>, ApiError> {
        self.station_of(sf, "artists", id).await
    }

    /// `POST {amp}/me/stations/next-tracks/{station_id}`: siguiente lote (2 canciones). 403 da `NotSupported`.
    pub async fn next_tracks(&self, station_id: &str) -> Result<Vec<Song>, ApiError> {
        let mut url = reqwest::Url::parse(&format!("{}/me/stations/next-tracks", self.amp_base()))
            .map_err(|e| ApiError::Parse(format!("invalid URL: {e}")))?;
        url.path_segments_mut()
            .map_err(|_| ApiError::Parse("invalid base URL".into()))?
            .push(station_id);
        let page = self.post_json_with(url.as_str(), &json!({}), ApiError::NotSupported).await?;
        Ok(parse_next_tracks(&page))
    }

    async fn station_of(&self, sf: &str, kind: &str, id: &str) -> Result<Option<Station>, ApiError> {
        let url = self.catalog_url(sf, &[kind, id, "station"])?;
        let Some(v) = self.get_json_optional(url.as_str()).await? else {
            return Ok(None);
        };
        Ok(v.pointer("/data/0").and_then(parse_station))
    }
}
