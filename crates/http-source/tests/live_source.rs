mod support;

use http_source::{LiveSource, ResolvedAudio, UrlResolver, LIVE_SEGMENT};
use player::decode::Codec;
use player::source::{PreparedTrack, SourceError, TrackSource};
use player::test_support::silent_mp3;
use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use support::*;

const METAINT: usize = 8192;
/// 700 frames de 1152 muestras a 44,1 kHz: ~18 s, más de tres segmentos de 5 s.
const FRAMES: usize = 700;

struct Map(HashMap<String, String>);
impl UrlResolver for Map {
    fn resolve(&self, id: &str) -> Option<ResolvedAudio> {
        self.0.get(id).map(|u| ResolvedAudio { url: u.clone(), duration_hint: None })
    }
}

fn source(addr: std::net::SocketAddr, path: &str) -> LiveSource {
    let map = HashMap::from([("r".to_string(), format!("http://{addr}{path}"))]);
    LiveSource::new(reqwest::Client::new(), Arc::new(Map(map)), tokio::runtime::Handle::current())
        .with_retry_delay(Duration::from_millis(10))
}

async fn prepare(s: &LiveSource) -> Result<PreparedTrack, SourceError> {
    s.prepare(&"r".to_string()).await
}

#[tokio::test]
async fn live_mp3_yields_segments_with_title() {
    let body = icy_body(&silent_mp3(FRAMES), METAINT, "Artista - Tema");
    let (route, _) = stream("audio/mpeg", Some(METAINT), &body, vec![None]);
    let (addr, _) = serve(vec![("/live", route)]).await;
    let s = source(addr, "/live");
    let t = prepare(&s).await.unwrap();
    assert!(t.live);
    assert_eq!(t.duration, Duration::ZERO);
    assert_eq!(t.segment_durations, vec![LIVE_SEGMENT]);
    assert_eq!(t.init.codec, Codec::Mp3);
    assert_eq!(t.init.sample_rate, 44100);
    let mut prev_end = 0;
    for i in 0..3 {
        let d = s.segment_timed(&t, i).await.unwrap();
        assert!(d.frames.len() >= 190, "segmento {i}: {} frames", d.frames.len());
        assert_eq!(d.start_time, Some(prev_end), "segmento {i} continuo");
        prev_end += d.frames.len() as u64 * 1152;
        if i == 0 {
            assert_eq!(d.title.as_deref(), Some("Artista - Tema"));
        } else {
            assert_eq!(d.title, None, "el título no cambió");
        }
    }
}

#[tokio::test]
async fn live_without_icy_plays() {
    let (route, _) = stream("audio/mpeg", None, &silent_mp3(FRAMES), vec![None]);
    let (addr, _) = serve(vec![("/live", route)]).await;
    let s = source(addr, "/live");
    let t = prepare(&s).await.unwrap();
    let d = s.segment_timed(&t, 0).await.unwrap();
    assert!(d.frames.len() >= 190);
    assert_eq!(d.title, None);
}

#[tokio::test]
async fn live_resolves_pls() {
    let (route, _) = stream("audio/mpeg", None, &silent_mp3(FRAMES), vec![None]);
    let pls = "[playlist]\nNumberOfEntries=1\nFile1=/live\n";
    let (addr, _) = serve(vec![("/radio.pls", text("audio/x-scpls", pls)), ("/live", route)]).await;
    let s = source(addr, "/radio.pls");
    let t = prepare(&s).await.unwrap();
    assert!(!s.segment_timed(&t, 0).await.unwrap().frames.is_empty());
}

#[tokio::test]
async fn live_rejects_hls() {
    let m3u8 = "#EXTM3U\n#EXT-X-VERSION:3\nseg.ts\n";
    let (addr, _) = serve(vec![("/h.m3u8", text("application/vnd.apple.mpegurl", m3u8))]).await;
    let s = source(addr, "/h.m3u8");
    assert!(matches!(prepare(&s).await, Err(SourceError::Format(_))));
}

#[tokio::test]
async fn live_rejects_ogg() {
    let (route, _) = stream("audio/ogg", None, b"OggS", vec![None]);
    let (addr, _) = serve(vec![("/o", route)]).await;
    let s = source(addr, "/o");
    assert!(matches!(prepare(&s).await, Err(SourceError::Format(_))));
}

#[tokio::test]
async fn live_404_unavailable() {
    let (addr, _) = serve(vec![]).await;
    let s = source(addr, "/nada");
    assert!(matches!(prepare(&s).await, Err(SourceError::Unavailable(_))));
}

