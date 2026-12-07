//! Lector ICY: quita de un stream de audio los bloques de metadatos intercalados
//! cada `metaint` bytes y publica el `StreamTitle` cuando cambia.

use std::io::{self, Read};
use std::sync::{Arc, Mutex};

/// Lee audio de `inner` ocultando los bloques ICY. Sin `metaint` (o con `0`), pasa el
/// stream tal cual.
pub struct IcyReader<R: Read> {
    inner: R,
    metaint: Option<usize>,
    title: Arc<Mutex<Option<String>>>,
    /// Bytes de audio que faltan hasta el siguiente bloque de metadatos.
    left: usize,
}

impl<R: Read> IcyReader<R> {
    pub fn new(inner: R, metaint: Option<usize>, title: Arc<Mutex<Option<String>>>) -> Self {
        let metaint = metaint.filter(|&m| m > 0);
        Self { inner, metaint, title, left: metaint.unwrap_or(0) }
    }

    /// Lee el bloque de metadatos que empieza ahora. `Ok(false)` si el stream terminó.
    fn read_block(&mut self) -> io::Result<bool> {
        let mut len = [0u8; 1];
        if read_full(&mut self.inner, &mut len)? == 0 {
            return Ok(false);
        }
        let mut meta = vec![0u8; len[0] as usize * 16];
        let got = read_full(&mut self.inner, &mut meta)?;
        if let Some(title) = parse_stream_title(&meta[..got]) {
            if let Ok(mut current) = self.title.lock() {
                if current.as_deref() != Some(title.as_str()) {
                    *current = Some(title);
                }
            }
        }
        Ok(got == meta.len())
    }
}

impl<R: Read> Read for IcyReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let Some(metaint) = self.metaint else {
            return self.inner.read(buf);
        };
        if buf.is_empty() {
            return Ok(0);
        }
        if self.left == 0 {
            if !self.read_block()? {
                return Ok(0);
            }
            self.left = metaint;
        }
        let max = buf.len().min(self.left);
        let n = read_retry(&mut self.inner, &mut buf[..max])?;
        self.left -= n;
        Ok(n)
    }
}

/// Extrae `StreamTitle` de un bloque de metadatos. Acepta UTF-8 y, si no lo es, Latin-1.
/// Devuelve `None` si no hay título o está vacío.
pub fn parse_stream_title(block: &[u8]) -> Option<String> {
    const KEY: &[u8] = b"StreamTitle='";
    let start = block.windows(KEY.len()).position(|w| w == KEY)? + KEY.len();
    let rest = &block[start..];
    let raw = match rest.windows(2).position(|w| w == b"';") {
        Some(end) => &rest[..end],
        None => &rest[..rest.iter().position(|&b| b == 0).unwrap_or(rest.len())],
    };
    let text = match std::str::from_utf8(raw) {
        Ok(s) => s.to_string(),
        Err(_) => raw.iter().map(|&b| b as char).collect(),
    };
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// Lee hasta llenar `buf` o llegar a EOF; devuelve los bytes leídos.
fn read_full<R: Read>(inner: &mut R, buf: &mut [u8]) -> io::Result<usize> {
    let mut filled = 0;
    while filled < buf.len() {
        match inner.read(&mut buf[filled..]) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(filled)
}

/// Una lectura, reintentando si se interrumpe.
fn read_retry<R: Read>(inner: &mut R, buf: &mut [u8]) -> io::Result<usize> {
    loop {
        match inner.read(buf) {
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            other => return other,
        }
    }
}
