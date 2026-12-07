use http_source::icy::{parse_stream_title, IcyReader};
use std::io::{Cursor, Read};
use std::sync::{Arc, Mutex};

/// Construye un stream ICY: tras cada `metaint` bytes de audio va un bloque de metadatos
/// (1 byte `n` + `n × 16` bytes rellenos con `\0`). `titles[i]` es el título del bloque i;
/// cadena vacía significa bloque sin metadatos (n = 0).
fn icy_stream(audio: &[u8], metaint: usize, titles: &[&str]) -> Vec<u8> {
    let mut out = Vec::new();
    for (i, chunk) in audio.chunks(metaint).enumerate() {
        out.extend_from_slice(chunk);
        if chunk.len() == metaint {
            let title = titles.get(i).copied().unwrap_or("");
            if title.is_empty() {
                out.push(0);
            } else {
                let mut meta = format!("StreamTitle='{title}';StreamUrl='';").into_bytes();
                while meta.len() % 16 != 0 {
                    meta.push(0);
                }
                out.push((meta.len() / 16) as u8);
                out.extend_from_slice(&meta);
            }
        }
    }
    out
}

/// Lector que entrega como máximo 3 bytes por llamada.
struct Trickle<R>(R);
impl<R: Read> Read for Trickle<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = buf.len().min(3);
        self.0.read(&mut buf[..n])
    }
}

fn audio(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i % 251) as u8).collect()
}

fn new_title() -> Arc<Mutex<Option<String>>> {
    Arc::new(Mutex::new(None))
}

#[test]
fn icy_strips_metadata_blocks() {
    let original = audio(100);
    let stream = icy_stream(&original, 16, &["A - Uno", "", "B - Dos"]);
    assert!(stream.len() > original.len());

    let mut out = Vec::new();
    IcyReader::new(Cursor::new(stream), Some(16), new_title())
        .read_to_end(&mut out)
        .unwrap();
    assert_eq!(out, original);
}

#[test]
fn icy_reports_title_changes() {
    let original = audio(80);
    let stream = icy_stream(&original, 16, &["A - Uno", "A - Uno", "B - Dos"]);
    let title = new_title();

    let mut out = Vec::new();
    IcyReader::new(Cursor::new(stream), Some(16), Arc::clone(&title))
        .read_to_end(&mut out)
        .unwrap();

    assert_eq!(out, original);
    assert_eq!(title.lock().unwrap().as_deref(), Some("B - Dos"));
}

#[test]
fn icy_empty_title_is_not_reported() {
    let original = audio(48);
    let stream = icy_stream(&original, 16, &["Primero", "", ""]);
    let title = new_title();

    let mut out = Vec::new();
    IcyReader::new(Cursor::new(stream), Some(16), Arc::clone(&title))
        .read_to_end(&mut out)
        .unwrap();

    assert_eq!(out, original);
    assert_eq!(title.lock().unwrap().as_deref(), Some("Primero"));
}

#[test]
fn icy_title_latin1_fallback() {
    assert_eq!(
        parse_stream_title(b"StreamTitle='Caf\xe9';").as_deref(),
        Some("Café")
    );
    assert_eq!(
        parse_stream_title("StreamTitle='Café';".as_bytes()).as_deref(),
        Some("Café")
    );
}

#[test]
fn icy_title_takes_until_semicolon_and_allows_quotes() {
    assert_eq!(
        parse_stream_title(b"StreamTitle='It's me';StreamUrl='';\0\0").as_deref(),
        Some("It's me")
    );
    assert_eq!(parse_stream_title(b"StreamUrl='';\0"), None);
    assert_eq!(parse_stream_title(b"StreamTitle='';\0"), None);
}

#[test]
fn icy_without_metaint_passthrough() {
    let original = audio(64);
    let title = new_title();

    let mut out = Vec::new();
    IcyReader::new(Cursor::new(original.clone()), None, Arc::clone(&title))
        .read_to_end(&mut out)
        .unwrap();

    assert_eq!(out, original);
    assert!(title.lock().unwrap().is_none());
}

#[test]
fn icy_handles_short_reads() {
    let original = audio(100);
    let stream = icy_stream(&original, 16, &["A - Uno", "", "B - Dos"]);
    let title = new_title();

    let mut out = Vec::new();
    IcyReader::new(Trickle(Cursor::new(stream)), Some(16), Arc::clone(&title))
        .read_to_end(&mut out)
        .unwrap();

    assert_eq!(out, original);
    assert_eq!(title.lock().unwrap().as_deref(), Some("B - Dos"));
}
