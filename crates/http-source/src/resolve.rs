//! `resolve_stream`: de una URL escrita a la respuesta viva del stream, siguiendo redirecciones
//! y listas (`.pls`/`.m3u`). Criterio único para reproducir y para dar de alta una emisora.
use crate::playlist::{classify, first_stream, StreamKind, MAX_LIST_BYTES, MAX_LIST_HOPS};
use reqwest::{header, Response};

/// Resultado de resolver una URL: la respuesta abierta del stream y lo que se sabe de ella.
pub struct Resolved {
    pub response: Response,
    /// Tipo MIME sin parámetros, en minúsculas.
    pub content_type: Option<String>,
    pub final_url: String,
    /// Solo `Audio` u `Other` (sin tipo, genérico, HTML...).
    pub kind: StreamKind,
}

#[derive(Debug)]
pub enum ResolveError {
    Http(reqwest::Error),
    /// Estado HTTP no exitoso; el llamador decide si es transitorio.
    Status(u16),
    Unsupported,
    TooManyHops,
    ListTooBig,
    EmptyList,
}

fn mime(resp: &Response) -> Option<String> {
    let ct = resp.headers().get(header::CONTENT_TYPE)?.to_str().ok()?;
    Some(ct.split(';').next()?.trim().to_ascii_lowercase())
}

/// Lee el cuerpo de una lista por chunks, con tope `MAX_LIST_BYTES`.
async fn read_list(mut resp: Response) -> Result<String, ResolveError> {
    let mut body = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(ResolveError::Http)? {
        body.extend_from_slice(&chunk);
        if body.len() > MAX_LIST_BYTES {
            return Err(ResolveError::ListTooBig);
        }
    }
    Ok(String::from_utf8_lossy(&body).into_owned())
}

/// Sigue redirecciones y listas (hasta `MAX_LIST_HOPS` saltos) hasta el stream y devuelve su respuesta.
pub async fn resolve_stream(http: &reqwest::Client, url: &str) -> Result<Resolved, ResolveError> {
    let mut url = url.to_string();
    let mut hops = 0;
    loop {
        let resp = http
            .get(&url)
            .header("Icy-MetaData", "1")
            .send()
            .await
            .map_err(ResolveError::Http)?;
        let status = resp.status();
        if !status.is_success() {
            return Err(ResolveError::Status(status.as_u16()));
        }
        let content_type = mime(&resp);
        let final_url = resp.url().to_string();
        // Un tipo de audio real manda sobre la extensión de la URL.
        match classify(&final_url, content_type.as_deref()) {
            StreamKind::Unsupported => return Err(ResolveError::Unsupported),
            StreamKind::Playlist => {
                if hops >= MAX_LIST_HOPS {
                    return Err(ResolveError::TooManyHops);
                }
                hops += 1;
                let body = read_list(resp).await?;
                url = first_stream(&body, &final_url).ok_or(ResolveError::EmptyList)?;
            }
            kind @ (StreamKind::Audio | StreamKind::Other) => {
                return Ok(Resolved {
                    response: resp,
                    content_type,
                    final_url,
                    kind,
                });
            }
        }
    }
}
