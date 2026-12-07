//! Servidor HTTP mínimo para los tests.
#![allow(dead_code)]
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

pub enum Route {
    /// Atiende `Range` con 206.
    Bytes(Vec<u8>),
    /// Ignora `Range`: siempre 200 con todo.
    BytesNoRange(Vec<u8>),
    /// Como `Bytes`, pero la primera petición con rango que empiece en `fail_from` o más
    /// se corta a mitad del cuerpo (cierra la conexión).
    Flaky(Vec<u8>, usize, Arc<AtomicBool>),
    /// 200 sin `Content-Length` (el cuerpo acaba al cerrar): el tamaño total es desconocido.
    NoLength(Vec<u8>),
    /// 302 hacia otra ruta.
    Redirect(String),
    /// Stream sin fin simulado: 200 sin `Content-Length`, con `Content-Type` e `icy-metaint`
    /// opcionales. `limits[n]` corta la conexión número `n` tras ese número de bytes de cuerpo
    /// (`None` = entero); pasada la lista se repite el último valor. Cuenta conexiones en `conns`.
    Stream {
        content_type: String,
        metaint: Option<usize>,
        body: Vec<u8>,
        limits: Vec<Option<usize>>,
        conns: Arc<AtomicUsize>,
    },
    /// 200 con un texto y su `Content-Type` (listas `.pls`/`.m3u`).
    Text(String, String),
    /// Responde solo con este código de estado y sin cuerpo.
    Status(u16),
    /// 200 con audio solo si la petición lleva `Icy-MetaData: 1`; si no, 400.
    RequireIcy(String, Vec<u8>),
}

pub fn stream(
    content_type: &str,
    metaint: Option<usize>,
    body: &[u8],
    limits: Vec<Option<usize>>,
) -> (Route, Arc<AtomicUsize>) {
    let conns = Arc::new(AtomicUsize::new(0));
    let r = Route::Stream {
        content_type: content_type.to_string(),
        metaint,
        body: body.to_vec(),
        limits,
        conns: conns.clone(),
    };
    (r, conns)
}
pub fn text(content_type: &str, body: &str) -> Route {
    Route::Text(content_type.to_string(), body.to_string())
}

/// Intercala un bloque ICY cada `metaint` bytes: el primero lleva `StreamTitle='title';`,
/// los demás van vacíos (longitud 0).
pub fn icy_body(audio: &[u8], metaint: usize, title: &str) -> Vec<u8> {
    let mut out = Vec::new();
    for (n, chunk) in audio.chunks(metaint).enumerate() {
        out.extend_from_slice(chunk);
        if chunk.len() < metaint {
            break;
        }
        if n == 0 {
            let mut meta = format!("StreamTitle='{title}';").into_bytes();
            let blocks = meta.len().div_ceil(16);
            meta.resize(blocks * 16, 0);
            out.push(blocks as u8);
            out.extend_from_slice(&meta);
        } else {
            out.push(0);
        }
    }
    out
}

pub fn bytes(b: &[u8]) -> Route {
    Route::Bytes(b.to_vec())
}
pub fn bytes_no_range(b: &[u8]) -> Route {
    Route::BytesNoRange(b.to_vec())
}
/// `spent` a `true` desarma el corte; el test lo pone a `false` para armarlo.
pub fn flaky(b: &[u8], fail_from: usize, spent: Arc<AtomicBool>) -> Route {
    Route::Flaky(b.to_vec(), fail_from, spent)
}
pub fn no_length(b: &[u8]) -> Route {
    Route::NoLength(b.to_vec())
}
pub fn status(code: u16) -> Route {
    Route::Status(code)
}
pub fn require_icy(content_type: &str, body: &[u8]) -> Route {
    Route::RequireIcy(content_type.to_string(), body.to_vec())
}
pub fn redirect(to: &str) -> Route {
    Route::Redirect(to.to_string())
}

/// Rangos pedidos con rango, en orden: `(inicio, longitud)`.
pub type Ranges = Arc<Mutex<Vec<(u64, u64)>>>;

