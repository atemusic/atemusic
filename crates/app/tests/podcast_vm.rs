use std::time::{Duration, Instant};

use app::vm::progress::{seek_target, ProgressTracker, ResumeGate, Save};
use player::engine::{Event, PlaybackState};
use podcasts::model::{track_id, Episode, Progress};

fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}

fn episode(id: &str, art: Option<&str>) -> Episode {
    Episode {
        id: id.into(),
        show_id: "s1".into(),
        guid: None,
        title: format!("Episodio {id}"),
        published_at: 1,
        duration: Some(secs(600)),
        audio_url: format!("https://x/{id}.mp3"),
        mime: None,
        artwork_url: art.map(Into::into),
        description: String::new(),
    }
}

fn changed(id: &str, dur: u64) -> Event {
    Event::TrackChanged { index: 0, id: track_id(id), duration: secs(dur), live: false }
}

fn save(id: &str, pos: u64, dur: Option<u64>) -> Save {
    Save { episode_id: id.into(), position: secs(pos), duration: dur.map(secs) }
}

#[test]
fn tracker_saves_every_10s() {
    let mut t = ProgressTracker::default();
    let t0 = Instant::now();
    assert!(t.on_event(&changed("e1", 600), t0).is_empty());
    assert!(t.on_event(&Event::Position(secs(5)), t0 + secs(5)).is_empty());
    assert_eq!(t.on_event(&Event::Position(secs(10)), t0 + secs(10)), vec![save("e1", 10, Some(600))]);
    assert!(t.on_event(&Event::Position(secs(15)), t0 + secs(15)).is_empty());
    assert_eq!(t.on_event(&Event::Position(secs(20)), t0 + secs(20)), vec![save("e1", 20, Some(600))]);
}

#[test]
fn tracker_saves_on_pause() {
    let mut t = ProgressTracker::default();
    let t0 = Instant::now();
    t.on_event(&changed("e1", 600), t0);
    t.on_event(&Event::Position(secs(3)), t0 + secs(3));
    assert_eq!(
        t.on_event(&Event::State(PlaybackState::Paused), t0 + secs(4)),
        vec![save("e1", 3, Some(600))]
    );
    assert!(t.on_event(&Event::State(PlaybackState::Playing), t0 + secs(5)).is_empty());
}

#[test]
fn tracker_marks_previous_on_track_change() {
    let mut t = ProgressTracker::default();
    let t0 = Instant::now();
    // Salto manual: última posición conocida.
    t.on_event(&changed("e1", 600), t0);
    t.on_event(&Event::Position(secs(100)), t0 + secs(1));
    assert_eq!(t.on_event(&changed("e2", 300), t0 + secs(2)), vec![save("e1", 100, Some(600))]);
    // Acabó solo: la posición es su duración.
    t.on_event(&Event::Position(secs(299)), t0 + secs(3));
    assert_eq!(t.on_event(&changed("e3", 300), t0 + secs(4)), vec![save("e2", 300, Some(300))]);
    // Fin de la cola.
    t.on_event(&Event::Position(secs(299)), t0 + secs(5));
    assert_eq!(t.on_event(&Event::EndOfQueue, t0 + secs(6)), vec![save("e3", 300, Some(300))]);
    assert_eq!(t.on_shutdown(), None);
}

#[test]
fn tracker_ignores_apple_ids() {
    let mut t = ProgressTracker::default();
    let t0 = Instant::now();
    let apple = Event::TrackChanged { index: 0, id: "1234567".into(), duration: secs(200), live: false };
    assert!(t.on_event(&apple, t0).is_empty());
    assert!(t.on_event(&Event::Position(secs(50)), t0 + secs(50)).is_empty());
    assert!(t.on_event(&Event::State(PlaybackState::Paused), t0 + secs(51)).is_empty());
    assert_eq!(t.on_shutdown(), None);
    // Un ep: que sigue a una pista de Apple no arrastra su posición.
    assert!(t.on_event(&changed("e1", 600), t0 + secs(52)).is_empty());
}

#[test]
fn tracker_shutdown_returns_current() {
    let mut t = ProgressTracker::default();
    let t0 = Instant::now();
    assert_eq!(t.on_shutdown(), None);
    t.on_event(&changed("e1", 600), t0);
    t.on_event(&Event::Position(secs(7)), t0 + secs(7));
    assert_eq!(t.on_shutdown(), Some(save("e1", 7, Some(600))));
}

#[test]
fn unknown_schema_never_touches_the_database_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("podcasts.db");
    {
        let c = rusqlite::Connection::open(&path).unwrap();
        c.execute_batch("PRAGMA user_version = 99; CREATE TABLE x(a);").unwrap();
    }
    let before = std::fs::read(&path).unwrap();
    let (_store, err) = app::runtime::open_podcast_store(&path);
    assert!(err.is_some());
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

#[test]
fn tracker_does_not_save_unknown_position() {
    let t0 = Instant::now();
    // Cambio de pista antes del primer Position.
    let mut t = ProgressTracker::default();
    t.on_event(&changed("e1", 600), t0);
    assert!(t.on_event(&changed("e2", 600), t0 + secs(1)).is_empty());
    // Pausa, fin de cola y cierre sin posición conocida.
    assert!(t.on_event(&Event::State(PlaybackState::Paused), t0 + secs(2)).is_empty());
    assert_eq!(t.on_shutdown(), None);
    assert!(t.on_event(&Event::EndOfQueue, t0 + secs(3)).is_empty());
    // Un Seeked sí la fija.
    t.on_event(&changed("e3", 600), t0 + secs(4));
    t.on_event(&Event::Seeked(secs(1800)), t0 + secs(5));
    assert_eq!(t.on_shutdown(), Some(save("e3", 1800, Some(600))));
}

