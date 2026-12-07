//! Lector `Read + Seek` sobre HTTP con peticiones `Range` acotadas.
use crate::plain::CHUNK;
use reqwest::{header, Client, Response, StatusCode};
use std::io::{self, Read, Seek, SeekFrom};
use symphonia::core::io::MediaSource;
use tokio::runtime::Handle;

/// Error de HTTP que viaja dentro de un `io::Error` (`io::Error::other`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HttpError {
    Status(u16),
    Net(String),
}

impl std::fmt::Display for HttpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HttpError::Status(s) => write!(f, "HTTP {s}"),
            HttpError::Net(e) => write!(f, "network: {e}"),
        }
    }
}

impl std::error::Error for HttpError {}

fn net(e: reqwest::Error) -> io::Error {
    io::Error::other(HttpError::Net(e.to_string()))
}

/// Recupera el `HttpError` de un `io::Error` (aunque venga envuelto).
pub fn http_error(e: &io::Error) -> Option<&HttpError> {
    e.get_ref()?.downcast_ref::<HttpError>()
}

/// Lee `url` por rangos de `CHUNK` como máximo. Si el servidor ignora `Range`
/// (200), pasa a modo flujo: adelante = leer y descartar, atrás = reabrir desde 0.
/// Pensado para usarse dentro de `spawn_blocking`.
pub struct RangeReader {
    http: Client,
    rt: Handle,
    url: String,
    len: Option<u64>,
    pos: u64,
    /// Ventana en memoria: bytes `[buf_start, buf_start + buf.len())`.
    buf: Vec<u8>,
    buf_start: u64,
    /// `Some` en modo flujo: respuesta abierta y posición del siguiente byte que traerá.
    stream: Option<Stream>,
}

struct Stream {
    resp: Option<Response>,
    end: u64,
}

impl RangeReader {
    pub fn open(http: Client, url: &str, rt: Handle) -> io::Result<Self> {
        let mut r = RangeReader {
            http,
            rt,
            url: url.to_string(),
            len: None,
            pos: 0,
            buf: Vec::new(),
            buf_start: 0,
            stream: None,
        };
        let resp = r.request(Some((0, CHUNK - 1)))?;
        // La primera respuesta fija la URL final (tras redirecciones) y la longitud.
        r.url = resp.url().to_string();
        if resp.status() == StatusCode::PARTIAL_CONTENT {
            r.len = resp
                .headers()
                .get(header::CONTENT_RANGE)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.rsplit('/').next())
                .and_then(|t| t.parse().ok());
            r.buf_start = 0;
            r.buf = r.rt.block_on(resp.bytes()).map_err(net)?.to_vec();
        } else {
            r.len = resp.content_length();
            r.stream = Some(Stream { resp: Some(resp), end: 0 });
        }
        Ok(r)
    }

    fn request(&self, range: Option<(u64, u64)>) -> io::Result<Response> {
        let mut req = self.http.get(&self.url);
        if let Some((a, b)) = range {
            req = req.header(header::RANGE, format!("bytes={a}-{b}"));
        }
        let resp = self.rt.block_on(req.send()).map_err(net)?;
        let st = resp.status();
        if st.is_success() || st == StatusCode::RANGE_NOT_SATISFIABLE && range.is_some() {
            Ok(resp)
        } else {
            Err(io::Error::other(HttpError::Status(st.as_u16())))
        }
    }

    /// Carga en la ventana los bytes que contienen `self.pos`. Ventana vacía = EOF.
    fn fill(&mut self) -> io::Result<()> {
        if self.stream.is_some() {
            return self.fill_stream();
        }
        let a = self.pos;
        if self.len.is_some_and(|l| a >= l) {
            self.buf.clear();
            self.buf_start = a;
            return Ok(());
        }
        let mut b = a + CHUNK - 1;
        if let Some(l) = self.len {
            b = b.min(l - 1);
        }
        let resp = self.request(Some((a, b)))?;
        match resp.status() {
            StatusCode::PARTIAL_CONTENT => {
                self.buf = self.rt.block_on(resp.bytes()).map_err(net)?.to_vec();
                self.buf.truncate(CHUNK as usize);
                self.buf_start = a;
            }
            StatusCode::RANGE_NOT_SATISFIABLE => {
                self.buf.clear();
                self.buf_start = a;
            }
            _ => {
                // 200: el servidor ignora Range; seguimos en modo flujo desde 0.
                self.len = resp.content_length().or(self.len);
                self.buf.clear();
                self.buf_start = 0;
                self.stream = Some(Stream { resp: Some(resp), end: 0 });
                return self.fill_stream();
            }
        }
        Ok(())
    }

    fn fill_stream(&mut self) -> io::Result<()> {
        let window_end = self.buf_start + self.buf.len() as u64;
        if self.pos >= self.buf_start && self.pos < window_end {
            return Ok(());
        }
        let restart = {
            let s = self.stream.as_ref().unwrap();
            self.pos < self.buf_start || s.resp.is_none() && self.pos < s.end
        };
        if restart {
            let resp = self.request(None)?;
            self.buf.clear();
            self.buf_start = 0;
            self.stream = Some(Stream { resp: Some(resp), end: 0 });
        }
        loop {
            let s = self.stream.as_mut().unwrap();
            let Some(resp) = s.resp.as_mut() else {
                self.buf.clear();
                self.buf_start = s.end;
                return Ok(());
            };
            match self.rt.block_on(resp.chunk()).map_err(net)? {
                Some(c) => {
                    self.buf_start = s.end;
                    s.end += c.len() as u64;
                    self.buf = c.to_vec();
                    if self.pos < s.end {
                        return Ok(());
                    }
                }
                None => {
                    s.resp = None;
                    self.buf.clear();
                    self.buf_start = s.end;
                    return Ok(());
                }
            }
        }
    }
}

impl Read for RangeReader {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() {
            return Ok(0);
        }
        let window_end = self.buf_start + self.buf.len() as u64;
        if self.pos < self.buf_start || self.pos >= window_end {
            self.fill()?;
        }
        let window_end = self.buf_start + self.buf.len() as u64;
        if self.pos < self.buf_start || self.pos >= window_end {
            return Ok(0);
        }
        let off = (self.pos - self.buf_start) as usize;
        let n = out.len().min(self.buf.len() - off);
        out[..n].copy_from_slice(&self.buf[off..off + n]);
        self.pos += n as u64;
        Ok(n)
    }
}

impl Seek for RangeReader {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let new = match to {
            SeekFrom::Start(p) => Some(p),
            SeekFrom::Current(d) => self.pos.checked_add_signed(d),
            SeekFrom::End(d) => {
                let len = self
                    .len
                    .ok_or_else(|| io::Error::new(io::ErrorKind::Unsupported, "unknown length"))?;
                len.checked_add_signed(d)
            }
        };
        self.pos = new.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "seek negativo"))?;
        Ok(self.pos)
    }
}

impl MediaSource for RangeReader {
    fn is_seekable(&self) -> bool {
        true
    }
    fn byte_len(&self) -> Option<u64> {
        self.len
    }
}
