use crate::service::NetError;
use serde::Deserialize;

#[derive(Debug, Clone, PartialEq)]
pub struct SearchHit {
    pub collection_id: u64,
    pub title: String,
    pub author: String,
    pub artwork_url: Option<String>,
    pub feed_url: String,
}

#[derive(Deserialize)]
struct Response {
    #[serde(default)]
    results: Vec<Raw>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Raw {
    #[serde(default)]
    collection_id: u64,
    #[serde(default)]
    collection_name: String,
    #[serde(default)]
    artist_name: String,
    feed_url: Option<String>,
    artwork_url600: Option<String>,
    artwork_url100: Option<String>,
}

/// Interpreta la respuesta de `/search` del directorio de Apple; ignora los
/// resultados sin `feedUrl`.
pub fn parse_search(json: &[u8]) -> Result<Vec<SearchHit>, NetError> {
    let r: Response = serde_json::from_slice(json).map_err(|e| NetError::Json(e.to_string()))?;
    Ok(r.results
        .into_iter()
        .filter_map(|x| {
            let feed_url = x.feed_url.filter(|u| !u.is_empty())?;
            Some(SearchHit {
                collection_id: x.collection_id,
                title: x.collection_name,
                author: x.artist_name,
                artwork_url: x.artwork_url600.or(x.artwork_url100),
                feed_url,
            })
        })
        .collect())
}