pub async fn serve(routes: Vec<(&str, Route)>) -> (SocketAddr, Ranges) {
    let routes: Arc<HashMap<String, Route>> = Arc::new(
        routes
            .into_iter()
            .map(|(p, r)| (p.to_string(), r))
            .collect(),
    );
    let ranges: Ranges = Default::default();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let r2 = ranges.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                return;
            };
            let routes = routes.clone();
            let ranges = r2.clone();
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let mut tmp = [0u8; 2048];
                while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
                    match sock.read(&mut tmp).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => buf.extend_from_slice(&tmp[..n]),
                    }
                }
                let head = String::from_utf8_lossy(&buf).to_string();
                let path = head.split_whitespace().nth(1).unwrap_or("/").to_string();
                let range = head.lines().find_map(|l| {
                    let (k, v) = l.split_once(':')?;
                    if !k.eq_ignore_ascii_case("range") {
                        return None;
                    }
                    let (a, b) = v.trim().strip_prefix("bytes=")?.split_once('-')?;
                    Some((a.parse::<usize>().ok()?, b.parse::<usize>().ok()))
                });
                let resp: Vec<u8> = match routes.get(&path) {
                    None => b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec(),
                    Some(Route::Redirect(to)) => format!(
                        "HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    )
                    .into_bytes(),
                    Some(Route::Status(code)) => {
                        format!("HTTP/1.1 {code} X\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").into_bytes()
                    }
                    Some(Route::RequireIcy(ct, body)) => {
                        let has = head.lines().any(|l| {
                            l.split_once(':').is_some_and(|(k, v)| {
                                k.eq_ignore_ascii_case("icy-metadata") && v.trim() == "1"
                            })
                        });
                        if has {
                            let mut r = format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: {ct}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                body.len()
                            )
                            .into_bytes();
                            r.extend_from_slice(body);
                            r
                        } else {
                            b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec()
                        }
                    }
                    Some(Route::Text(ct, body)) => format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: {ct}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    )
                    .into_bytes(),
                    Some(Route::Stream { content_type, metaint, body, limits, conns }) => {
                        let n = conns.fetch_add(1, Ordering::SeqCst);
                        let limit = limits.get(n).or(limits.last()).copied().flatten();
                        let mut r =
                            format!("HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nConnection: close\r\n")
                                .into_bytes();
                        if let Some(m) = metaint {
                            r.extend_from_slice(format!("icy-metaint: {m}\r\n").as_bytes());
                        }
                        r.extend_from_slice(b"\r\n");
                        r.extend_from_slice(&body[..limit.unwrap_or(body.len()).min(body.len())]);
                        r
                    }
                    Some(Route::NoLength(data)) => {
                        let mut r = b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n".to_vec();
                        r.extend_from_slice(data);
                        r
                    }
                    Some(Route::BytesNoRange(data)) => {
                        let mut r = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            data.len()
                        )
                        .into_bytes();
                        r.extend_from_slice(data);
                        r
                    }
                    Some(route @ (Route::Bytes(data) | Route::Flaky(data, ..))) => match range {
                        None => {
                            let mut r = format!(
                                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                data.len()
                            )
                            .into_bytes();
                            r.extend_from_slice(data);
                            r
                        }
                        Some((a, _)) if a >= data.len() => {
                            format!(
                                "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                                data.len()
                            )
                            .into_bytes()
                        }
                        Some((a, b)) => {
                            let b = b.unwrap_or(data.len() - 1).min(data.len() - 1);
                            ranges.lock().unwrap().push((a as u64, (b - a + 1) as u64));
                            let mut r = format!(
                                "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {a}-{b}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                data.len(),
                                b - a + 1
                            )
                            .into_bytes();
                            let cut = matches!(route, Route::Flaky(_, from, failed)
                                if a >= *from && !failed.swap(true, Ordering::SeqCst));
                            let body = &data[a..=b];
                            r.extend_from_slice(if cut { &body[..body.len() / 2] } else { body });
                            r
                        }
                    },
                };
                let _ = sock.write_all(&resp).await;
                let _ = sock.shutdown().await;
            });
        }
    });
    (addr, ranges)
}
