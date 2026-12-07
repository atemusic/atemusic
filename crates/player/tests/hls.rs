use player::hls::{parse, widevine_init_data, HlsError, Playlist, WIDEVINE_KEYFORMAT};

fn base() -> url::Url {
    url::Url::parse("https://h/p/x.m3u8").unwrap()
}

#[test]
fn media_with_byteranges_and_widevine_key() {
    let t = "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-KEY:METHOD=SAMPLE-AES,URI=\"skd://x\",KEYFORMAT=\"com.apple.streamingkeydelivery\"\n#EXT-X-KEY:METHOD=SAMPLE-AES-CTR,URI=\"data:text/plain;base64,AQID\",KEYFORMAT=\"urn:uuid:edef8ba9-79d6-4ace-a3c8-27dcd51d21ed\"\n#EXT-X-MAP:URI=\"a.mp4\",BYTERANGE=\"700@0\"\n#EXTINF:10.0,\n#EXT-X-BYTERANGE:1000@700\na.mp4\n#EXTINF:5.5,\n#EXT-X-BYTERANGE:500\na.mp4\n#EXT-X-ENDLIST\n";
    let Playlist::Media(m) = parse(t, &base()).unwrap() else {
        panic!("esperaba media playlist")
    };
    assert_eq!(m.init.range, Some(0..700));
    assert_eq!(m.init.uri.as_str(), "https://h/p/a.mp4");
    assert_eq!(m.segments.len(), 2);
    assert_eq!(m.segments[0].resource.range, Some(700..1700));
    assert_eq!(m.segments[0].resource.uri.as_str(), "https://h/p/a.mp4");
    assert_eq!(m.segments[0].duration, 10.0);
    assert_eq!(m.segments[1].resource.range, Some(1700..2200));
    assert_eq!(m.segments[1].duration, 5.5);
    let key = m.key.as_ref().unwrap();
    assert_eq!(key.method, "SAMPLE-AES-CTR");
    assert_eq!(key.keyformat.as_deref(), Some(WIDEVINE_KEYFORMAT));
    assert_eq!(widevine_init_data(key), Some(vec![1, 2, 3]));
}

#[test]
fn master_variants() {
    let t = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=256000,CODECS=\"mp4a.40.2\"\nv.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=512000\nhttps://cdn/w.m3u8\n";
    let Playlist::Master(v) = parse(t, &base()).unwrap() else {
        panic!("esperaba master playlist")
    };
    assert_eq!(v.len(), 2);
    assert_eq!(v[0].bandwidth, 256000);
    assert_eq!(v[0].codecs.as_deref(), Some("mp4a.40.2"));
    assert_eq!(v[0].uri.as_str(), "https://h/p/v.m3u8");
    assert_eq!(v[1].bandwidth, 512000);
    assert_eq!(v[1].codecs, None);
    assert_eq!(v[1].uri.as_str(), "https://cdn/w.m3u8");
}

#[test]
fn not_m3u8_is_error() {
    assert!(parse("hola", &base()).is_err());
    assert!(parse("", &base()).is_err());
}

#[test]
fn missing_map_is_error() {
    let t = "#EXTM3U\n#EXTINF:10.0,\na.mp4\n";
    assert_eq!(parse(t, &base()), Err(HlsError::MissingMap));
}

#[test]
fn segment_without_extinf_is_error() {
    let t = "#EXTM3U\n#EXT-X-MAP:URI=\"a.mp4\"\na.mp4\n";
    assert!(parse(t, &base()).is_err());
}

#[test]
fn trailing_extinf_without_uri_is_error() {
    let t = "#EXTM3U\n#EXT-X-MAP:URI=\"a.mp4\"\n#EXTINF:10.0,\n";
    assert!(parse(t, &base()).is_err());
}

#[test]
fn byterange_continuation_is_per_uri() {
    let t = "#EXTM3U\n#EXT-X-MAP:URI=\"a.mp4\",BYTERANGE=\"100@0\"\n#EXTINF:1.0,\n#EXT-X-BYTERANGE:50@100\na.mp4\n#EXTINF:1.0,\nb.mp4\n#EXTINF:1.0,\n#EXT-X-BYTERANGE:10@0\nb.mp4\n#EXTINF:1.0,\n#EXT-X-BYTERANGE:10\nb.mp4\n";
    let Playlist::Media(m) = parse(t, &base()).unwrap() else {
        panic!("esperaba media playlist")
    };
    assert_eq!(m.segments[0].resource.range, Some(100..150));
    assert_eq!(m.segments[1].resource.range, None);
    assert_eq!(m.segments[2].resource.range, Some(0..10));
    assert_eq!(m.segments[3].resource.range, Some(10..20));
}

