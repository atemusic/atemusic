//! Contrato de la fuente de pistas que usa el motor (Apple Music o un fake).

use crate::fmp4::InitInfo;
use std::time::Duration;

/// Adam-id del catálogo.
pub type TrackId = String;

pub struct PreparedTrack {
    pub id: TrackId,
    pub duration: Duration,
    pub init: InitInfo,
    /// En directo, `duration` es `ZERO` y aquí va un único valor: la duración nominal
    /// de cada segmento.
    pub segment_durations: Vec<Duration>,
    /// Pista en directo: sin final, sin seek ni precarga.
    pub live: bool,
    /// Estado opaco de la fuente (sesión DRM, playlist…).
    pub handle: Box<dyn std::any::Any + Send + Sync>,
}

/// Frames AAC de un segmento y, si el fragmento lo trae, su `baseMediaDecodeTime`
/// (`tfdt`) en unidades de `InitInfo::timescale`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SegmentData {
    pub frames: Vec<Vec<u8>>,
    pub start_time: Option<u64>,
    /// Título del stream, solo cuando cambió en este segmento.
    pub title: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SourceError {
    #[error("network: {0}")]
    Network(String),
    #[error("authentication: {0}")]
    Auth(String),
    #[error("DRM: {0}")]
    Drm(String),
    #[error("format: {0}")]
    Format(String),
    #[error("unavailable: {0}")]
    Unavailable(String),
}

impl SourceError {
    /// Solo los fallos de red se reintentan (en el motor).
    pub fn is_retryable(&self) -> bool {
        matches!(self, SourceError::Network(_))
    }
}

#[async_trait::async_trait]
pub trait TrackSource: Send + Sync {
    async fn prepare(&self, id: &TrackId) -> Result<PreparedTrack, SourceError>;
    /// Frames AAC ya descifrados del segmento `index`.
    async fn segment(&self, track: &PreparedTrack, index: usize) -> Result<Vec<Vec<u8>>, SourceError>;
    /// Como `segment`, con el `tfdt`. El motor usa este; por defecto sin tiempo.
    async fn segment_timed(&self, track: &PreparedTrack, index: usize) -> Result<SegmentData, SourceError> {
        Ok(SegmentData { frames: self.segment(track, index).await?, start_time: None, title: None })
    }
    async fn release(&self, track: PreparedTrack);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_network_is_retryable() {
        assert!(SourceError::Network("x".into()).is_retryable());
        for e in [
            SourceError::Auth(String::new()),
            SourceError::Drm(String::new()),
            SourceError::Format(String::new()),
            SourceError::Unavailable(String::new()),
        ] {
            assert!(!e.is_retryable());
        }
    }
}
