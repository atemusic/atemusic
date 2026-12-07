use player::decode::Codec;
use player::fmp4::InitInfo;
use player::router::RouterSource;
use player::source::{PreparedTrack, SourceError, TrackId, TrackSource};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Registra `(operación, id)` de cada llamada que recibe.
#[derive(Default)]
struct Rec(Mutex<Vec<(&'static str, String)>>);

impl Rec {
    fn calls(&self) -> Vec<(&'static str, String)> {
        self.0.lock().unwrap().clone()
    }
}

#[async_trait::async_trait]
impl TrackSource for Rec {
    async fn prepare(&self, id: &TrackId) -> Result<PreparedTrack, SourceError> {
        self.0.lock().unwrap().push(("prepare", id.clone()));
        Ok(PreparedTrack {
            id: id.clone(),
            duration: Duration::from_secs(1),
            init: InitInfo::plain(Codec::Mp3, vec![], 44100, 2),
            segment_durations: vec![Duration::from_secs(1)],
            live: false,
            handle: Box::new(()),
        })
    }
    async fn segment(&self, t: &PreparedTrack, _i: usize) -> Result<Vec<Vec<u8>>, SourceError> {
        self.0.lock().unwrap().push(("segment", t.id.clone()));
        Ok(vec![])
    }
    async fn release(&self, t: PreparedTrack) {
        self.0.lock().unwrap().push(("release", t.id));
    }
}

#[test]
fn router_dispatches_by_prefix() {
    tokio::runtime::Builder::new_current_thread().build().unwrap().block_on(run());
}

async fn run() {
    let (default, ep) = (Arc::new(Rec::default()), Arc::new(Rec::default()));
    let router = RouterSource::new(default.clone()).route("ep:", ep.clone());
    for id in ["123", "ep:abc"] {
        let t = router.prepare(&id.to_string()).await.unwrap();
        router.segment_timed(&t, 0).await.unwrap();
        router.release(t).await;
    }
    let want = |id: &str| vec![("prepare", id.to_string()), ("segment", id.to_string()), ("release", id.to_string())];
    assert_eq!(ep.calls(), want("ep:abc"));
    assert_eq!(default.calls(), want("123"));
}
