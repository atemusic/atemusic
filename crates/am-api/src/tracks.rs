//! Listas de canciones de álbumes y playlists (catálogo y biblioteca).
use serde_json::Value;

use crate::error::ApiError;

/// Qué lista se pide.
#[derive(Debug, Clone, PartialEq)]
pub enum Collection {
    Playlist(String),
    Album(String),
}

/// Extrae el id de una colección desde un id suelto o una URL de music.apple.com.
/// Playlist: `pl.…` (catálogo) o `p.…` (biblioteca). Álbum: numérico.
pub fn parse_collection_ref(input: &str, album: bool) -> Option<String> {
    let path = input.split(['?', '#']).next()?;
    let seg = path.trim_end_matches('/').rsplit('/').next()?;
    let ok = if album {
        !seg.is_empty() && seg.chars().all(|c| c.is_ascii_digit())
    } else {
        (seg.starts_with("pl.") || seg.starts_with("p.")) && seg.len() > 2
    };
    ok.then(|| seg.to_string())
}

/// Ids reproducibles y URL de la página siguiente (`next`, relativa a api.music.apple.com).
/// En la biblioteca, el id de catálogo está en `attributes.playParams.catalogId`.
pub fn parse_track_page(json: &str) -> Result<(Vec<String>, Option<String>), ApiError> {
    let v: Value = serde_json::from_str(json).map_err(|e| ApiError::Parse(e.to_string()))?;
    let data = v
        .get("data")
        .and_then(Value::as_array)
        .ok_or_else(|| ApiError::Parse("missing data[]".into()))?;
    let ids = data
        .iter()
        .filter_map(|t| {
            t.pointer("/attributes/playParams/catalogId")
                .or_else(|| t.pointer("/attributes/playParams/id"))
                .or_else(|| t.get("id"))
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty() && !s.starts_with("i."))
                .map(String::from)
        })
        .collect();
    let next = v.get("next").and_then(Value::as_str).map(String::from);
    Ok((ids, next))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refs() {
        assert_eq!(parse_collection_ref("pl.abc123", false).as_deref(), Some("pl.abc123"));
        assert_eq!(parse_collection_ref("p.xyz", false).as_deref(), Some("p.xyz"));
        assert_eq!(
            parse_collection_ref("https://music.apple.com/es/playlist/mi-lista/pl.u-8aAVX?l=es", false).as_deref(),
            Some("pl.u-8aAVX")
        );
        assert_eq!(
            parse_collection_ref("https://music.apple.com/es/album/nombre/299116800?i=299116865", true).as_deref(),
            Some("299116800")
        );
        assert_eq!(parse_collection_ref("12ab", true), None);
        assert_eq!(parse_collection_ref("123", false), None);
    }

    #[test]
    fn page_catalog_and_library() {
        let j = r#"{"data":[
            {"id":"111","type":"songs"},
            {"id":"i.libid","type":"library-songs","attributes":{"playParams":{"id":"i.libid","catalogId":"222"}}},
            {"id":"i.local","type":"library-songs","attributes":{"playParams":{"id":"i.local"}}}
        ],"next":"/v1/me/library/playlists/p.x/tracks?offset=100"}"#;
        let (ids, next) = parse_track_page(j).unwrap();
        assert_eq!(ids, vec!["111", "222"]);
        assert_eq!(next.as_deref(), Some("/v1/me/library/playlists/p.x/tracks?offset=100"));
    }

    #[test]
    fn page_without_data_is_error() {
        assert!(parse_track_page("{}").is_err());
    }
}
