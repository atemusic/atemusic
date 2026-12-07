//! Fuente que reparte las pistas por el prefijo de su id (p. ej. `ep:` → podcasts).

use crate::source::{PreparedTrack, SegmentData, SourceError, TrackId, TrackSource};
use std::sync::Arc;

pub struct RouterSource {
    default: Arc<dyn TrackSource>,
    routes: Vec<(&'static str, Arc<dyn TrackSource>)>,
}

impl RouterSource {
    pub fn new(default: Arc<dyn TrackSource>) -> Self {
        RouterSource { default, routes: Vec::new() }
    }

    pub fn route(mut self, prefix: &'static str, source: Arc<dyn TrackSource>) -> Self {
        self.routes.push((prefix, source));
        self
    }

    fn pick(&self, id: &str) -> &Arc<dyn TrackSource> {
        self.routes.iter().find(|(p, _)| id.starts_with(p)).map_or(&self.default, |(_, s)| s)
    }
}

#[async_trait::async_trait]
impl TrackSource for RouterSource {
    async fn prepare(&self, id: &TrackId) -> Result<PreparedTrack, SourceError> {
        self.pick(id).prepare(id).await
    }

    async fn segment(&self, track: &PreparedTrack, index: usize) -> Result<Vec<Vec<u8>>, SourceError> {
        self.pick(&track.id).segment(track, index).await
    }

    async fn segment_timed(&self, track: &PreparedTrack, index: usize) -> Result<SegmentData, SourceError> {
        self.pick(&track.id).segment_timed(track, index).await
    }

    async fn release(&self, track: PreparedTrack) {
        let s = self.pick(&track.id).clone();
        s.release(track).await
    }
}
