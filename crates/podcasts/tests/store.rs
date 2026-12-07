use podcasts::feed::parse_feed;
use podcasts::store::{Store, StoreError};
use std::time::Duration;

const NORMAL: &[u8] = include_bytes!("fixtures/normal.xml");
const URL: &str = "https://example.com/feed.xml";
const MIN: u64 = 60;

fn feed() -> podcasts::feed::ParsedFeed {
    parse_feed(NORMAL, URL).unwrap()
}

#[test]
fn store_is_send_sync() {
    fn ok<T: Send + Sync>() {}
    ok::<Store>();
}

#[test]
fn upsert_keeps_subscription_and_progress() {
    let s = Store::open_in_memory().unwrap();
    let f = feed();
    s.upsert_feed(&f).unwrap();
    assert!(s.subscribed_shows().unwrap().is_empty());
    s.set_subscribed(&f.show.id, true).unwrap();
    let ep = &f.episodes[0];
    s.save_position(&ep.id, Duration::from_secs(10 * MIN), ep.duration).unwrap();
    s.upsert_feed(&f).unwrap();
    let shows = s.subscribed_shows().unwrap();
    assert_eq!(shows.len(), 1);
    assert!(shows[0].subscribed);
    assert_eq!(s.progress(&ep.id).unwrap().position, Duration::from_secs(10 * MIN));
    assert_eq!(s.episodes(&f.show.id).unwrap().len(), 3);
    assert_eq!(s.episode(&ep.id).unwrap().unwrap(), *ep);
    assert_eq!(s.show(&f.show.id).unwrap().unwrap().title, "Programa Normal");
}

#[test]
fn upsert_removes_missing_episodes() {
    let s = Store::open_in_memory().unwrap();
    let mut f = feed();
    s.upsert_feed(&f).unwrap();
    let gone = f.episodes.remove(0);
    s.save_position(&gone.id, Duration::from_secs(5), gone.duration).unwrap();
    s.upsert_feed(&f).unwrap();
    assert_eq!(s.episodes(&f.show.id).unwrap().len(), 2);
    assert!(s.episode(&gone.id).unwrap().is_none());
    // El progreso se conserva por si reaparece.
    assert_eq!(s.progress(&gone.id).unwrap().position, Duration::from_secs(5));
}

#[test]
fn unsubscribing_keeps_progress() {
    let s = Store::open_in_memory().unwrap();
    let f = feed();
    s.upsert_feed(&f).unwrap();
    s.set_subscribed(&f.show.id, true).unwrap();
    s.save_position(&f.episodes[0].id, Duration::from_secs(7), None).unwrap();
    s.set_subscribed(&f.show.id, false).unwrap();
    assert!(s.subscribed_shows().unwrap().is_empty());
    assert_eq!(s.progress(&f.episodes[0].id).unwrap().position, Duration::from_secs(7));
}

#[test]
fn subscribed_shows_sorted_by_title() {
    let s = Store::open_in_memory().unwrap();
    for (t, u) in [("Zeta", "http://z/f"), ("alfa", "http://a/f"), ("Beta", "http://b/f")] {
        let xml = format!("<rss><channel><title>{t}</title></channel></rss>");
        let f = parse_feed(xml.as_bytes(), u).unwrap();
        s.upsert_feed(&f).unwrap();
        s.set_subscribed(&f.show.id, true).unwrap();
    }
    let t: Vec<_> = s.subscribed_shows().unwrap().into_iter().map(|x| x.title).collect();
    assert_eq!(t, ["alfa", "Beta", "Zeta"]);
}

#[test]
fn unknown_schema_is_error_not_wipe() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p.db");
    {
        let c = rusqlite::Connection::open(&path).unwrap();
        c.execute_batch("CREATE TABLE x(a); INSERT INTO x VALUES(1); PRAGMA user_version = 99;")
            .unwrap();
    }
    assert!(matches!(Store::open(&path), Err(StoreError::UnknownSchema(_))));
    let c = rusqlite::Connection::open(&path).unwrap();
    let n: i64 = c.query_row("SELECT count(*) FROM x", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 1);
    let v: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
    assert_eq!(v, 99);
}

#[test]
fn reopen_keeps_data() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p.db");
    let f = feed();
    {
        let s = Store::open(&path).unwrap();
        s.upsert_feed(&f).unwrap();
    }
    let s = Store::open(&path).unwrap();
    assert_eq!(s.episodes(&f.show.id).unwrap().len(), 3);
}

#[test]
fn save_position_marks_played_near_end() {
    let s = Store::open_in_memory().unwrap();
    let f = feed();
    s.upsert_feed(&f).unwrap();
    let id = &f.episodes[0].id;
    let hour = Some(Duration::from_secs(60 * MIN));
    s.save_position(id, Duration::from_secs(30 * MIN), hour).unwrap();
    assert!(!s.progress(id).unwrap().played);
    // 56/60 min = 93,3 % y quedan 4 min: todavía no cuenta como escuchado.
    s.save_position(id, Duration::from_secs(56 * MIN), hour).unwrap();
    assert!(!s.progress(id).unwrap().played);
    s.save_position(id, Duration::from_secs(58 * MIN), hour).unwrap();
    assert!(s.progress(id).unwrap().played);
    // Una vez escuchado, sigue escuchado aunque la posición baje.
    s.save_position(id, Duration::from_secs(MIN), hour).unwrap();
    let p = s.progress(id).unwrap();
    assert!(p.played);
    assert_eq!(p.position, Duration::from_secs(MIN));
}

#[test]
fn save_position_without_duration_never_marks_played() {
    let s = Store::open_in_memory().unwrap();
    s.save_position("zz", Duration::from_secs(99_999), None).unwrap();
    assert!(!s.progress("zz").unwrap().played);
}

#[test]
fn set_played_false_resets_position() {
    let s = Store::open_in_memory().unwrap();
    let f = feed();
    s.upsert_feed(&f).unwrap();
    let id = &f.episodes[0].id;
    s.set_played(id, true).unwrap();
    assert!(s.progress(id).unwrap().played);
    s.save_position(id, Duration::from_secs(100), None).unwrap();
    s.set_played(id, false).unwrap();
    let p = s.progress(id).unwrap();
    assert!(!p.played);
    assert_eq!(p.position, Duration::ZERO);
}

#[test]
fn unknown_progress_is_default() {
    let s = Store::open_in_memory().unwrap();
    let p = s.progress("nada").unwrap();
    assert!(!p.played);
    assert_eq!(p.position, Duration::ZERO);
}
