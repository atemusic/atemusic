use podcasts::feed::{parse_duration, parse_feed, strip_html};
use std::time::Duration;

const NORMAL: &[u8] = include_bytes!("fixtures/normal.xml");
const RARO: &[u8] = include_bytes!("fixtures/raro.xml");
const URL: &str = "https://example.com/feed.xml";

#[test]
fn parses_normal_feed() {
    let f = parse_feed(NORMAL, URL).unwrap();
    assert_eq!(f.show.title, "Programa Normal");
    assert_eq!(f.show.author, "Ana Autora");
    assert_eq!(f.show.artwork_url.as_deref(), Some("https://example.com/cover.jpg"));
    assert_eq!(f.show.feed_url, URL);
    assert_eq!(f.episodes.len(), 3);
    let titles: Vec<_> = f.episodes.iter().map(|e| e.title.as_str()).collect();
    assert_eq!(titles, ["Episodio tres", "Episodio dos", "Episodio uno"]);
    assert!(f.episodes.windows(2).all(|w| w[0].published_at > w[1].published_at));
    assert_eq!(f.episodes[2].published_at, 1_704_103_200);
    assert_eq!(f.episodes[2].duration, Some(Duration::from_secs(3723)));
    assert_eq!(f.episodes[2].guid.as_deref(), Some("g-1"));
    assert_eq!(f.episodes[2].audio_url, "https://example.com/1.mp3");
    assert_eq!(f.episodes[2].mime.as_deref(), Some("audio/mpeg"));
    assert!(f.episodes.iter().all(|e| e.show_id == f.show.id));
}

#[test]
fn parses_odd_feed() {
    let f = parse_feed(RARO, URL).unwrap();
    assert_eq!(f.episodes.len(), 5, "el item sin enclosure se ignora");
    assert_eq!(f.show.artwork_url.as_deref(), Some("https://example.com/fallback.png"));
    assert_eq!(f.show.description, "Sobre el programa");
    let by = |t: &str| f.episodes.iter().find(|e| e.title == t).unwrap();
    assert_eq!(by("Sin guid").guid, None);
    assert_eq!(by("Sin guid").duration, Some(Duration::from_secs(1800)));
    assert_eq!(by("Sin guid").description, "Hola & adiós otra línea");
    assert_eq!(by("Sin duración").duration, None);
    assert_eq!(by("Con MM:SS").duration, Some(Duration::from_secs(330)));
    assert_eq!(by("Con 3600").duration, Some(Duration::from_secs(3600)));
    assert_eq!(by("Fecha basura").published_at, 0);
    // La fecha basura (0) queda la última.
    assert_eq!(f.episodes.last().unwrap().title, "Fecha basura");
}

#[test]
fn episode_id_falls_back_to_url() {
    let a = parse_feed(RARO, URL).unwrap();
    let b = parse_feed(RARO, URL).unwrap();
    let ea = a.episodes.iter().find(|e| e.title == "Sin guid").unwrap();
    let eb = b.episodes.iter().find(|e| e.title == "Sin guid").unwrap();
    assert_eq!(ea.id, eb.id);
    assert_eq!(ea.id.len(), 16);
    assert_eq!(
        ea.id,
        podcasts::model::episode_id(&a.show.id, None, "https://example.com/noguid.mp3")
    );
}

#[test]
fn ties_keep_feed_order() {
    let xml = br#"<rss><channel><title>T</title>
      <item><title>A</title><enclosure url="http://x/a.mp3"/><pubDate>basura</pubDate></item>
      <item><title>B</title><enclosure url="http://x/b.mp3"/><pubDate>basura</pubDate></item>
      <item><title>C</title><enclosure url="http://x/c.mp3"/><pubDate>basura</pubDate></item>
    </channel></rss>"#;
    let f = parse_feed(xml, URL).unwrap();
    let t: Vec<_> = f.episodes.iter().map(|e| e.title.as_str()).collect();
    assert_eq!(t, ["A", "B", "C"]);
}

#[test]
fn invalid_xml_is_error() {
    assert!(parse_feed(b"<rss><channel><title>x</channel>", URL).is_err());
    assert!(parse_feed(b"", URL).is_err());
}

