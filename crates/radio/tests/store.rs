use http_source::UrlResolver;
use radio::model::{station_of, track_id, url_station_id, TRACK_PREFIX};
use radio::{Station, StationSource, Store, StoreError};

fn st(id: &str, name: &str) -> Station {
    Station {
        id: id.into(),
        name: name.into(),
        url: format!("https://example.com/{id}.mp3"),
        homepage: None,
        favicon_url: None,
        codec: Some("MP3".into()),
        bitrate: Some(128),
        country: None,
        source: StationSource::Url,
        favorite: false,
        added_at: 0,
    }
}

#[test]
fn store_is_send_sync() {
    fn ok<T: Send + Sync>() {}
    ok::<Store>();
}

#[test]
fn url_station_id_is_stable_16_hex() {
    let a = url_station_id("https://example.com/live.mp3");
    assert_eq!(a, url_station_id("https://example.com/live.mp3"));
    assert_eq!(a.len(), 16);
    assert!(a.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
    assert_ne!(a, url_station_id("https://example.com/other.mp3"));
}

#[test]
fn track_ids_roundtrip_with_prefix() {
    assert_eq!(TRACK_PREFIX, "radio:");
    assert_eq!(track_id("abc"), "radio:abc");
    assert_eq!(station_of("radio:abc"), Some("abc"));
    assert_eq!(station_of("ep:abc"), None);
    assert_eq!(station_of("abc"), None);
}

#[test]
fn upsert_keeps_favorite() {
    let s = Store::open_in_memory().unwrap();
    s.upsert(&st("a", "Alfa")).unwrap();
    s.set_favorite("a", true).unwrap();
    let mut again = st("a", "Alfa nueva");
    again.favorite = false;
    s.upsert(&again).unwrap();
    let got = s.station("a").unwrap().unwrap();
    assert!(got.favorite);
    assert_eq!(got.name, "Alfa nueva");
    assert_eq!(got.bitrate, Some(128));
    assert_eq!(got.codec.as_deref(), Some("MP3"));
    assert_eq!(got.source, StationSource::Url);
}

#[test]
fn added_at_is_set_on_first_upsert_and_kept() {
    let s = Store::open_in_memory().unwrap();
    s.upsert(&st("a", "Alfa")).unwrap();
    let first = s.station("a").unwrap().unwrap().added_at;
    assert!(first > 1_700_000_000, "added_at = {first}");
    let mut again = st("a", "Alfa");
    again.added_at = 5;
    s.upsert(&again).unwrap();
    assert_eq!(s.station("a").unwrap().unwrap().added_at, first);
}

#[test]
fn favorites_sorted_by_name() {
    let s = Store::open_in_memory().unwrap();
    for (id, name) in [("z", "Zeta"), ("a", "alfa"), ("b", "Beta"), ("n", "Nope")] {
        s.upsert(&st(id, name)).unwrap();
    }
    for id in ["z", "a", "b"] {
        s.set_favorite(id, true).unwrap();
    }
    let names: Vec<_> = s.favorites().unwrap().into_iter().map(|x| x.name).collect();
    assert_eq!(names, ["alfa", "Beta", "Zeta"]);
}

#[test]
fn remove_deletes_station() {
    let s = Store::open_in_memory().unwrap();
    s.upsert(&st("a", "Alfa")).unwrap();
    s.remove("a").unwrap();
    assert!(s.station("a").unwrap().is_none());
}

#[test]
fn radio_browser_source_roundtrips() {
    let s = Store::open_in_memory().unwrap();
    let mut x = st("uuid-1", "Rb");
    x.source = StationSource::RadioBrowser;
    x.homepage = Some("https://rb.example".into());
    s.upsert(&x).unwrap();
    let got = s.station("uuid-1").unwrap().unwrap();
    assert_eq!(got.source, StationSource::RadioBrowser);
    assert_eq!(got.homepage.as_deref(), Some("https://rb.example"));
    assert!(s.station("missing").unwrap().is_none());
}

#[test]
fn unknown_schema_is_not_wiped() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("radios.db");
    {
        let c = rusqlite::Connection::open(&path).unwrap();
        c.execute_batch("CREATE TABLE x(a); INSERT INTO x VALUES(1); PRAGMA user_version = 99;")
            .unwrap();
    }
    assert!(matches!(Store::open(&path), Err(StoreError::UnknownSchema(99))));
    let c = rusqlite::Connection::open(&path).unwrap();
    let n: i64 = c.query_row("SELECT count(*) FROM x", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 1);
    let v: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
    assert_eq!(v, 99);
}

#[test]
fn favorites_survive_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("radios.db");
    {
        let s = Store::open(&path).unwrap();
        s.upsert(&st("a", "Alfa")).unwrap();
        s.set_favorite("a", true).unwrap();
    }
    let s = Store::open(&path).unwrap();
    assert_eq!(s.favorites().unwrap().len(), 1);
}

#[test]
fn resolver_maps_radio_ids_only() {
    let s = Store::open_in_memory().unwrap();
    s.upsert(&st("a", "Alfa")).unwrap();
    let r = s.resolve(&track_id("a")).unwrap();
    assert_eq!(r.url, "https://example.com/a.mp3");
    assert!(r.duration_hint.is_none());
    assert!(s.resolve(&track_id("missing")).is_none());
    assert!(s.resolve("ep:a").is_none());
    assert!(s.resolve("a").is_none());
}
