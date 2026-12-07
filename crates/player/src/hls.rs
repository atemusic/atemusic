//! Parser de playlists HLS (m3u8) de Apple Music: master y media playlists,
//! `EXT-X-MAP`, `EXT-X-BYTERANGE` y `EXT-X-KEY` de Widevine.
//!
//! Parser escrito a mano; no depende de ningún crate de m3u8.

use std::collections::HashMap;
use std::fmt;
use std::ops::Range;
use std::time::Duration;

use url::Url;

/// `KEYFORMAT` que identifica la licencia de Widevine en `EXT-X-KEY`.
pub const WIDEVINE_KEYFORMAT: &str = "urn:uuid:edef8ba9-79d6-4ace-a3c8-27dcd51d21ed";

#[derive(Debug, Clone, PartialEq)]
pub enum Playlist {
    Master(Vec<Variant>),
    Media(MediaPlaylist),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Variant {
    pub uri: Url,
    pub bandwidth: u64,
    pub codecs: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MediaPlaylist {
    pub init: ByteRangeUri,
    pub key: Option<KeyInfo>,
    pub segments: Vec<Segment>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ByteRangeUri {
    pub uri: Url,
    pub range: Option<Range<u64>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Segment {
    pub resource: ByteRangeUri,
    pub duration: f64,
    /// `EXT-X-KEY` vigente en este segmento (`None` si no hay clave o `METHOD=NONE`).
    pub key: Option<KeyInfo>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct KeyInfo {
    pub method: String,
    pub uri: String,
    pub keyformat: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum HlsError {
    /// La primera línea no es `#EXTM3U`.
    NotM3u8,
    /// Falta un atributo obligatorio de una etiqueta.
    MissingAttribute(&'static str),
    /// El valor de una etiqueta no es válido.
    InvalidValue(&'static str),
    /// Una URI relativa no se pudo resolver contra la base.
    InvalidUri,
    /// La media playlist no tiene `EXT-X-MAP`.
    MissingMap,
    /// Una URI de segmento sin `EXTINF` previo.
    MissingExtInf,
    /// `EXTINF` sin URI de segmento después.
    DanglingExtInf,
    /// `EXT-X-STREAM-INF` sin URI de variante después.
    DanglingStreamInf,
}

impl fmt::Display for HlsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HlsError::NotM3u8 => write!(f, "la playlist no empieza por #EXTM3U"),
            HlsError::MissingAttribute(a) => write!(f, "falta el atributo {a}"),
            HlsError::InvalidValue(t) => write!(f, "invalid value in {t}"),
            HlsError::InvalidUri => write!(f, "invalid URI in the playlist"),
            HlsError::MissingMap => write!(f, "la media playlist no tiene EXT-X-MAP"),
            HlsError::MissingExtInf => write!(f, "segmento sin EXTINF previo"),
            HlsError::DanglingExtInf => write!(f, "EXTINF sin URI de segmento"),
            HlsError::DanglingStreamInf => write!(f, "EXT-X-STREAM-INF sin URI de variante"),
        }
    }
}

impl std::error::Error for HlsError {}

/// Parsea una playlist. Las URIs relativas se resuelven contra `base`.
pub fn parse(text: &str, base: &Url) -> Result<Playlist, HlsError> {
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    if lines.next() != Some("#EXTM3U") {
        return Err(HlsError::NotM3u8);
    }

    let mut st = State::default();
    let mut variants = Vec::new();
    let mut segments = Vec::new();

    for line in lines {
        if let Some(rest) = line.strip_prefix("#EXT-X-STREAM-INF:") {
            let a = parse_attributes(rest);
            let bandwidth = a
                .get("BANDWIDTH")
                .ok_or(HlsError::MissingAttribute("BANDWIDTH"))?
                .parse::<u64>()
                .map_err(|_| HlsError::InvalidValue("EXT-X-STREAM-INF"))?;
            st.pending_variant = Some((bandwidth, a.get("CODECS").cloned()));
        } else if let Some(rest) = line.strip_prefix("#EXT-X-KEY:") {
            let a = parse_attributes(rest);
            if a.get("METHOD").map(String::as_str) == Some("NONE") {
                // `METHOD=NONE` no lleva URI: deja de haber clave desde aquí.
                st.key = None;
            } else {
                // Apple sirve la clave de las variantes `ctrp` sin KEYFORMAT (solo el key id).
                let kf = a.get("KEYFORMAT").map(String::as_str);
                if kf == Some(WIDEVINE_KEYFORMAT) || kf.is_none() {
                    let info = KeyInfo {
                        method: require(&a, "METHOD")?.to_string(),
                        uri: require(&a, "URI")?.to_string(),
                        keyformat: a.get("KEYFORMAT").cloned(),
                    };
                    if st.first_key.is_none() {
                        st.first_key = Some(info.clone());
                    }
                    st.key = Some(info);
                }
            }
        } else if let Some(rest) = line.strip_prefix("#EXT-X-MAP:") {
            if st.init.is_none() {
                let a = parse_attributes(rest);
                let uri = resolve(base, require(&a, "URI")?)?;
                let spec = match a.get("BYTERANGE") {
                    Some(v) => Some(parse_byterange(v, "EXT-X-MAP")?),
                    None => None,
                };
                let range = st.resolve_range(&uri, spec)?;
                st.init = Some(ByteRangeUri { uri, range });
            }
        } else if let Some(rest) = line.strip_prefix("#EXTINF:") {
            let value = rest.split(',').next().unwrap_or("").trim();
            let duration = value
                .parse::<f64>()
                .map_err(|_| HlsError::InvalidValue("EXTINF"))?;
            st.pending_duration = Some(duration);
        } else if let Some(rest) = line.strip_prefix("#EXT-X-BYTERANGE:") {
            st.pending_byterange = Some(parse_byterange(rest, "EXT-X-BYTERANGE")?);
        } else if line.starts_with('#') {
            // Etiqueta que no usamos.
        } else {
            let uri = resolve(base, line)?;
            if let Some((bandwidth, codecs)) = st.pending_variant.take() {
                variants.push(Variant {
                    uri,
                    bandwidth,
                    codecs,
                });
            } else {
                let duration = st.pending_duration.take().ok_or(HlsError::MissingExtInf)?;
                let spec = st.pending_byterange.take();
                let range = st.resolve_range(&uri, spec)?;
                segments.push(Segment {
                    resource: ByteRangeUri { uri, range },
                    duration,
                    key: st.key.clone(),
                });
            }
        }
    }

    if st.pending_variant.is_some() {
        return Err(HlsError::DanglingStreamInf);
    }
    if st.pending_duration.is_some() {
        return Err(HlsError::DanglingExtInf);
    }

    if !variants.is_empty() {
        return Ok(Playlist::Master(variants));
    }
    let init = st.init.ok_or(HlsError::MissingMap)?;
    Ok(Playlist::Media(MediaPlaylist {
        init,
        key: st.first_key,
        segments,
    }))
}

/// Duración total de la media playlist (suma de los `EXTINF`).
pub fn total_duration(pl: &MediaPlaylist) -> Duration {
    pl.segments
        .iter()
        .map(|s| Duration::from_secs_f64(s.duration))
        .sum()
}

/// Segmento que contiene el instante `t` y el desplazamiento de `t` dentro de él.
/// Devuelve `None` si `t` es mayor o igual que la duración total.
pub fn segment_for_time(pl: &MediaPlaylist, t: Duration) -> Option<(usize, Duration)> {
    let mut start = Duration::ZERO;
    for (i, seg) in pl.segments.iter().enumerate() {
        let end = start + Duration::from_secs_f64(seg.duration);
        if t < end {
            return Some((i, t - start));
        }
        start = end;
    }
    None
}

/// Devuelve los datos de inicialización de Widevine (PSSH) de un `EXT-X-KEY`:
/// el base64 que sigue a la última `,` de una URI `data:`.
pub fn widevine_init_data(key: &KeyInfo) -> Option<Vec<u8>> {
    let data = key.uri.strip_prefix("data:")?;
    let (_, b64) = data.rsplit_once(',')?;
    let raw = base64_decode(b64)?;
    if raw.len() == 16 {
        // Solo un key id: se construye un WidevineCencHeader (algorithm=AESCTR, key_id).
        let mut v = vec![0x08, 0x01, 0x12, 0x10];
        v.extend_from_slice(&raw);
        return Some(v);
    }
    Some(raw)
}

/// Key id (16 bytes) de un `EXT-X-KEY` de Widevine: el propio dato si son 16 bytes, o el
/// primer campo `key_id` (campo 2) del `WidevineCencHeader`, con o sin caja `pssh`.
pub fn widevine_key_id(key: &KeyInfo) -> Option<[u8; 16]> {
    let data = widevine_init_data(key)?;
    let mut buf: &[u8] = &data;
    if buf.len() > 32 && &buf[4..8] == b"pssh" {
        buf = buf.get(32..)?;
    }
    let mut i = 0;
    while i < buf.len() {
        let tag = buf[i];
        i += 1;
        match tag & 7 {
            0 => {
                while *buf.get(i)? & 0x80 != 0 {
                    i += 1;
                }
                i += 1;
            }
            2 => {
                let mut len = 0usize;
                let mut shift = 0;
                loop {
                    let b = *buf.get(i)?;
                    i += 1;
                    len |= usize::from(b & 0x7f).checked_shl(shift)?;
                    shift += 7;
                    if b & 0x80 == 0 || shift > 28 {
                        break;
                    }
                }
                let field = buf.get(i..i.checked_add(len)?)?;
                if tag >> 3 == 2 && len == 16 {
                    return field.try_into().ok();
                }
                i += len;
            }
            _ => return None,
        }
    }
    None
}

#[derive(Default)]
struct State {
    init: Option<ByteRangeUri>,
    key: Option<KeyInfo>,
    /// Primera clave Widevine vista en la playlist (`MediaPlaylist.key`).
    first_key: Option<KeyInfo>,
    pending_variant: Option<(u64, Option<String>)>,
    pending_duration: Option<f64>,
    pending_byterange: Option<(u64, Option<u64>)>,
    /// Offset donde continúa el siguiente `EXT-X-BYTERANGE` sin `@`, por URI.
    next_offset: HashMap<Url, u64>,
}

impl State {
    /// Convierte un `BYTERANGE` (`len[@off]`) en un rango absoluto. Sin `@`,
    /// el rango continúa donde terminó el anterior del mismo recurso.
    fn resolve_range(
        &mut self,
        uri: &Url,
        spec: Option<(u64, Option<u64>)>,
    ) -> Result<Option<Range<u64>>, HlsError> {
        let Some((len, off)) = spec else {
            return Ok(None);
        };
        let start = off.unwrap_or_else(|| self.next_offset.get(uri).copied().unwrap_or(0));
        let end = start
            .checked_add(len)
            .ok_or(HlsError::InvalidValue("EXT-X-BYTERANGE"))?;
        self.next_offset.insert(uri.clone(), end);
        Ok(Some(start..end))
    }
}

fn resolve(base: &Url, s: &str) -> Result<Url, HlsError> {
    base.join(s).map_err(|_| HlsError::InvalidUri)
}

fn require<'a>(a: &'a HashMap<String, String>, attr: &'static str) -> Result<&'a str, HlsError> {
    a.get(attr)
        .map(String::as_str)
        .ok_or(HlsError::MissingAttribute(attr))
}

fn parse_byterange(v: &str, tag: &'static str) -> Result<(u64, Option<u64>), HlsError> {
    let mut parts = v.trim().splitn(2, '@');
    let len = parts
        .next()
        .unwrap_or("")
        .parse::<u64>()
        .map_err(|_| HlsError::InvalidValue(tag))?;
    let off = match parts.next() {
        Some(o) => Some(o.parse::<u64>().map_err(|_| HlsError::InvalidValue(tag))?),
        None => None,
    };
    Ok((len, off))
}

/// Parsea una lista de atributos `CLAVE=valor,...` respetando valores entre
/// comillas (que pueden contener comas). Entrada malformada: se ignora el resto.
fn parse_attributes(s: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let mut rest = s.trim();
    while !rest.is_empty() {
        let Some(eq) = rest.find('=') else {
            break;
        };
        let key = rest[..eq].trim().to_string();
        let after = &rest[eq + 1..];
        let (value, next) = if let Some(quoted) = after.strip_prefix('"') {
            match quoted.find('"') {
                Some(end) => (quoted[..end].to_string(), &quoted[end + 1..]),
                None => (quoted.to_string(), ""),
            }
        } else {
            match after.find(',') {
                Some(comma) => (after[..comma].trim().to_string(), &after[comma..]),
                None => (after.trim().to_string(), ""),
            }
        };
        map.insert(key, value);
        rest = next.trim_start_matches([',', ' ']);
    }
    map
}

/// Decodifica base64 estándar. Acepta padding y espacios; rechaza el resto.
fn base64_decode(input: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf: u32 = 0;
    let mut bits: u32 = 0;
    let mut symbols: usize = 0;
    let mut padding = false;
    for c in input.bytes() {
        if c == b'=' {
            padding = true;
            continue;
        }
        if c.is_ascii_whitespace() {
            continue;
        }
        if padding {
            return None;
        }
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        symbols += 1;
        buf = (buf << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
            buf &= (1u32 << bits) - 1;
        }
    }
    // Un bloque de base64 nunca puede tener exactamente 1 símbolo sobrante.
    if symbols % 4 == 1 {
        return None;
    }
    Some(out)
}