#[test]
fn parse_duration_formats() {
    let s = Duration::from_secs;
    assert_eq!(parse_duration("3600"), Some(s(3600)));
    assert_eq!(parse_duration("5:30"), Some(s(330)));
    assert_eq!(parse_duration("01:02:03"), Some(s(3723)));
    assert_eq!(parse_duration(" 10:00 "), Some(s(600)));
    assert_eq!(parse_duration(""), None);
    assert_eq!(parse_duration("abc"), None);
    assert_eq!(parse_duration("1:2:3:4"), None);
    assert_eq!(parse_duration("1:xx"), None);
}

#[test]
fn strip_html_basics() {
    assert_eq!(strip_html("<p>a&nbsp;&lt;b&gt;  &quot;c&quot; &#39;d&#39;</p>\n e"), "a <b> \"c\" 'd' e");
}

#[test]
fn parses_alpha_zone_dates() {
    // Todas son 2024-11-05 18:00:00 UTC = 1730829600.
    let dates = [
        "Tue, 05 Nov 2024 10:00:00 PST",
        "Tue, 05 Nov 2024 11:00:00 PDT",
        "Tue, 05 Nov 2024 11:00:00 MST",
        "Tue, 05 Nov 2024 12:00:00 MDT",
        "Tue, 05 Nov 2024 12:00:00 CST",
        "Tue, 05 Nov 2024 13:00:00 CDT",
        "Tue, 05 Nov 2024 13:00:00 EST",
        "Tue, 05 Nov 2024 14:00:00 EDT",
        "Tue, 05 Nov 2024 18:00:00 GMT",
        "Tue, 05 Nov 2024 18:00:00 UTC",
        "Tue, 5 Nov 2024 18:00:00 +0000",
        "Tue, 5 Nov 2024 10:00:00 PST",
        "5 Nov 2024 18:00:00 GMT",
        "05 Nov 2024 14:00:00 EDT",
        "  Tue, 05 Nov 2024 10:00:00 PST  ",
    ];
    for date in dates {
        let xml = format!(
            "<rss><channel><title>T</title><item><title>A</title>\
             <enclosure url=\"http://x/a.mp3\"/><pubDate>{date}</pubDate></item></channel></rss>"
        );
        let f = parse_feed(xml.as_bytes(), URL).unwrap();
        assert_eq!(f.episodes[0].published_at, 1_730_829_600, "{date}");
    }
}

#[test]
fn decodes_html_entities_in_titles_and_authors() {
    let xml = r#"<?xml version="1.0"?><rss xmlns:itunes="http://www.itunes.com/dtds/podcast-1.0.dtd"><channel>
<title><![CDATA[Fútbol &amp; más&nbsp;hoy]]></title><itunes:author>Ana &#39;la&#x20;&quot;jefa&quot;</itunes:author>
<item><title><![CDATA[Tom &amp; Jerry &#233;]]></title><guid>g</guid>
<enclosure url="https://e.com/1.mp3" type="audio/mpeg"/></item></channel></rss>"#;
    let f = parse_feed(xml.as_bytes(), URL).unwrap();
    assert_eq!(f.show.title, "Fútbol & más hoy");
    assert_eq!(f.show.author, "Ana 'la \"jefa\"");
    assert_eq!(f.episodes[0].title, "Tom & Jerry é");
}

#[test]
fn parses_latin1_feed() {
    let mut xml = b"<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?><rss version=\"2.0\"><channel><title>Tot costa</title><description>per".to_vec();
    xml.push(0xF2); // «ò» en ISO-8859-1
    xml.extend_from_slice(b" aix\xED</description><item><title>R\xE0dio</title><guid>g</guid><pubDate>Mon, 01 Jan 2024 10:00:00 +0100</pubDate><enclosure url=\"https://e.com/1.mp3\" type=\"audio/mpeg\"/></item></channel></rss>");
    let f = parse_feed(&xml, URL).unwrap();
    assert_eq!(f.episodes[0].title, "Ràdio");
}
