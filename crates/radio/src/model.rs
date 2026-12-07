use sha2::{Digest, Sha256};

/// Prefijo de los ids de pista que identifican emisoras en la cola.
pub const TRACK_PREFIX: &str = "radio:";

/// De dónde viene la emisora.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StationSource {
    RadioBrowser,
    Url,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Station {
    pub id: String,
    pub name: String,
    pub url: String,
    pub homepage: Option<String>,
    pub favicon_url: Option<String>,
    pub codec: Option<String>,
    pub bitrate: Option<u32>,
    pub country: Option<String>,
    pub source: StationSource,
    pub favorite: bool,
    pub added_at: i64,
}

/// Id estable de una emisora dada por URL: 16 hex del sha256 de la URL.
pub fn url_station_id(url: &str) -> String {
    let digest = Sha256::digest(url.as_bytes());
    digest.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

pub fn track_id(station_id: &str) -> String {
    format!("{TRACK_PREFIX}{station_id}")
}

pub fn station_of(track_id: &str) -> Option<&str> {
    track_id.strip_prefix(TRACK_PREFIX)
}