mod page {
    use app::views::sidebar::{ID_PODCASTS, SECTIONS};

    #[test]
    fn podcasts_section_follows_library() {
        assert_eq!(SECTIONS.len(), 5);
        assert_eq!(SECTIONS[2].entries[0].id, ID_PODCASTS);
    }
}

mod rows {
    use super::*;
    use app::vm::podcast_detail::episode_row;
    use podcasts::model::Progress;

    // 2026-11-27 12:00 UTC y 2025-11-27 12:00 UTC.
    const NOV_2026: i64 = 1_795_780_800;
    const NOV_2025: i64 = 1_764_244_800;

    fn ep(published_at: i64, duration: Option<u64>) -> Episode {
        Episode { published_at, duration: duration.map(secs), ..episode("e", None) }
    }

    fn prog(pos: u64, played: bool) -> Progress {
        Progress { position: secs(pos), played }
    }

    #[test]
    fn row_date_same_and_other_year() {
        let today = (2026, 11, 29);
        assert_eq!(episode_row(&ep(NOV_2026, None), &prog(0, false), today).date, "27 nov");
        assert_eq!(episode_row(&ep(NOV_2025, None), &prog(0, false), today).date, "27 nov 2025");
        assert_eq!(episode_row(&ep(0, None), &prog(0, false), today).date, "");
    }

    #[test]
    fn row_date_in_each_language_pattern() {
        use app::vm::podcast_detail::date_text;
        use i18n::Lang::{En, Es};
        assert_eq!(date_text(Es, (2026, 11, 27), 2026), "27 nov");
        assert_eq!(date_text(En, (2026, 11, 27), 2026), "Nov 27");
        assert_eq!(date_text(En, (2025, 11, 27), 2026), "Nov 27, 2025");
        assert_eq!(date_text(En, (2025, 1, 5), 2026), "Jan 5, 2025");
    }

    #[test]
    fn row_right_duration_formats() {
        let t = (2026, 11, 29);
        let r = |d| episode_row(&ep(1, d), &prog(0, false), t).right;
        assert_eq!(r(Some(58 * 60)), "58 min");
        assert_eq!(r(Some(3600 + 4 * 60)), "1 h 04");
        assert_eq!(r(None), "");
    }

    #[test]
    fn row_remaining_rounds_up() {
        let r = episode_row(&ep(1, Some(3600)), &prog(3600 - 61, false), (2026, 11, 29));
        assert_eq!(r.right, "quedan 2 min");
        let r = episode_row(&ep(1, Some(3600)), &prog(3600 - 1, false), (2026, 11, 29));
        assert_eq!(r.right, "quedan 1 min");
    }

    #[test]
    fn row_played_is_dimmed_and_shows_duration() {
        let r = episode_row(&ep(1, Some(58 * 60)), &prog(600, true), (2026, 11, 29));
        assert!(r.dimmed);
        assert_eq!(r.right, "58 min");
        assert_eq!(r.title, "Episodio e");
    }
}

#[test]
fn gate_skips_episode_loaded_with_load_at() {
    let mut g = ResumeGate::default();
    g.expect_positioned("e1");
    assert_eq!(g.on_track_changed(&track_id("e1")), None);
    // La marca se consume: un Stop → Play del mismo episodio sí necesita consultar.
    assert_eq!(g.on_track_changed(&track_id("e1")), Some("e1".to_string()));
}

#[test]
fn gate_asks_for_other_episodes_and_clears_the_mark() {
    let mut g = ResumeGate::default();
    g.expect_positioned("e1");
    assert_eq!(g.on_track_changed(&track_id("e3")), Some("e3".to_string()));
    assert_eq!(g.on_track_changed(&track_id("e1")), Some("e1".to_string()));
}

#[test]
fn gate_ignores_apple_ids() {
    let mut g = ResumeGate::default();
    assert_eq!(g.on_track_changed("i.12345"), None);
}

#[test]
fn seek_target_only_for_unplayed_with_position() {
    let p = |s, played| Progress { position: secs(s), played };
    assert_eq!(seek_target(&p(1500, false)), Some(secs(1500)));
    assert_eq!(seek_target(&p(0, false)), None);
    assert_eq!(seek_target(&p(1500, true)), None);
}

mod play_command {
    use app::vm::podcast_detail::play_episode_command;
    use player::engine::Command;
    use podcasts::model::Progress;

    #[test]
    fn queue_is_only_the_clicked_episode() {
        let p = Progress { position: secs(90), played: false };
        match play_episode_command("e2", &p) {
            Command::LoadAt { queue, start, position } => {
                assert_eq!(queue, ["ep:e2"]);
                assert_eq!(start, 0);
                assert_eq!(position, secs(90));
            }
            _ => panic!("se esperaba LoadAt"),
        }
    }

    #[test]
    fn played_episode_restarts_from_zero() {
        let p = Progress { position: secs(90), played: true };
        match play_episode_command("e2", &p) {
            Command::LoadAt { position, .. } => assert_eq!(position, secs(0)),
            _ => panic!("se esperaba LoadAt"),
        }
    }

    fn secs(n: u64) -> std::time::Duration {
        std::time::Duration::from_secs(n)
    }
}
