mod common;
use common::*;
use library::Update;
use std::time::Instant;

#[tokio::test(flavor = "multi_thread")]
async fn ten_thousand_songs_store_and_read_fast() {
    let (lib, api, _d) = setup(long());
    *api.songs.lock().unwrap() = (0..10_000).map(|i| song(&format!("i.{i}"))).collect();
    let t = Instant::now();
    let mut q = lib.library_songs().await;
    assert!(matches!(q.updates.recv().await, Some(Update::Fresh(v)) if v.len() == 10_000));
    // Esperar a que la escritura termine: la consulta siguiente ya la ve.
    let stored = t.elapsed();
    let t = Instant::now();
    let c = lib.library_songs().await.cached.unwrap();
    let read = t.elapsed();
    assert_eq!(c.len(), 10_000);
    assert_eq!(c[9_999].id, "i.9999");
    assert!(stored.as_millis() < 1000, "guardar: {stored:?}");
    assert!(read.as_millis() < 1000, "leer: {read:?}");
}
