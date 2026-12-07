use cache::Cache;
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Serialize, Deserialize, Debug, PartialEq)]
struct Album {
    name: String,
    tracks: u32,
}

#[test]
fn entity_roundtrip() {
    let d = tempfile::tempdir().unwrap();
    let c = Cache::open(d.path()).unwrap();
    assert!(c.get_entity::<Album>("album", "1").unwrap().is_none());
    let a = Album { name: "X".into(), tracks: 9 };
    c.put_entity("album", "1", &a).unwrap();
    let got = c.get_entity::<Album>("album", "1").unwrap().unwrap();
    assert_eq!(got.value, a);
    assert!(got.updated_at > 0);
}

#[test]
fn list_roundtrip_preserves_order() {
    let d = tempfile::tempdir().unwrap();
    let c = Cache::open(d.path()).unwrap();
    let ids: Vec<String> = ["c", "a", "b", "z", "a2"].iter().map(|s| s.to_string()).collect();
    c.put_list("lib:albums", &ids).unwrap();
    assert_eq!(c.get_list("lib:albums").unwrap().unwrap().value, ids);
    assert!(c.get_list("nope").unwrap().is_none());
}

#[test]
fn freshness_by_ttl() {
    let c = cache::Cached { value: 1, updated_at: 1000 };
    let ttl = Duration::from_secs(600);
    assert!(c.is_fresh(ttl, 1000));
    assert!(c.is_fresh(ttl, 1599));
    assert!(!c.is_fresh(ttl, 1601));
}

#[test]
fn corrupt_db_is_recreated() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("cache.sqlite3"), b"this is not a sqlite db at all, just garbage bytes").unwrap();
    let c = Cache::open(d.path()).unwrap();
    assert!(c.get_list("k").unwrap().is_none());
    c.put_list("k", &["1".into()]).unwrap();
    assert!(c.get_list("k").unwrap().is_some());
}

#[test]
fn old_schema_is_recreated() {
    let d = tempfile::tempdir().unwrap();
    {
        let c = Cache::open(d.path()).unwrap();
        c.put_list("k", &["1".into()]).unwrap();
    }
    {
        let conn = rusqlite::Connection::open(d.path().join("cache.sqlite3")).unwrap();
        conn.pragma_update(None, "user_version", 0).unwrap();
    }
    let c = Cache::open(d.path()).unwrap();
    assert!(c.get_list("k").unwrap().is_none());
}

#[test]
fn reopen_keeps_data_and_clear_empties() {
    let d = tempfile::tempdir().unwrap();
    {
        let c = Cache::open(d.path()).unwrap();
        c.put_list("k", &["1".into()]).unwrap();
    }
    let c = Cache::open(d.path()).unwrap();
    assert!(c.get_list("k").unwrap().is_some());
    c.clear().unwrap();
    assert!(c.get_list("k").unwrap().is_none());
}

#[test]
fn batch_and_get_entities_preserve_order_and_gaps() {
    let d = tempfile::tempdir().unwrap();
    let c = Cache::open(d.path()).unwrap();
    let items: Vec<(String, Album)> =
        (0..1200).map(|i| (format!("id{i}"), Album { name: format!("n{i}"), tracks: i })).collect();
    c.put_entities_batch("album", items.iter().map(|(i, a)| (i.as_str(), a))).unwrap();
    let ids: Vec<String> = vec!["id1100".into(), "nope".into(), "id3".into(), "id3".into()];
    let got = c.get_entities::<Album>("album", &ids).unwrap();
    assert_eq!(got.len(), 4);
    assert_eq!(got[0].as_ref().unwrap().value.tracks, 1100);
    assert!(got[1].is_none());
    assert_eq!(got[2].as_ref().unwrap().value.tracks, 3);
    assert_eq!(got[3].as_ref().unwrap().value.tracks, 3);
    // Otro kind no se mezcla.
    assert!(c.get_entities::<Album>("song", &ids).unwrap().iter().all(|x| x.is_none()));
}

#[test]
fn transaction_rolls_back_on_error() {
    let d = tempfile::tempdir().unwrap();
    let c = Cache::open(d.path()).unwrap();
    let r: Result<(), _> = c.transaction(|tx| {
        tx.put_entity("album", "1", &Album { name: "x".into(), tracks: 1 })?;
        Err(std::io::Error::other("boom").into())
    });
    assert!(r.is_err());
    assert!(c.get_entity::<Album>("album", "1").unwrap().is_none());
}

#[test]
fn garbage_db_is_recreated() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("cache.sqlite3"), vec![b'x'; 4096]).unwrap();
    let c = Cache::open(d.path()).unwrap();
    c.put_entity("album", "1", &Album { name: "x".into(), tracks: 1 }).unwrap();
}

#[test]
fn unreadable_db_is_an_error_and_is_not_deleted() {
    use std::os::unix::fs::PermissionsExt;
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("cache.sqlite3");
    {
        let c = Cache::open(d.path()).unwrap();
        c.put_entity("album", "1", &Album { name: "x".into(), tracks: 1 }).unwrap();
    }
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::File::open(&path).is_ok() {
        return; // root: los permisos no se aplican
    }
    assert!(Cache::open(d.path()).is_err());
    assert!(path.exists(), "un error de permisos no debe borrar la caché");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    let c = Cache::open(d.path()).unwrap();
    assert!(c.get_entity::<Album>("album", "1").unwrap().is_some());
}