#[tokio::test]
async fn live_reconnects_after_drop() {
    let body = icy_body(&silent_mp3(FRAMES), METAINT, "Artista - Tema");
    // La 1.ª conexión se corta tras ~100 KB (a mitad del segundo segmento); la 2.ª sirve entera.
    let (route, conns) = stream("audio/mpeg", Some(METAINT), &body, vec![Some(100_000), None]);
    let (addr, _) = serve(vec![("/live", route)]).await;
    let s = source(addr, "/live");
    let t = prepare(&s).await.unwrap();
    for i in 0..3 {
        let d = s.segment_timed(&t, i).await.unwrap();
        assert!(d.frames.len() >= 190, "segmento {i}");
        if i > 0 {
            assert_eq!(d.title, None, "mismo título tras reconectar");
        }
    }
    assert!(conns.load(Ordering::SeqCst) >= 2);
}

#[tokio::test]
async fn live_gives_up_after_retries() {
    let (route, conns) = stream("audio/mpeg", None, &silent_mp3(FRAMES), vec![Some(60_000), Some(0)]);
    let (addr, _) = serve(vec![("/live", route)]).await;
    let s = source(addr, "/live");
    let t = prepare(&s).await.unwrap();
    let r = tokio::time::timeout(Duration::from_secs(15), s.segment_timed(&t, 0)).await.expect("no se cuelga");
    // 60 KB son ~143 frames (< 5 s): hace falta reconectar, y todas las reconexiones fallan.
    assert_eq!(r.err(), Some(SourceError::Unavailable("the station is not responding".into())));
    assert_eq!(conns.load(Ordering::SeqCst), 1 + http_source::RECONNECTS as usize);
}

#[tokio::test]
async fn live_failed_track_does_not_reconnect_again() {
    let (route, conns) = stream("audio/mpeg", None, &silent_mp3(FRAMES), vec![Some(60_000), Some(0)]);
    let (addr, _) = serve(vec![("/live", route)]).await;
    let s = source(addr, "/live");
    let t = prepare(&s).await.unwrap();
    let first = tokio::time::timeout(Duration::from_secs(15), s.segment_timed(&t, 0)).await.expect("no se cuelga");
    assert!(first.is_err());
    let after = conns.load(Ordering::SeqCst);
    for i in [0, 1] {
        let r = s.segment_timed(&t, i).await;
        assert_eq!(r.err(), Some(SourceError::Unavailable("the station is not responding".into())));
    }
    assert_eq!(conns.load(Ordering::SeqCst), after, "no debe volver a conectar");
}

#[tokio::test]
async fn m3u_url_serving_audio_is_streamed() {
    let (route, _) = stream("audio/mpeg", None, &silent_mp3(FRAMES), vec![None]);
    let (addr, _) = serve(vec![("/radio.m3u", route)]).await;
    let s = source(addr, "/radio.m3u");
    let t = prepare(&s).await.unwrap();
    assert!(s.segment_timed(&t, 0).await.unwrap().frames.len() >= 190);
}

#[tokio::test]
async fn huge_playlist_is_rejected() {
    let big = format!("[playlist]\n{}File1=/live\n", "# relleno\n".repeat(10_000));
    assert!(big.len() > 64 * 1024);
    let (addr, _) = serve(vec![("/big.pls", text("audio/x-scpls", &big))]).await;
    let s = source(addr, "/big.pls");
    let r = tokio::time::timeout(Duration::from_secs(15), prepare(&s)).await.expect("no se cuelga");
    assert!(matches!(r, Err(SourceError::Format(_))), "{:?}", r.err());
}

#[tokio::test]
async fn live_transient_statuses_are_network_errors() {
    let (addr, _) = serve(vec![("/s429", status(429)), ("/s408", status(408)), ("/s503", status(503))]).await;
    for (path, code) in [("/s429", 429), ("/s408", 408), ("/s503", 503)] {
        let s = source(addr, path);
        assert_eq!(prepare(&s).await.err(), Some(SourceError::Network(format!("HTTP {code}"))), "{path}");
    }
}

#[tokio::test]
async fn live_client_error_is_unavailable_with_code() {
    let (addr, _) = serve(vec![("/s403", status(403))]).await;
    let s = source(addr, "/s403");
    assert_eq!(prepare(&s).await.err(), Some(SourceError::Unavailable("HTTP 403".into())));
}

#[tokio::test]
async fn live_empty_playlist_is_format_error() {
    let (addr, _) = serve(vec![("/e.m3u", text("audio/x-mpegurl", "#EXTM3U\n# vacía\n"))]).await;
    let s = source(addr, "/e.m3u");
    assert_eq!(prepare(&s).await.err(), Some(SourceError::Format("playlist without streams".into())));
}

#[tokio::test]
async fn live_too_many_list_hops_is_format_error() {
    let paths: Vec<String> = (0..10).map(|i| format!("/l{i}.pls")).collect();
    let routes: Vec<(&str, Route)> = paths
        .iter()
        .enumerate()
        .map(|(i, p)| (p.as_str(), text("audio/x-scpls", &format!("[playlist]\nNumberOfEntries=1\nFile1=/l{}.pls\n", i + 1))))
        .collect();
    let (addr, _) = serve(routes).await;
    let s = source(addr, "/l0.pls");
    assert_eq!(prepare(&s).await.err(), Some(SourceError::Format("too many playlist hops".into())));
}