#[test]
fn non_widevine_keys_are_ignored() {
    let t = "#EXTM3U\n#EXT-X-KEY:METHOD=SAMPLE-AES,URI=\"skd://x\",KEYFORMAT=\"com.apple.streamingkeydelivery\"\n#EXT-X-MAP:URI=\"a.mp4\"\n#EXTINF:1.0,\na.mp4\n";
    let Playlist::Media(m) = parse(t, &base()).unwrap() else {
        panic!("esperaba media playlist")
    };
    assert!(m.key.is_none());
    assert_eq!(m.init.range, None);
}

#[test]
fn widevine_init_data_rejects_bad_input() {
    use player::hls::KeyInfo;
    let key = |uri: &str| KeyInfo {
        method: "SAMPLE-AES-CTR".into(),
        uri: uri.into(),
        keyformat: Some(WIDEVINE_KEYFORMAT.into()),
    };
    assert_eq!(widevine_init_data(&key("https://no-data/")), None);
    assert_eq!(widevine_init_data(&key("data:text/plain;base64,@@@")), None);
    assert_eq!(widevine_init_data(&key("data:text/plain;base64,AQI=")), Some(vec![1, 2]));
}

#[test]
fn truncated_inputs_do_not_panic() {
    let inputs = [
        "#EXTM3U\n#EXT-X-MAP:URI=\"a.mp4\",BYTERANGE=\"",
        "#EXTM3U\n#EXT-X-MAP:URI=\"a.mp4\",BYTERANGE=\"5@x\"\n",
        "#EXTM3U\n#EXT-X-MAP:URI=\"a.mp4\"\n#EXTINF:abc,\na.mp4\n",
        "#EXTM3U\n#EXT-X-MAP:URI=\"a.mp4\"\n#EXTINF:1.0,\n#EXT-X-BYTERANGE:\na.mp4\n",
        "#EXTM3U\n#EXT-X-STREAM-INF:CODECS=\"x\"\nv.m3u8\n",
        "#EXTM3U\n#EXT-X-KEY:METHOD=SAMPLE-AES-CTR,URI=\"data:",
    ];
    for t in inputs {
        let _ = parse(t, &base());
    }
}

#[test]
fn key_without_keyformat_yields_widevine_header_from_kid() {
    use player::hls::{parse, widevine_init_data, Playlist};
    let text = "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-KEY:METHOD=ISO-23001-7,URI=\"data:;base64,AAAAABHUKUEAHX/lXCcP7w==\"\n#EXT-X-MAP:URI=\"a.mp4\",BYTERANGE=\"1006@0\"\n#EXTINF:9.9,\n#EXT-X-BYTERANGE:100@1006\na.mp4\n#EXT-X-ENDLIST\n";
    let base = url::Url::parse("https://x.test/a.m3u8").unwrap();
    let Playlist::Media(m) = parse(text, &base).unwrap() else { panic!() };
    let key = m.key.expect("clave sin KEYFORMAT");
    let data = widevine_init_data(&key).unwrap();
    assert_eq!(&data[..4], &[0x08, 0x01, 0x12, 0x10]);
    assert_eq!(&data[4..], &[0,0,0,0,0x11,0xd4,0x29,0x41,0,0x1d,0x7f,0xe5,0x5c,0x27,0x0f,0xef]);
}

const WV: &str = "urn:uuid:edef8ba9-79d6-4ace-a3c8-27dcd51d21ed";

