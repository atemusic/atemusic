use podcasts::parse_search;

#[test]
fn parse_search_skips_missing_feed() {
    let hits = parse_search(include_bytes!("fixtures/search.json")).unwrap();
    assert_eq!(hits.len(), 2);
    assert_eq!(hits[0].collection_id, 1);
    assert_eq!(hits[0].title, "Uno");
    assert_eq!(hits[0].author, "Autora");
    assert_eq!(hits[0].feed_url, "https://a.example/feed.xml");
    assert_eq!(hits[0].artwork_url.as_deref(), Some("https://a.example/600.jpg"));
    assert_eq!(hits[1].artwork_url.as_deref(), Some("https://c.example/100.jpg"));
}

#[test]
fn parse_search_rejects_garbage() {
    assert!(parse_search(b"no es json").is_err());
}
