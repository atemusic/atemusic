mod support;

use http_source::{PlainSource, ResolvedAudio, UrlResolver, CHUNK};
use player::decode::Codec;
use player::source::{PreparedTrack, SourceError, TrackSource};
use player::test_support::silent_mp3;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use support::*;

const AAC_FIXTURE: &[u8] = include_bytes!("../../player/tests/fixtures/sine440.aac");

/// El fixture dura ~1,045 s (45 frames), así que 30 copias son ~31,3 s: se repite y se
/// corta en un límite de frame ADTS a los 30 s justos (1292 frames de 1024 muestras).
fn aac_30s() -> Vec<u8> {
    let all = AAC_FIXTURE.repeat(30);
    let (mut pos, mut frames) = (0, 0);
    while frames < 30 * 44100 / 1024 && pos + 7 <= all.len() {
        assert!(all[pos] == 0xFF && all[pos + 1] & 0xF0 == 0xF0, "ADTS desalineado en {pos}");
        pos += ((all[pos + 3] as usize & 3) << 11) | ((all[pos + 4] as usize) << 3) | (all[pos + 5] as usize >> 5);
        frames += 1;
    }
    all[..pos].to_vec()
}

struct Map(HashMap<String, String>, Option<Duration>);
impl UrlResolver for Map {
    fn resolve(&self, id: &str) -> Option<ResolvedAudio> {
        self.0.get(id).map(|u| ResolvedAudio { url: u.clone(), duration_hint: self.1 })
    }
}

fn source(addr: std::net::SocketAddr, ids: &[(&str, &str)]) -> PlainSource {
    source_hint(addr, ids, None)
}

fn source_hint(addr: std::net::SocketAddr, ids: &[(&str, &str)], hint: Option<Duration>) -> PlainSource {
    let map = ids.iter().map(|(i, p)| (i.to_string(), format!("http://{addr}{p}"))).collect();
    PlainSource::new(reqwest::Client::new(), Arc::new(Map(map, hint)), tokio::runtime::Handle::current())
}

async fn prepare(s: &PlainSource, id: &str) -> Result<PreparedTrack, SourceError> {
    s.prepare(&id.to_string()).await
}

#[tokio::test]
async fn prepares_adts_aac() {
    let (addr, _) = serve(vec![("/a.aac", bytes(&aac_30s()))]).await;
    let s = source(addr, &[("a", "/a.aac")]);
    let t = prepare(&s, "a").await.unwrap();
    let d = t.duration.as_secs_f64();
    assert!((29.8..=30.2).contains(&d), "duración {d}");
    assert_eq!(t.segment_durations.len(), 3);
    assert_eq!(t.init.codec, Codec::Aac);
    assert_eq!(t.init.sample_rate, 44100);
    assert_eq!(t.init.channels, 2);
}

#[tokio::test]
async fn segments_in_order_cover_stream() {
    let (addr, _) = serve(vec![("/a.aac", bytes(&aac_30s()))]).await;
    let s = source(addr, &[("a", "/a.aac")]);
    let t = prepare(&s, "a").await.unwrap();
    let mut total = 0usize;
    let mut starts = vec![];
    for i in 0..3 {
        let d = s.segment_timed(&t, i).await.unwrap();
        total += d.frames.len();
        starts.push(d.start_time.unwrap());
    }
    let expected = 30.0 * 44100.0 / 1024.0;
    assert!((total as f64 - expected).abs() <= 2.0, "frames {total} vs {expected}");
    assert!((starts[1] as i64 - 441000).abs() <= 1024, "start {}", starts[1]);
}

#[tokio::test]
async fn segment_out_of_order_seeks() {
    let (addr, _) = serve(vec![("/a.aac", bytes(&aac_30s()))]).await;
    let s = source(addr, &[("a", "/a.aac")]);
    let t = prepare(&s, "a").await.unwrap();
    let d = s.segment_timed(&t, 2).await.unwrap();
    assert!((d.start_time.unwrap() as i64 - 882000).abs() <= 2 * 44100);
    assert!(!d.frames.is_empty());
}

#[tokio::test]
async fn prepares_silent_mp3() {
    let (addr, _) = serve(vec![("/a.mp3", bytes(&silent_mp3(1000)))]).await;
    let s = source(addr, &[("a", "/a.mp3")]);
    let t = prepare(&s, "a").await.unwrap();
    assert_eq!(t.init.codec, Codec::Mp3);
    assert!((t.duration.as_secs_f64() - 26.12).abs() <= 0.1, "{:?}", t.duration);
}

#[tokio::test]
async fn follows_redirects() {
    let (addr, _) = serve(vec![
        ("/r1", redirect("/r2")),
        ("/r2", redirect("/a.aac")),
        ("/a.aac", bytes(&aac_30s())),
    ])
    .await;
    let s = source(addr, &[("a", "/r1")]);
    let t = prepare(&s, "a").await.unwrap();
    let d = s.segment_timed(&t, 0).await.unwrap();
    assert!(!d.frames.is_empty());
}

#[tokio::test]
async fn server_without_range_still_plays() {
    let (addr, _) = serve(vec![("/a.aac", bytes_no_range(&aac_30s()))]).await;
    let s = source(addr, &[("a", "/a.aac")]);
    let t = prepare(&s, "a").await.unwrap();
    for i in [0, 2, 1] {
        let d = s.segment_timed(&t, i).await.unwrap();
        assert!(!d.frames.is_empty(), "segmento {i}");
    }
}