#[test]
fn key_rotation_per_segment() {
    let t = format!(
        "#EXTM3U\n#EXT-X-MAP:URI=\"a.mp4\"\n#EXT-X-KEY:METHOD=SAMPLE-AES-CTR,URI=\"data:;base64,AAAA\",KEYFORMAT=\"{WV}\"\n#EXTINF:10.0,\na.mp4\n#EXTINF:5.0,\na.mp4\n#EXT-X-KEY:METHOD=SAMPLE-AES-CTR,URI=\"data:;base64,AQID\",KEYFORMAT=\"{WV}\"\n#EXTINF:5.0,\na.mp4\n"
    );
    let Playlist::Media(m) = parse(&t, &base()).unwrap() else {
        panic!("esperaba media playlist")
    };
    assert_eq!(m.segments.len(), 3);
    let k0 = m.segments[0].key.as_ref().expect("segmento 0 sin clave");
    let k2 = m.segments[2].key.as_ref().expect("segmento 2 sin clave");
    assert_ne!(k0.uri, k2.uri);
    assert_eq!(k2.uri, "data:;base64,AQID");
    assert_eq!(m.segments[1].key.as_ref().map(|k| &k.uri), Some(&k0.uri));
    // MediaPlaylist.key conserva la primera clave, por compatibilidad con el CLI.
    assert_eq!(m.key.as_ref().map(|k| &k.uri), Some(&k0.uri));
}

#[test]
fn method_none_clears_key() {
    let t = format!(
        "#EXTM3U\n#EXT-X-MAP:URI=\"a.mp4\"\n#EXT-X-KEY:METHOD=SAMPLE-AES-CTR,URI=\"data:;base64,AAAA\",KEYFORMAT=\"{WV}\"\n#EXTINF:10.0,\na.mp4\n#EXT-X-KEY:METHOD=NONE\n#EXTINF:5.0,\na.mp4\n"
    );
    let Playlist::Media(m) = parse(&t, &base()).unwrap() else {
        panic!("esperaba media playlist")
    };
    assert!(m.segments[0].key.is_some());
    assert_eq!(m.segments[1].key, None);
}

#[test]
fn segment_for_time_offsets() {
    use player::hls::{segment_for_time, total_duration};
    use std::time::Duration;
    let t = "#EXTM3U\n#EXT-X-MAP:URI=\"a.mp4\"\n#EXTINF:10.0,\na.mp4\n#EXTINF:5.5,\na.mp4\n";
    let Playlist::Media(m) = parse(t, &base()).unwrap() else {
        panic!("esperaba media playlist")
    };
    assert_eq!(total_duration(&m), Duration::from_millis(15_500));
    assert_eq!(
        segment_for_time(&m, Duration::from_secs(12)),
        Some((1, Duration::from_secs(2)))
    );
    assert_eq!(segment_for_time(&m, Duration::from_secs(0)), Some((0, Duration::ZERO)));
    assert_eq!(segment_for_time(&m, Duration::from_millis(15_500)), None);
    assert_eq!(segment_for_time(&m, Duration::from_secs(999)), None);
}

#[test]
fn widevine_key_id_from_raw_and_header() {
    use player::hls::{widevine_key_id, KeyInfo};
    let key = |b64: &str| KeyInfo { method: "SAMPLE-AES-CTR".into(), uri: format!("data:;base64,{b64}"), keyformat: None };
    // 16 bytes: AAAAABHUKUEAHX/lXCcP7w==
    assert_eq!(
        widevine_key_id(&key("AAAAABHUKUEAHX/lXCcP7w==")).unwrap(),
        [0, 0, 0, 0, 0x11, 0xd4, 0x29, 0x41, 0, 0x1d, 0x7f, 0xe5, 0x5c, 0x27, 0x0f, 0xef]
    );
    // WidevineCencHeader: 08 01 12 10 <kid> 22 01 41 (content_id)
    let mut h = vec![0x08, 0x01, 0x12, 0x10];
    h.extend_from_slice(&[7u8; 16]);
    h.extend_from_slice(&[0x22, 0x01, 0x41]);
    let enc = base64_for_test(&h);
    assert_eq!(widevine_key_id(&key(&enc)).unwrap(), [7u8; 16]);
    assert_eq!(widevine_key_id(&key("AQID")), None);
}

fn base64_for_test(b: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::new();
    for c in b.chunks(3) {
        let n = (u32::from(c[0]) << 16) | (u32::from(*c.get(1).unwrap_or(&0)) << 8) | u32::from(*c.get(2).unwrap_or(&0));
        for k in 0..4 {
            if k <= c.len() {
                s.push(T[((n >> (18 - 6 * k)) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}
