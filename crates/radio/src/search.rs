//! Parseo de la respuesta de búsqueda de radio-browser.info.
use crate::model::{Station, StationSource};
use crate::service::RadioError;
use serde::Deserialize;

#[derive(Deserialize)]
struct Raw {
    stationuuid: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    url_resolved: String,
    #[serde(default)]
    homepage: String,
    #[serde(default)]
    favicon: String,
    #[serde(default)]
    codec: String,
    #[serde(default)]
    bitrate: u32,
    #[serde(default)]
    countrycode: String,
    #[serde(default)]
    hls: u8,
}

fn non_empty(s: &str) -> Option<String> {
    let s = s.trim();
    (!s.is_empty()).then(|| s.to_string())
}

/// Emisoras reproducibles: sin HLS y solo MP3, AAC o AAC+.
pub fn parse_search(json: &[u8]) -> Result<Vec<Station>, RadioError> {
    let raw: Vec<Raw> = serde_json::from_slice(json).map_err(|e| RadioError::Json(e.to_string()))?;
    Ok(raw
        .into_iter()
        .filter(|r| r.hls != 1 && matches!(r.codec.trim().to_ascii_uppercase().as_str(), "MP3" | "AAC" | "AAC+"))
        .filter_map(|r| {
            let url = non_empty(&r.url_resolved).or_else(|| non_empty(&r.url))?;
            Some(Station {
                id: r.stationuuid,
                name: r.name.trim().to_string(),
                url,
                homepage: non_empty(&r.homepage),
                favicon_url: non_empty(&r.favicon),
                codec: non_empty(&r.codec),
                bitrate: (r.bitrate > 0).then_some(r.bitrate),
                country: non_empty(&r.countrycode),
                source: StationSource::RadioBrowser,
                favorite: false,
                added_at: 0,
            })
        })
        .collect())
}
