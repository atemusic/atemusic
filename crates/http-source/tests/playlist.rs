use http_source::playlist::{classify, first_stream, is_hls, is_playlist, StreamKind};

#[test]
fn pls_first_file() {
    let body = "[playlist]\n\
                NumberOfEntries=2\n\
                File1=http://radio.example/live.mp3\n\
                Title1=Live\n\
                File2=http://radio.example/backup.mp3\n\
                Version=2\n";
    assert_eq!(
        first_stream(body, "http://radio.example/list.pls").as_deref(),
        Some("http://radio.example/live.mp3")
    );
}

#[test]
fn m3u_skips_comments_and_resolves_relative() {
    let body = "#EXTM3U\n\
                #EXTINF:-1,Radio\n\
                \n\
                stream/live.mp3\n\
                http://other.example/x.mp3\n";
    assert_eq!(
        first_stream(body, "http://host.example/radio/list.m3u").as_deref(),
        Some("http://host.example/radio/stream/live.mp3")
    );
}

#[test]
fn non_ascii_lines_do_not_panic() {
    // "ñandú" tiene bytes multibyte que caen justo en el corte de 6 bytes.
    assert_eq!(
        first_stream("ñandú.mp3\n", "http://host.example/list.m3u").as_deref(),
        Some("http://host.example/%C3%B1and%C3%BA.mp3")
    );
}

#[test]
fn m3u8_is_hls_not_playlist() {
    assert!(!is_playlist("http://x.example/a.m3u8", None));
    assert!(is_hls("http://x.example/a.m3u8", None));
    assert!(is_hls("http://x.example/a.m3u8?token=1", None));
    assert!(!is_hls("http://x.example/a.m3u", None));
}

#[test]
fn playlist_detection_by_extension_and_content_type() {
    assert!(is_playlist("http://x.example/a.pls", None));
    assert!(is_playlist("http://x.example/a.m3u", None));
    assert!(is_playlist("http://x.example/stream", Some("audio/x-scpls")));
    assert!(is_playlist("http://x.example/stream", Some("audio/x-mpegurl")));
    assert!(is_playlist("http://x.example/stream", Some("audio/mpegurl")));
    assert!(!is_playlist("http://x.example/stream.mp3", Some("audio/mpeg")));
    assert!(!is_hls("http://x.example/stream.mp3", Some("audio/mpeg")));
}

#[test]
fn classify_audio_type_beats_extension() {
    assert_eq!(classify("http://x/live.pls", Some("audio/mpeg")), StreamKind::Audio);
    assert_eq!(classify("http://x/a.m3u8", Some("audio/aacp; charset=x")), StreamKind::Audio);
    assert_eq!(classify("http://x/a.m3u8", None), StreamKind::Unsupported);
    assert_eq!(classify("http://x/a.pls", None), StreamKind::Playlist);
    assert_eq!(classify("http://x/o", Some("audio/ogg")), StreamKind::Unsupported);
    assert_eq!(classify("http://x/p", Some("text/html")), StreamKind::Other);
}
