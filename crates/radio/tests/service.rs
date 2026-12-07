mod support;
use radio::model::url_station_id;
use radio::{Radio, RadioError, Station, StationSource, Store};
use std::sync::Arc;
use support::{bytes, serve, typed};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const SEARCH: &[u8] = include_bytes!("fixtures/search.json");
const SEARCH_PATH: &str = "/json/stations/search?name=nectarine&hidebroken=true&order=votes&reverse=true&limit=30";

fn svc(addr: std::net::SocketAddr) -> (Radio, Arc<Store>) {
    let store = Arc::new(Store::open_in_memory().unwrap());
    let r = Radio::new(store.clone(), reqwest::Client::new()).with_base(format!("http://{addr}"));
    (r, store)
}

#[tokio::test]
async fn search_hits_local_server() {
    let (addr, _) = serve(vec![(SEARCH_PATH, bytes(SEARCH))]).await;
    let (r, _) = svc(addr);
    assert_eq!(r.search("nectarine").await.unwrap().len(), 3);
}

#[tokio::test]
async fn search_status_error() {
    let (addr, _) = serve(vec![]).await;
    let (r, _) = svc(addr);
    assert!(matches!(r.search("nectarine").await, Err(RadioError::Status(404))));
}

#[tokio::test]
async fn search_marks_known_favorites() {
    let (addr, _) = serve(vec![(SEARCH_PATH, bytes(SEARCH))]).await;
    let (r, store) = svc(addr);
    let first = r.search("nectarine").await.unwrap();
    assert!(first.iter().all(|s| !s.favorite));
    r.set_favorite(&first[1], true).unwrap();
    assert!(store.station(&first[1].id).unwrap().unwrap().favorite);
    let again = r.search("nectarine").await.unwrap();
    assert_eq!(again.iter().map(|s| s.favorite).collect::<Vec<_>>(), [false, true, false]);
}

#[tokio::test]
async fn add_by_url_saves_favorite() {
    let (addr, _) = serve(vec![("/live", typed("audio/mpeg", &[0xff; 20000]))]).await;
    let (r, store) = svc(addr);
    let url = format!("http://{addr}/live");
    let st: Station = r.add_by_url("Mi radio", &url).await.unwrap();
    assert_eq!(st.id, url_station_id(&url));
    assert_eq!(st.source, StationSource::Url);
    assert!(st.favorite);
    assert_eq!(store.station(&st.id).unwrap().unwrap().name, "Mi radio");
    assert_eq!(store.favorites().unwrap().len(), 1);
}

#[tokio::test]
async fn add_by_url_follows_pls() {
    // la lista usa ruta relativa: la dirección real no se conoce antes de servir
    let (addr, _) = serve(vec![
        ("/radio.pls", typed("audio/x-scpls", b"[playlist]\nFile1=/live\n")),
        ("/live", typed("audio/aacp", &[0u8; 4096])),
    ])
    .await;
    let (r, _) = svc(addr);
    let st = r.add_by_url("Lista", &format!("http://{addr}/radio.pls")).await.unwrap();
    // Se guarda la URL escrita (la lista), no la resuelta: así se vuelve a resolver al reproducir.
    assert_eq!(st.url, format!("http://{addr}/radio.pls"));
    assert_eq!(st.id, url_station_id(&st.url));
}

#[tokio::test]
async fn add_by_url_rejects_html_and_hls() {
    let (addr, _) = serve(vec![
        ("/page", typed("text/html; charset=utf-8", b"<html></html>")),
        ("/hls.m3u8", typed("application/vnd.apple.mpegurl", b"#EXTM3U\n")),
        ("/ogg", typed("application/ogg", b"OggS")),
        ("/opus", typed("audio/opus", b"OggS")),
    ])
    .await;
    let (r, store) = svc(addr);
    let u = |p: &str| format!("http://{addr}{p}");
    assert!(matches!(r.add_by_url("x", &u("/page")).await, Err(RadioError::NotAudio)));
    assert!(matches!(r.add_by_url("x", &u("/hls.m3u8")).await, Err(RadioError::Unsupported)));
    assert!(matches!(r.add_by_url("x", &u("/ogg")).await, Err(RadioError::Unsupported)));
    assert!(matches!(r.add_by_url("x", &u("/opus")).await, Err(RadioError::Unsupported)));
    assert!(matches!(r.add_by_url("x", &u("/nada")).await, Err(RadioError::Status(404))));
    assert!(store.favorites().unwrap().is_empty());
}

