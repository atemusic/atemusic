//! Descarga de playlists y recursos HLS (lógica de la Fase 0).
use player::hls::{self, ByteRangeUri, MediaPlaylist, Playlist};
use player::source::SourceError;
use url::Url;

pub async fn fetch(http: &reqwest::Client, r: &ByteRangeUri) -> Result<Vec<u8>, SourceError> {
    let mut rb = http.get(r.uri.clone());
    if let Some(range) = &r.range {
        rb = rb.header("Range", format!("bytes={}-{}", range.start, range.end.saturating_sub(1)));
    }
    let resp = rb.send().await.map_err(|e| SourceError::Network(e.without_url().to_string()))?;
    let status = resp.status();
    if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
        return Err(SourceError::Auth(format!("HTTP {status} downloading an HLS resource")));
    }
    if !status.is_success() {
        return Err(SourceError::Network(format!("HTTP {status} downloading an HLS resource")));
    }
    resp.bytes()
        .await
        .map(|b| b.to_vec())
        .map_err(|e| SourceError::Network(e.without_url().to_string()))
}

async fn fetch_text(http: &reqwest::Client, url: &Url) -> Result<String, SourceError> {
    let b = fetch(http, &ByteRangeUri { uri: url.clone(), range: None }).await?;
    String::from_utf8(b).map_err(|e| SourceError::Format(e.to_string()))
}

/// Descarga la playlist del flavor; si es master, elige la variante `mp4a.40.2` de mayor ancho de banda.
pub async fn load_media_playlist(http: &reqwest::Client, hls_url: &str) -> Result<MediaPlaylist, SourceError> {
    let url = Url::parse(hls_url).map_err(|e| SourceError::Format(e.to_string()))?;
    let text = fetch_text(http, &url).await?;
    match hls::parse(&text, &url).map_err(|e| SourceError::Format(format!("{e:?}")))? {
        Playlist::Media(m) => Ok(m),
        Playlist::Master(vs) => {
            let v = vs
                .iter()
                .filter(|v| v.codecs.as_deref().is_some_and(|c| c.contains("mp4a.40.2")))
                .max_by_key(|v| v.bandwidth)
                .ok_or_else(|| SourceError::Unavailable("ninguna variante con mp4a.40.2".into()))?;
            let t = fetch_text(http, &v.uri).await?;
            match hls::parse(&t, &v.uri).map_err(|e| SourceError::Format(format!("{e:?}")))? {
                Playlist::Media(m) => Ok(m),
                Playlist::Master(_) => Err(SourceError::Format("the variant is another master playlist".into())),
            }
        }
    }
}
