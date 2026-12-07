//! Servidor HTTP mínimo para los tests.
#![allow(dead_code)]
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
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
    /// 302 hacia otra ruta.
    Redirect(String),
    /// Responde con ese código y cuerpo vacío.
    Status(u16),
    /// 200 con ese `Content-Type` y cuerpo.
    Typed(String, Vec<u8>),
}

pub fn typed(ct: &str, b: &[u8]) -> Route {
    Route::Typed(ct.to_string(), b.to_vec())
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
pub fn redirect(to: &str) -> Route {
    Route::Redirect(to.to_string())
}

/// Rangos pedidos con rango, en orden: `(inicio, longitud)`.
pub type Ranges = Arc<Mutex<Vec<(u64, u64)>>>;

pub async fn serve(routes: Vec<(&str, Route)>) -> (SocketAddr, Ranges) {
    let routes: Arc<HashMap<String, Route>> =
        Arc::new(routes.into_iter().map(|(p, r)| (p.to_string(), r)).collect());
    let ranges: Ranges = Default::default();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let r2 = ranges.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else { return };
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
                    Some(Route::Status(code)) => format!(
                        "HTTP/1.1 {code} Status\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    )
                    .into_bytes(),
                    Some(Route::Typed(ct, data)) => {
                        let mut r = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: {ct}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            data.len()
                        )
                        .into_bytes();
                        r.extend_from_slice(data);
                        r
                    }
                    Some(Route::Redirect(to)) => format!(
                        "HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    )
                    .into_bytes(),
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
