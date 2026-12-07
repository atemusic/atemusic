use cache::Cache;

fn files(c: &Cache) -> Vec<std::path::PathBuf> {
    let dir = c.artwork().path_for("x", 1).parent().unwrap().to_path_buf();
    std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect()
}

#[test]
fn artwork_put_get_roundtrip() {
    let d = tempfile::tempdir().unwrap();
    let c = Cache::open(d.path()).unwrap();
    let a = c.artwork();
    assert!(a.get("https://x/{w}x{h}.jpg", 300).is_none());
    let p = a.put("https://x/{w}x{h}.jpg", 300, b"abc").unwrap();
    assert_eq!(p, a.path_for("https://x/{w}x{h}.jpg", 300));
    assert_eq!(std::fs::read(&p).unwrap(), b"abc");
    assert_eq!(a.get("https://x/{w}x{h}.jpg", 300), Some(p));
    assert_ne!(a.path_for("u", 300), a.path_for("u", 600));
}

#[test]
fn artwork_write_is_atomic() {
    let d = tempfile::tempdir().unwrap();
    let c = Cache::open(d.path()).unwrap();
    let a = c.artwork();
    assert!(a.put_failing_before_rename("u", 300, b"partial").is_err());
    assert!(!a.path_for("u", 300).exists());
    assert!(a.get("u", 300).is_none());
    assert!(files(&c).is_empty(), "no debe quedar ni temporal");
}

#[test]
fn artwork_prune_lru() {
    let d = tempfile::tempdir().unwrap();
    let c = Cache::open_with_artwork_limit(d.path(), 1000).unwrap();
    let a = c.artwork();
    let blob = [7u8; 300];
    for i in 1..=4 {
        a.put(&format!("u{i}"), 1, &blob).unwrap();
    }
    // 4*300=1200 > 1000 -> poda hasta <= 800
    let total: u64 = files(&c).iter().map(|p| p.metadata().unwrap().len()).sum();
    assert!(total <= 800, "total {total}");
    assert!(a.get("u1", 1).is_none());
    let kept = a.put("u5", 1, &blob).unwrap();
    assert!(kept.exists(), "el fichero devuelto no se poda");
    assert!(a.get("u4", 1).is_some());
}

#[test]
fn artwork_get_refreshes_lru_order() {
    let d = tempfile::tempdir().unwrap();
    let c = Cache::open_with_artwork_limit(d.path(), 1000).unwrap();
    let a = c.artwork();
    let blob = [7u8; 300];
    a.put("u1", 1, &blob).unwrap();
    a.put("u2", 1, &blob).unwrap();
    a.put("u3", 1, &blob).unwrap();
    assert!(a.get("u1", 1).is_some()); // u1 pasa a ser el más reciente
    a.put("u4", 1, &blob).unwrap(); // poda: cae u2 y u3
    assert!(a.get("u1", 1).is_some());
    assert!(a.get("u2", 1).is_none());
}

#[test]
fn orphans_are_pruned_on_open() {
    let d = tempfile::tempdir().unwrap();
    let kept;
    {
        let c = Cache::open(d.path()).unwrap();
        kept = c.artwork().put("u", 1, b"abc").unwrap();
        let dir = kept.parent().unwrap();
        std::fs::write(dir.join("stray.jpg"), b"x").unwrap();
        std::fs::write(dir.join("abc_1.jpg.123.0.tmp"), b"x").unwrap();
    }
    let c = Cache::open(d.path()).unwrap();
    assert_eq!(files(&c), vec![kept]);
}

#[test]
fn concurrent_puts_of_same_key_use_distinct_temporaries() {
    let d = tempfile::tempdir().unwrap();
    let c = std::sync::Arc::new(Cache::open(d.path()).unwrap());
    let hs: Vec<_> = (0..8)
        .map(|_| {
            let c = c.clone();
            std::thread::spawn(move || {
                for _ in 0..20 {
                    c.artwork().put("same", 1, &[1u8; 1000]).unwrap();
                }
            })
        })
        .collect();
    for h in hs {
        h.join().unwrap();
    }
    assert_eq!(files(&c).len(), 1);
    assert_eq!(std::fs::read(c.artwork().path_for("same", 1)).unwrap().len(), 1000);
}
