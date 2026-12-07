use podcasts::model::{Episode, Progress};
use podcasts::rules::{is_played_at, resume_position, visible, Filter};
use std::collections::HashMap;
use std::time::Duration;

fn mins(m: u64) -> Duration {
    Duration::from_secs(m * 60)
}

fn ep(id: &str) -> Episode {
    Episode {
        id: id.into(),
        show_id: "s".into(),
        guid: None,
        title: id.into(),
        published_at: 0,
        duration: None,
        audio_url: format!("http://x/{id}.mp3"),
        mime: None,
        artwork_url: None,
        description: String::new(),
    }
}

fn progress_of(played: &[&str]) -> impl Fn(&str) -> Progress {
    let set: HashMap<String, ()> = played.iter().map(|s| (s.to_string(), ())).collect();
    move |id| Progress { position: Duration::ZERO, played: set.contains_key(id) }
}

#[test]
fn is_played_thresholds() {
    assert!(is_played_at(mins(95), mins(100)));
    assert!(!is_played_at(mins(94), mins(100)));
    assert!(is_played_at(Duration::from_secs(9 * 60 + 1), mins(10)));
    assert!(!is_played_at(Duration::from_secs(9 * 60 - 1), mins(10)));
}

#[test]
fn unplayed_filter() {
    let eps = [ep("e1"), ep("e2"), ep("e3")];
    let p = progress_of(&["e2"]);
    let all: Vec<_> = visible(&eps, Filter::All, &p).iter().map(|e| e.id.as_str()).collect();
    assert_eq!(all, ["e1", "e2", "e3"]);
    let un: Vec<_> = visible(&eps, Filter::Unplayed, &p).iter().map(|e| e.id.as_str()).collect();
    assert_eq!(un, ["e1", "e3"]);
}

#[test]
fn resume_played_is_zero() {
    assert_eq!(resume_position(&Progress { position: mins(5), played: true }), Duration::ZERO);
    assert_eq!(resume_position(&Progress { position: mins(5), played: false }), mins(5));
}

#[test]
fn track_id_roundtrip() {
    use podcasts::model::{episode_of, track_id, TRACK_PREFIX};
    assert_eq!(TRACK_PREFIX, "ep:");
    assert_eq!(track_id("abc"), "ep:abc");
    assert_eq!(episode_of("ep:abc"), Some("abc"));
    assert_eq!(episode_of("12345"), None);
}
