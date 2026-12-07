use crate::model::{episode_id, show_id, Episode, Show};
use quick_xml::events::{BytesStart, Event};
use quick_xml::encoding::Decoder;
use quick_xml::{Reader, XmlVersion};
use std::collections::HashSet;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use time::format_description::well_known::Rfc2822;
use time::OffsetDateTime;

#[derive(Debug, Clone)]
pub struct ParsedFeed {
    pub show: Show,
    /// Del más nuevo al más antiguo.
    pub episodes: Vec<Episode>,
}

#[derive(Debug, thiserror::Error)]
pub enum FeedError {
    #[error("invalid feed: {0}")]
    Invalid(String),
}

#[derive(Default)]
struct RawItem {
    title: String,
    guid: String,
    pub_date: String,
    duration: String,
    description: String,
    audio_url: Option<String>,
    mime: Option<String>,
    artwork: Option<String>,
}

fn attr(e: &BytesStart, name: &str, dec: Decoder) -> Option<String> {
    let a = e.try_get_attribute(name).ok()??;
    let v = a.decoded_and_normalized_value(XmlVersion::Implicit1_0, dec).ok()?;
    let v = v.trim();
    (!v.is_empty()).then(|| v.to_string())
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn collapse(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Si la declaración XML indica ISO-8859-1/Latin-1/Windows-1252 (p. ej. los feeds de
/// 3Cat/Catalunya Ràdio), pasa los bytes a UTF-8; en otro caso los deja tal cual.
fn to_utf8(xml: &[u8]) -> std::borrow::Cow<'_, [u8]> {
    let head = &xml[..xml.len().min(200)];
    let head = String::from_utf8_lossy(head).to_ascii_lowercase();
    let latin1 = head.starts_with("<?xml")
        && head.find("?>").map_or(false, |end| {
            let decl = &head[..end];
            ["iso-8859-1", "iso8859-1", "latin1", "latin-1", "windows-1252"]
                .iter()
                .any(|n| decl.contains(n))
        });
    if !latin1 {
        return std::borrow::Cow::Borrowed(xml);
    }
    let s: String = xml.iter().map(|&b| b as char).collect();
    std::borrow::Cow::Owned(s.into_bytes())
}

pub fn parse_feed(xml: &[u8], feed_url: &str) -> Result<ParsedFeed, FeedError> {
    let xml = &*to_utf8(xml);
    let bad = |m: String| FeedError::Invalid(m);
    let mut reader = Reader::from_reader(xml);
    let mut path: Vec<String> = Vec::new();
    let mut text = String::new();
    let mut saw_channel = false;
    let mut item: Option<RawItem> = None;
    let mut items: Vec<RawItem> = Vec::new();
    let (mut title, mut author, mut description) = (String::new(), String::new(), String::new());
    let (mut itunes_image, mut image_url) = (None, None);

    loop {
        let ev = reader
            .read_event()
            .map_err(|e| bad(format!("{e} (position {})", reader.error_position())))?;
        match ev {
            Event::Start(ref e) | Event::Empty(ref e) => {
                let is_empty = matches!(ev, Event::Empty(_));
                let dec = reader.decoder();
                let name = String::from_utf8_lossy(e.local_name().as_ref()).into_owned();
                let qname = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                if name == "channel" {
                    saw_channel = true;
                }
                if name == "item" && item.is_none() && path.last().map(String::as_str) == Some("channel") {
                    item = Some(RawItem::default());
                }
                if let Some(it) = item.as_mut() {
                    if name == "enclosure" && it.audio_url.is_none() {
                        it.audio_url = attr(e, "url", dec);
                        it.mime = attr(e, "type", dec);
                    } else if qname == "itunes:image" {
                        it.artwork = attr(e, "href", dec);
                    }
                } else if qname == "itunes:image" && itunes_image.is_none() {
                    itunes_image = attr(e, "href", dec);
                }
                if !is_empty {
                    path.push(name);
                    text.clear();
                }
            }
            Event::Text(t) => {
                text.push_str(&t.decode().map_err(|e| bad(e.to_string()))?);
            }
            Event::CData(c) => {
                text.push_str(&c.decode().map_err(|e| bad(e.to_string()))?);
            }
            Event::GeneralRef(r) => {
                let name = r.decode().map_err(|e| bad(e.to_string()))?;
                if let Some(c) = r.resolve_char_ref().map_err(|e| bad(e.to_string()))? {
                    text.push(c);
                } else {
                    match name.as_ref() {
                        "amp" => text.push('&'),
                        "lt" => text.push('<'),
                        "gt" => text.push('>'),
                        "quot" => text.push('"'),
                        "apos" => text.push('\''),
                        // Entidad HTML (p. ej. &nbsp;): se deja para strip_html.
                        other => {
                            text.push('&');
                            text.push_str(other);
                            text.push(';');
                        }
                    }
                }
            }
            Event::End(_) => {
                let Some(name) = path.pop() else {
                    return Err(bad("etiqueta de cierre inesperada".into()));
                };
                let parent = path.last().map(String::as_str);
                if let Some(it) = item.as_mut() {
                    match (name.as_str(), parent) {
                        ("item", Some("channel")) => {
                            items.push(item.take().unwrap());
                        }
                        ("title", Some("item")) => it.title = collapse(&decode_entities(&text)),
                        ("guid", Some("item")) => it.guid = text.trim().to_string(),
                        ("pubDate", Some("item")) => it.pub_date = text.trim().to_string(),
                        ("duration", Some("item")) => it.duration = text.trim().to_string(),
                        ("description", Some("item")) => it.description = strip_html(&text),
                        _ => {}
                    }
                } else if path.len() >= 2 && path[path.len() - 1] == "channel" {
                    match name.as_str() {
                        "title" => title = collapse(&decode_entities(&text)),
                        "description" => description = strip_html(&text),
                        "author" => author = collapse(&decode_entities(&text)),
                        _ => {}
                    }
                } else if name == "url" && parent == Some("image") && path.len() >= 2
                    && path[path.len() - 2] == "channel"
                {
                    let u = text.trim();
                    if !u.is_empty() {
                        image_url = Some(u.to_string());
                    }
                }
                text.clear();
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if !path.is_empty() {
        return Err(bad("documento sin cerrar".into()));
    }
    if !saw_channel {
        return Err(bad("no hay <channel>".into()));
    }

    let sid = show_id(feed_url);
    let mut seen = HashSet::new();
    let mut episodes: Vec<Episode> = items
        .into_iter()
        .filter_map(|it| {
            let audio_url = it.audio_url?;
            let guid = (!it.guid.is_empty()).then_some(it.guid);
            let id = episode_id(&sid, guid.as_deref(), &audio_url);
            seen.insert(id.clone()).then(|| Episode {
                id,
                show_id: sid.clone(),
                guid,
                title: it.title,
                published_at: parse_date(&it.pub_date).unwrap_or(0),
                duration: parse_duration(&it.duration),
                audio_url,
                mime: it.mime,
                artwork_url: it.artwork,
                description: it.description,
            })
        })
        .collect();
    // Estable: los empatados conservan el orden del feed.
    episodes.sort_by_key(|e| std::cmp::Reverse(e.published_at));

    Ok(ParsedFeed {
        show: Show {
            id: sid,
            feed_url: feed_url.to_string(),
            title,
            author,
            description,
            artwork_url: itunes_image.or(image_url),
            subscribed: false,
            updated_at: now(),
        },
        episodes,
    })
}

fn parse_rfc2822(s: &str) -> Option<i64> {
    OffsetDateTime::parse(s, &Rfc2822).ok().map(|d| d.unix_timestamp())
}

/// Desfase numérico de una zona alfabética.
fn zone_offset(z: &str) -> Option<&'static str> {
    Some(match z.to_ascii_uppercase().as_str() {
        "UT" | "UTC" | "GMT" | "Z" => "+0000",
        "EST" => "-0500",
        "EDT" => "-0400",
        "CST" => "-0600",
        "CDT" => "-0500",
        "MST" => "-0700",
        "MDT" => "-0600",
        "PST" => "-0800",
        "PDT" => "-0700",
        _ => return None,
    })
}

/// Fecha RFC 2822 tolerante. Si el parser estricto falla, se reintenta con la
/// zona alfabética cambiada por su desfase y sin el día de la semana (que a
/// menudo no concuerda con la fecha).
fn parse_date(s: &str) -> Option<i64> {
    let s = collapse(s);
    if let Some(t) = parse_rfc2822(&s) {
        return Some(t);
    }
    let (rest, zone) = s.rsplit_once(' ')?;
    let zone = zone_offset(zone).unwrap_or(&s[rest.len() + 1..]);
    let rest = match rest.split_once(',') {
        Some((_, r)) => r.trim(),
        None => rest,
    };
    parse_rfc2822(&format!("{rest} {zone}"))
}

/// «SSSS», «MM:SS» o «HH:MM:SS».
pub fn parse_duration(s: &str) -> Option<Duration> {
    let parts: Vec<&str> = s.trim().split(':').collect();
    if parts.len() > 3 {
        return None;
    }
    let mut secs = 0u64;
    for p in &parts {
        if p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        secs = secs.checked_mul(60)?.checked_add(p.parse::<u64>().ok()?)?;
    }
    Some(Duration::from_secs(secs))
}

fn decode_entity(name: &str) -> Option<char> {
    match name {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "nbsp" => Some(' '),
        _ => {
            let n = name.strip_prefix('#')?;
            let code = match n.strip_prefix(['x', 'X']) {
                Some(h) => u32::from_str_radix(h, 16).ok()?,
                None => n.parse().ok()?,
            };
            char::from_u32(code)
        }
    }
}

/// Decodifica las entidades HTML de un texto sin etiquetas (títulos, autores), también las de CDATA.
fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let decoded = rest[1..]
            .find(';')
            .filter(|&n| n <= 10)
            .and_then(|n| decode_entity(&rest[1..1 + n]).map(|c| (c, n + 2)));
        match decoded {
            Some((c, len)) => {
                out.push(c);
                rest = &rest[len..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Quita etiquetas, decodifica entidades básicas y colapsa espacios.
pub fn strip_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find(['<', '&']) {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        if rest.starts_with('<') {
            match rest.find('>') {
                Some(end) => {
                    let tag = rest[1..end].trim_start_matches('/').to_ascii_lowercase();
                    let name: String =
                        tag.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
                    // Las etiquetas de bloque separan palabras; las de línea no.
                    if matches!(name.as_str(), "p" | "br" | "div" | "li" | "ul" | "ol" | "tr")
                        || (name.len() == 2 && name.starts_with('h'))
                    {
                        out.push(' ');
                    }
                    rest = &rest[end + 1..];
                }
                None => {
                    out.push_str(rest);
                    rest = "";
                }
            }
        } else {
            let decoded = rest[1..]
                .find(';')
                .filter(|&n| n <= 10)
                .and_then(|n| decode_entity(&rest[1..1 + n]).map(|c| (c, n + 2)));
            match decoded {
                Some((c, len)) => {
                    out.push(c);
                    rest = &rest[len..];
                }
                None => {
                    out.push('&');
                    rest = &rest[1..];
                }
            }
        }
    }
    out.push_str(rest);
    collapse(&out)
}
