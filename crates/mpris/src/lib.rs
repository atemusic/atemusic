pub mod map;

/// Metadatos de una pista para `xesam:*` y `mpris:artUrl`.
#[derive(Debug, Clone, PartialEq)]
pub struct TrackInfo {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub art_url: Option<String>,
}

pub trait MetadataSource: Send + Sync {
    fn meta(&self, id: &str) -> Option<TrackInfo>;
}

/// Sin metadatos: solo se publica el id de la pista.
pub struct IdOnly;

impl MetadataSource for IdOnly {
    fn meta(&self, _id: &str) -> Option<TrackInfo> {
        None
    }
}

#[cfg(feature = "library")]
pub mod library_meta;

mod server;
pub use server::{MprisError, MprisServer};
