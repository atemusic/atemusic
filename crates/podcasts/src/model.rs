use sha2::{Digest, Sha256};
use std::time::Duration;

/// Prefijo de los ids de pista que identifican episodios de podcast en la cola.
pub const TRACK_PREFIX: &str = "ep:";

#[derive(Debug, Clone, PartialEq)]
pub struct Show {
    pub id: String,
    pub feed_url: String,
    pub title: String,
    pub author: String,
    pub description: String,
    pub artwork_url: Option<String>,
    pub subscribed: bool,
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Episode {
    pub id: String,
    pub show_id: String,
    pub guid: Option<String>,
    pub title: String,
    pub published_at: i64,
    pub duration: Option<Duration>,
    pub audio_url: String,
    pub mime: Option<String>,
    pub artwork_url: Option<String>,
    pub description: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Progress {
    pub position: Duration,
    pub played: bool,
}

fn hash16(s: &str) -> String {
    let digest = Sha256::digest(s.as_bytes());
    digest.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// Id estable de un programa: 16 hex del sha256 de la URL del feed.
pub fn show_id(feed_url: &str) -> String {
    hash16(feed_url)
}

/// Id estable de un episodio: sha256 de `show_id \n (guid | audio_url)`.
pub fn episode_id(show_id: &str, guid: Option<&str>, audio_url: &str) -> String {
    hash16(&format!("{show_id}\n{}", guid.unwrap_or(audio_url)))
}

pub fn track_id(episode_id: &str) -> String {
    format!("{TRACK_PREFIX}{episode_id}")
}

pub fn episode_of(track_id: &str) -> Option<&str> {
    track_id.strip_prefix(TRACK_PREFIX)
}
