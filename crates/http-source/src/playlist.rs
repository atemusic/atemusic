//! Listas de reproducción de radio (`.pls`, `.m3u`) y detección de HLS (`.m3u8`).

use reqwest::Url;

const PLS_TYPES: &[&str] = &["audio/x-scpls"];
const M3U_TYPES: &[&str] = &["audio/x-mpegurl", "audio/mpegurl"];
const HLS_TYPES: &[&str] = &["application/vnd.apple.mpegurl", "application/x-mpegurl"];

/// Ruta de la URL en minúsculas, sin query ni fragmento.
fn path_lower(url: &str) -> String {
    url.split(['?', '#']).next().unwrap_or("").to_ascii_lowercase()
}

/// Tipo MIME sin parámetros (`; charset=...`), en minúsculas.
fn mime(content_type: Option<&str>) -> Option<String> {
    content_type.map(|ct| ct.split(';').next().unwrap_or("").trim().to_ascii_lowercase())
}

fn mime_in(content_type: Option<&str>, types: &[&str]) -> bool {
    mime(content_type).is_some_and(|m| types.contains(&m.as_str()))
}

/// `true` si la URL o el tipo indican una lista `.pls` o `.m3u` (no HLS).
pub fn is_playlist(url: &str, content_type: Option<&str>) -> bool {
    let path = path_lower(url);
    path.ends_with(".pls")
        || path.ends_with(".m3u")
        || mime_in(content_type, PLS_TYPES)
        || mime_in(content_type, M3U_TYPES)
}

/// `true` si la URL o el tipo indican un flujo HLS (`.m3u8`).
pub fn is_hls(url: &str, content_type: Option<&str>) -> bool {
    path_lower(url).ends_with(".m3u8") || mime_in(content_type, HLS_TYPES)
}

/// Primer stream de una lista: `File1=` en PLS, o la primera línea no comentario en M3U.
/// Las rutas relativas se resuelven contra `base`.
pub fn first_stream(body: &str, base: &str) -> Option<String> {
    let lines = || body.lines().map(str::trim);
    let is_pls = lines().any(|l| l.get(..6).is_some_and(|p| p.eq_ignore_ascii_case("file1=")));
    let raw = if is_pls {
        lines().find_map(|l| {
            let (key, value) = l.split_once('=')?;
            (key.trim().eq_ignore_ascii_case("file1")).then(|| value.trim().to_string())
        })
    } else {
        lines().find(|l| !l.is_empty() && !l.starts_with('#')).map(str::to_string)
    }?;
    if raw.is_empty() {
        return None;
    }
    Url::parse(base).ok()?.join(&raw).ok().map(|u| u.to_string())
}

/// Qué es una respuesta HTTP de una URL de radio. Criterio único para reproducir y para dar de alta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamKind {
    /// MP3 o ADTS-AAC por su tipo MIME (manda sobre la extensión de la URL).
    Audio,
    /// Lista `.pls`/`.m3u`: hay que seguir a su primer stream.
    Playlist,
    /// HLS, Ogg u Opus: no soportado.
    Unsupported,
    /// Cualquier otra cosa (sin tipo, HTML, ...).
    Other,
}

const AUDIO_TYPES: &[&str] = &["audio/mpeg", "audio/aac", "audio/aacp", "audio/mp3", "audio/x-aac"];
const OGG_TYPES: &[&str] = &["application/ogg", "audio/ogg", "audio/opus"];

/// Clasifica una respuesta por su URL final y su `Content-Type`.
pub fn classify(url: &str, content_type: Option<&str>) -> StreamKind {
    if mime_in(content_type, AUDIO_TYPES) {
        StreamKind::Audio
    } else if is_hls(url, content_type) {
        StreamKind::Unsupported
    } else if is_playlist(url, content_type) {
        StreamKind::Playlist
    } else if mime_in(content_type, OGG_TYPES) {
        StreamKind::Unsupported
    } else {
        StreamKind::Other
    }
}

/// Saltos máximos de lista (`.pls`/`.m3u` que apunta a otra lista).
pub const MAX_LIST_HOPS: usize = 2;
/// Tope del cuerpo de una lista `.pls`/`.m3u`.
pub const MAX_LIST_BYTES: usize = 64 * 1024;