#[tokio::test]
async fn clicked_pings_radio_browser_only() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else { return };
            let mut buf = [0u8; 2048];
            let n = s.read(&mut buf).await.unwrap_or(0);
            let head = String::from_utf8_lossy(&buf[..n]).to_string();
            let _ = tx.send(head.split_whitespace().nth(1).unwrap_or("").to_string());
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
        }
    });
    let (r, store) = svc(addr);
    let rb = Station {
        id: "uuid-1".into(),
        name: "A".into(),
        url: "http://x/a".into(),
        homepage: None,
        favicon_url: None,
        codec: None,
        bitrate: None,
        country: None,
        source: StationSource::RadioBrowser,
        favorite: false,
        added_at: 0,
    };
    let by_url = Station { id: "urlid".into(), source: StationSource::Url, ..rb.clone() };
    store.upsert(&rb).unwrap();
    store.upsert(&by_url).unwrap();
    r.clicked("urlid");
    r.clicked("desconocida");
    r.clicked("uuid-1");
    let path = tokio::time::timeout(std::time::Duration::from_secs(5), rx.recv()).await.unwrap().unwrap();
    assert_eq!(path, "/json/url/uuid-1");
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert!(rx.try_recv().is_err());
}

#[test]
fn clicked_without_runtime_is_noop() {
    let r = Radio::new(Arc::new(Store::open_in_memory().unwrap()), reqwest::Client::new());
    r.clicked("lo-que-sea");
}

#[tokio::test]
async fn add_by_url_accepts_missing_content_type() {
    let (addr, _) = serve(vec![
        ("/sin-tipo", support::bytes_no_range(&[0xff; 2000])),
        ("/generico", typed("application/octet-stream", &[0xff; 2000])),
        ("/json", typed("application/json", b"{}")),
    ])
    .await;
    let (r, store) = svc(addr);
    let u = |p: &str| format!("http://{addr}{p}");
    let a = r.add_by_url("A", &u("/sin-tipo")).await.unwrap();
    assert_eq!(a.codec, None);
    r.add_by_url("B", &u("/generico")).await.unwrap();
    assert!(matches!(r.add_by_url("C", &u("/json")).await, Err(RadioError::NotAudio)));
    assert_eq!(store.favorites().unwrap().len(), 2);
}

#[tokio::test]
async fn add_by_url_reads_little() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let sent = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let s2 = sent.clone();
    let server = tokio::spawn(async move {
        let (mut s, _) = listener.accept().await.unwrap();
        let mut buf = [0u8; 2048];
        let _ = s.read(&mut buf).await;
        let head = format!("HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nContent-Length: {}\r\n\r\n", 10 << 20);
        s.write_all(head.as_bytes()).await.unwrap();
        let chunk = [0xffu8; 1024];
        // Escribe a ritmo de directo (los búferes del kernel absorberían todo de golpe)
        // hasta que el cliente corta la conexión.
        while s.write_all(&chunk).await.is_ok() {
            s2.fetch_add(chunk.len(), std::sync::atomic::Ordering::SeqCst);
            tokio::time::sleep(std::time::Duration::from_millis(2)).await;
        }
    });
    let (r, _) = svc(addr);
    r.add_by_url("Grande", &format!("http://{addr}/big")).await.unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(10), server).await.unwrap().unwrap();
    let n = sent.load(std::sync::atomic::Ordering::SeqCst);
    assert!(n < 64 * 1024, "el servidor llegó a enviar {n} bytes");
}

#[tokio::test]
async fn directory_requests_identify_atemusic() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else { return };
            let mut buf = [0u8; 2048];
            let n = s.read(&mut buf).await.unwrap_or(0);
            let head = String::from_utf8_lossy(&buf[..n]).to_string();
            let path = head.split_whitespace().nth(1).unwrap_or("").to_string();
            let ua = head
                .lines()
                .find_map(|l| l.split_once(':').filter(|(k, _)| k.eq_ignore_ascii_case("user-agent")))
                .map(|(_, v)| v.trim().to_string())
                .unwrap_or_default();
            let _ = tx.send((path, ua));
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n[]").await;
        }
    });
    let (r, store) = svc(addr);
    store
        .upsert(&Station {
            id: "uuid-1".into(),
            name: "A".into(),
            url: "http://x/a".into(),
            homepage: None,
            favicon_url: None,
            codec: None,
            bitrate: None,
            country: None,
            source: StationSource::RadioBrowser,
            favorite: false,
            added_at: 0,
        })
        .unwrap();
    r.search("nectarine").await.unwrap();
    r.clicked("uuid-1");
    for _ in 0..2 {
        let (path, ua) = tokio::time::timeout(std::time::Duration::from_secs(5), rx.recv()).await.unwrap().unwrap();
        assert!(path.starts_with("/json/stations/search") || path == "/json/url/uuid-1", "{path}");
        assert_eq!(ua, "atemusic/0.1", "{path}");
    }
}

#[tokio::test]
async fn add_by_url_rejects_oversized_playlist() {
    let big = format!("/s{}\n", "x".repeat(http_source::playlist::MAX_LIST_BYTES + 1));
    let (addr, _) = serve(vec![("/big.m3u", typed("audio/x-mpegurl", big.as_bytes()))]).await;
    let (r, _) = svc(addr);
    let e = r.add_by_url("x", &format!("http://{addr}/big.m3u")).await;
    assert!(matches!(e, Err(RadioError::Unsupported)), "se esperaba Unsupported");
}
