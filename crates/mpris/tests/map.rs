use mpris::map::*;
use mpris::TrackInfo;
use player::engine::{EngineSnapshot, PlaybackState};
use std::time::Duration;
use zbus::zvariant::Value;

fn snap() -> EngineSnapshot {
    EngineSnapshot {
        state: PlaybackState::Playing,
        index: Some(1),
        queue: vec!["a".into(), "b".into()],
        queue_qids: vec![7, 9],
        current_qid: Some(9),
        position: Duration::from_secs(1),
        duration: Duration::from_secs(3),
        volume: 1.0,
        live: false,
        ..Default::default()
    }
}

fn get<'a>(m: &'a [(String, zbus::zvariant::OwnedValue)], k: &str) -> Option<&'a Value<'a>> {
    m.iter().find(|(n, _)| n == k).map(|(_, v)| &**v)
}

#[test]
fn status_mapping() {
    assert_eq!(playback_status(PlaybackState::Playing), "Playing");
    assert_eq!(playback_status(PlaybackState::Buffering), "Playing");
    assert_eq!(playback_status(PlaybackState::Paused), "Paused");
    assert_eq!(playback_status(PlaybackState::Stopped), "Stopped");
}

#[test]
fn metadata_minimal_without_meta() {
    let m = metadata(&snap(), None);
    assert_eq!(m.len(), 2);
    assert!(matches!(get(&m, "mpris:trackid"), Some(Value::ObjectPath(p)) if p.as_str() == "/org/atemusic/track/9"));
    assert!(matches!(get(&m, "mpris:length"), Some(Value::I64(3_000_000))));
}

#[test]
fn metadata_full_with_meta() {
    let info = TrackInfo { title: "T".into(), artist: "A".into(), album: "L".into(), art_url: Some("file:///x.jpg".into()) };
    let m = metadata(&snap(), Some(&info));
    assert!(matches!(get(&m, "xesam:title"), Some(Value::Str(s)) if s.as_str() == "T"));
    assert!(get(&m, "xesam:artist").is_some());
    assert!(matches!(get(&m, "xesam:album"), Some(Value::Str(s)) if s.as_str() == "L"));
    assert!(matches!(get(&m, "mpris:artUrl"), Some(Value::Str(s)) if s.as_str() == "file:///x.jpg"));
}

#[test]
fn metadata_without_current_track_uses_notrack() {
    let m = metadata(&EngineSnapshot::default(), None);
    assert!(matches!(get(&m, "mpris:trackid"), Some(Value::ObjectPath(p)) if p.as_str() == NO_TRACK));
}

#[test]
fn track_path_uses_qid() {
    assert_eq!(track_path(42), "/org/atemusic/track/42");
}

#[test]
fn seek_target_clamps_negative() {
    assert_eq!(seek_target(1_000_000, -5_000_000, 10_000_000), 0);
    assert_eq!(seek_target(1_000_000, 2_000_000, 10_000_000), 3_000_000);
}

#[test]
fn trackid_is_stable_when_queue_shifts() {
    // PlayNext antes de la actual desplaza el índice pero no el qid.
    let mut s = snap();
    let before = current_track_path(&s);
    s.queue.insert(0, "x".into());
    s.queue_qids.insert(0, 11);
    s.index = Some(2);
    assert_eq!(current_track_path(&s), before);
}

#[test]
fn map_live_omits_length() {
    let mut s = snap();
    s.live = true;
    let m = metadata(&s, None);
    assert!(get(&m, "mpris:length").is_none());
    assert!(get(&m, "mpris:trackid").is_some());
    assert!(!can_seek(&s));
    assert!(can_seek(&snap()));
}

#[test]
fn map_stream_title() {
    let info = TrackInfo { title: "Radio Uno".into(), artist: "Radio Uno".into(), album: "Radio".into(), art_url: None };
    let out = with_stream_title(info, "Artista - Canción");
    assert_eq!(out.title, "Artista - Canción");
    assert_eq!(out.artist, "Radio Uno");
    assert_eq!(out.album, "Radio");
}

#[test]
fn loop_status_mapping() {
    use player::engine::RepeatMode;
    assert_eq!(loop_status(RepeatMode::Off), "None");
    assert_eq!(loop_status(RepeatMode::All), "Playlist");
    assert_eq!(loop_status(RepeatMode::One), "Track");
}

#[test]
fn parse_loop_status_known_and_unknown() {
    use player::engine::RepeatMode;
    assert_eq!(parse_loop_status("None"), Some(RepeatMode::Off));
    assert_eq!(parse_loop_status("Playlist"), Some(RepeatMode::All));
    assert_eq!(parse_loop_status("Track"), Some(RepeatMode::One));
    assert_eq!(parse_loop_status("Bogus"), None);
    assert_eq!(parse_loop_status(""), None);
}
