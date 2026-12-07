use std::sync::Arc;
use std::time::Duration;

use app::vm::media::{kind_of, plain_art, track_info, LocalMeta, MediaKind};
use podcasts::feed::ParsedFeed;
use podcasts::model::{episode_of, track_id as ep_track_id, Episode, Show};
use radio::model::{station_of, track_id as st_track_id, Station, StationSource};

fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}

fn show(art: Option<&str>) -> Show {
    Show {
        id: "s1".into(),
        feed_url: "https://x/feed".into(),
        title: "Mi Programa".into(),
        author: "Autor".into(),
        description: String::new(),
        artwork_url: art.map(Into::into),
        subscribed: false,
        updated_at: 0,
    }
}

fn episode(id: &str, art: Option<&str>, duration: Option<Duration>) -> Episode {
    Episode {
        id: id.into(),
        show_id: "s1".into(),
        guid: None,
        title: format!("Episodio {id}"),
        published_at: 1,
        duration,
        audio_url: format!("https://x/{id}.mp3"),
        mime: None,
        artwork_url: art.map(Into::into),
        description: String::new(),
    }
}

fn station(id: &str, name: &str, favicon: Option<&str>) -> Station {
    Station {
        id: id.into(),
        name: name.into(),
        url: "http://x.test/s".into(),
        homepage: None,
        favicon_url: favicon.map(Into::into),
        codec: None,
        bitrate: None,
        country: None,
        source: StationSource::Url,
        favorite: false,
        added_at: 0,
    }
}

fn local(episodes: Vec<Episode>) -> LocalMeta {
    let p = podcasts::store::Store::open_in_memory().unwrap();
    p.upsert_feed(&ParsedFeed { show: show(Some("https://x/show.jpg")), episodes }).unwrap();
    let r = radio::store::Store::open_in_memory().unwrap();
    r.upsert(&station("s1", "Radio Uno", Some("http://x.test/f.png"))).unwrap();
    r.upsert(&station("s2", "Sin icono", None)).unwrap();
    LocalMeta::new(Arc::new(p), Arc::new(r))
}

#[test]
fn kind_of_matches_prefix_helpers() {
    for id in ["ep:e1", "ep:", "radio:s1", "radio:", "123", "pl.u-abc", "a:b"] {
        let expected = if let Some(x) = episode_of(id) {
            MediaKind::Episode(x)
        } else if let Some(x) = station_of(id) {
            MediaKind::Station(x)
        } else {
            MediaKind::Apple(id)
        };
        assert_eq!(kind_of(id), expected, "id {id:?}");
    }
    // Aserciones literales: fijan los prefijos reales (`ep:` / `radio:`) sin depender de los helpers.
    assert_eq!(kind_of("ep:e1"), MediaKind::Episode("e1"));
    assert_eq!(kind_of("radio:s1"), MediaKind::Station("s1"));
    assert_eq!(kind_of("123"), MediaKind::Apple("123"));
}

#[test]
fn episode_meta_uses_show_title_and_art_fallback() {
    let lm = local(vec![episode("e1", Some("https://x/e1.jpg"), Some(secs(600))), episode("e2", None, Some(secs(600)))]);
    let ids = vec![ep_track_id("e1"), ep_track_id("e2"), ep_track_id("nope")];
    let got = lm.meta_batch(&ids);
    assert_eq!(got.len(), 2);
    let m1 = &got[&ep_track_id("e1")];
    assert_eq!(m1.id, ep_track_id("e1"));
    assert_eq!(m1.title, "Episodio e1");
    assert_eq!(m1.artist, "Mi Programa");
    assert_eq!(m1.album, "Mi Programa");
    assert_eq!(m1.duration, secs(600));
    let a1 = m1.artwork.as_ref().unwrap();
    assert_eq!((a1.url.as_str(), a1.width, a1.height), ("https://x/e1.jpg", 0, 0));
    assert_eq!(got[&ep_track_id("e2")].artwork.as_ref().unwrap().url, "https://x/show.jpg");
}

#[test]
fn station_meta_uses_name_and_favicon() {
    let lm = local(vec![]);
    let ids = vec![st_track_id("s1"), st_track_id("s2"), st_track_id("nope"), "ep:1".to_string(), "123".to_string()];
    let m = lm.meta_batch(&ids);
    assert_eq!(m.len(), 2);
    let a = &m[&st_track_id("s1")];
    assert_eq!((a.title.as_str(), a.artist.as_str(), a.album.as_str()), ("Radio Uno", "Radio Uno", "Radio"));
    assert_eq!(a.duration, Duration::ZERO);
    let art = a.artwork.as_ref().unwrap();
    assert_eq!((art.url.as_str(), art.width, art.height), ("http://x.test/f.png", 0, 0));
    assert!(m[&st_track_id("s2")].artwork.is_none());
}

#[test]
fn episode_without_duration_is_zero() {
    let lm = local(vec![episode("e1", None, None)]);
    assert_eq!(lm.meta(&ep_track_id("e1")).unwrap().duration, Duration::ZERO);
}

#[test]
fn mixed_batch_skips_apple_and_missing() {
    let lm = local(vec![episode("e1", None, Some(secs(5)))]);
    let ids = vec!["123".to_string(), ep_track_id("e1"), st_track_id("s1"), ep_track_id("nope")];
    let got = lm.meta_batch(&ids);
    let mut keys: Vec<_> = got.keys().cloned().collect();
    keys.sort();
    let mut want = vec![ep_track_id("e1"), st_track_id("s1")];
    want.sort();
    assert_eq!(keys, want);
}

#[test]
fn mpris_matches_bar_for_episode_and_station() {
    let lm = local(vec![episode("e2", None, Some(secs(5)))]);
    for (id, art) in [(ep_track_id("e2"), "https://x/show.jpg"), (st_track_id("s1"), "http://x.test/f.png")] {
        let m = lm.meta(&id).unwrap();
        let info = track_info(&m);
        assert_eq!((info.title.as_str(), info.artist.as_str(), info.album.as_str()), (m.title.as_str(), m.artist.as_str(), m.album.as_str()));
        assert_eq!(info.art_url.as_deref(), Some(art));
    }
    assert!(lm.meta(&ep_track_id("nope")).is_none());
    assert!(lm.meta("123").is_none());
    assert_eq!(plain_art("u").width, 0);
}
