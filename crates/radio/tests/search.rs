use radio::{parse_search, RadioError, StationSource};

const SEARCH: &[u8] = include_bytes!("fixtures/search.json");

#[test]
fn parse_search_filters_hls_and_codecs() {
    let v = parse_search(SEARCH).unwrap();
    // fuera: la HLS y la OGG
    assert_eq!(v.len(), 3);
    let a = &v[0];
    assert_eq!(a.id, "c55785b4-c22d-11e8-aaf2-52543be04c81");
    assert_eq!(a.name, "Nectarine demoscene radio");
    assert_eq!(a.url, "http://nectarine.shakeme.info:8000/nectarine");
    assert_eq!(a.codec.as_deref(), Some("MP3"));
    assert_eq!(a.bitrate, Some(192));
    assert_eq!(a.source, StationSource::RadioBrowser);
    assert!(!a.favorite);
    // url_resolved vacío → url; favicon vacío → None; bitrate 0 → None
    let b = &v[1];
    assert_eq!(b.url, "http://nectarine.from-de.com/necta192");
    assert_eq!(b.favicon_url, None);
    assert_eq!(b.bitrate, None);
    assert_eq!(b.country.as_deref(), Some("DE"));
    assert_eq!(v[2].codec.as_deref(), Some("AAC+"));
}

#[test]
fn parse_search_rejects_bad_json() {
    assert!(matches!(parse_search(b"nope"), Err(RadioError::Json(_))));
}