#[tokio::test]
async fn range_requests_are_bounded() {
    let (addr, ranges) = serve(vec![("/a.aac", bytes(&aac_30s()))]).await;
    let s = source(addr, &[("a", "/a.aac")]);
    let t = prepare(&s, "a").await.unwrap();
    for i in 0..3 {
        s.segment_timed(&t, i).await.unwrap();
    }
    let r = ranges.lock().unwrap();
    assert!(!r.is_empty());
    assert!(r.iter().all(|&(_, l)| l <= CHUNK), "{r:?}");
}

#[tokio::test]
async fn not_found_is_unavailable() {
    let (addr, _) = serve(vec![]).await;
    let s = source(addr, &[("a", "/nope.mp3")]);
    assert!(matches!(prepare(&s, "a").await, Err(SourceError::Unavailable(_))));
}

#[tokio::test]
async fn unknown_id_is_unavailable() {
    let (addr, _) = serve(vec![]).await;
    let s = source(addr, &[]);
    assert!(matches!(prepare(&s, "zzz").await, Err(SourceError::Unavailable(_))));
}


#[tokio::test]
async fn out_of_order_neighbours_do_not_seek() {
    let (addr, ranges) = serve(vec![("/a.aac", bytes(&aac_30s()))]).await;
    // Referencia: en orden 0, 1.
    let s = source(addr, &[("a", "/a.aac")]);
    let t = prepare(&s, "a").await.unwrap();
    let r0 = s.segment_timed(&t, 0).await.unwrap();
    let r1 = s.segment_timed(&t, 1).await.unwrap();
    // Fuente nueva: primero 1, luego 0.
    let s2 = source(addr, &[("a", "/a.aac")]);
    let t2 = prepare(&s2, "a").await.unwrap();
    let after_prepare = ranges.lock().unwrap().len();
    let o1 = s2.segment_timed(&t2, 1).await.unwrap();
    let o0 = s2.segment_timed(&t2, 0).await.unwrap();
    assert_eq!(o0.frames, r0.frames);
    assert_eq!(o1.frames, r1.frames);
    assert_eq!(o0.start_time, Some(0));
    let starts: Vec<u64> = ranges.lock().unwrap()[after_prepare..].iter().map(|r| r.0).collect();
    assert!(starts.windows(2).all(|w| w[0] <= w[1]), "rangos hacia atrás: {starts:?}");
}

#[tokio::test]
async fn error_mid_segment_retry_restarts_segment() {
    let data = aac_30s();
    // Desarmado durante `prepare` (el sondeo ADTS ya pide rangos lejanos); se arma después.
    let armed = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let (addr, _) = serve(vec![
        ("/ok.aac", bytes(&data)),
        ("/flaky.aac", flaky(&data, CHUNK as usize, armed.clone())),
    ])
    .await;
    let good = source(addr, &[("a", "/ok.aac")]);
    let tg = prepare(&good, "a").await.unwrap();
    let expected = good.segment_timed(&tg, 0).await.unwrap();
    let s = source(addr, &[("a", "/flaky.aac")]);
    let t = prepare(&s, "a").await.unwrap();
    armed.store(false, std::sync::atomic::Ordering::SeqCst);
    assert!(matches!(s.segment_timed(&t, 0).await, Err(SourceError::Network(_))));
    let retried = s.segment_timed(&t, 0).await.unwrap();
    assert_eq!(retried, expected);
}

#[tokio::test]
async fn long_hint_does_not_add_segments_when_container_knows_duration() {
    let (addr, _) = serve(vec![("/a.aac", bytes(&aac_30s()))]).await;
    let s = source_hint(addr, &[("a", "/a.aac")], Some(Duration::from_secs(60)));
    let t = prepare(&s, "a").await.unwrap();
    assert_eq!(t.segment_durations.len(), 3);
}

#[tokio::test]
async fn container_duration_wins_over_a_longer_hint() {
    let (addr, _) = serve(vec![("/a.mp3", bytes(&silent_mp3(1000)))]).await;
    let s = source_hint(addr, &[("a", "/a.mp3")], Some(Duration::from_secs(60)));
    let t = prepare(&s, "a").await.unwrap();
    assert!((t.duration.as_secs_f64() - 26.12).abs() <= 0.1, "{:?}", t.duration);
    assert_eq!(t.segment_durations.len(), 3);
}

#[tokio::test]
async fn hint_is_used_when_container_has_no_duration() {
    let (addr, _) = serve(vec![("/a.aac", no_length(&aac_30s()))]).await;
    let s = source_hint(addr, &[("a", "/a.aac")], Some(Duration::from_secs(25)));
    let t = prepare(&s, "a").await.unwrap();
    assert_eq!(t.duration, Duration::from_secs(25));
    assert_eq!(t.segment_durations.len(), 3);
}

#[tokio::test]
async fn last_segment_is_bounded_when_hint_is_short() {
    let (addr, _) = serve(vec![("/a.aac", no_length(&aac_30s()))]).await;
    let s = source_hint(addr, &[("a", "/a.aac")], Some(Duration::from_secs(5)));
    let t = prepare(&s, "a").await.unwrap();
    assert_eq!(t.segment_durations.len(), 1);
    let d = s.segment_timed(&t, 0).await.unwrap();
    // Como mucho boundary(0) + 2 × SEGMENT = 20 s de audio, no los 30 s del fichero.
    let max = 20.0 * 44100.0 / 1024.0 + 2.0;
    assert!(!d.frames.is_empty() && (d.frames.len() as f64) <= max, "frames {}", d.frames.len());
}
