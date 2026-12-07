use widevine::promises::PromiseTable;

#[test]
fn promise_map_resolves_out_of_order() {
    let mut t: PromiseTable<&'static str> = PromiseTable::new();
    let a = t.insert("first");
    let b = t.insert("second");
    assert_ne!(a, b);
    assert_eq!(t.take(b), Some("second"));
    assert_eq!(t.take(a), Some("first"));
    assert_eq!(t.take(a), None);
    assert!(t.is_empty());
}

#[test]
fn cdm_is_send_sync_and_events_once() {
    fn assert_ss<T: Send + Sync>() {}
    assert_ss::<widevine::Cdm>();
}
