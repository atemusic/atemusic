//! `LiveSource`: radio en directo por HTTP (MP3 o ADTS-AAC, con metadatos ICY) como
//! segmentos sin fin de ~5 s, con reconexión transparente.
use crate::icy::IcyReader;
use crate::plain::{sym_to_source, UrlResolver};
use crate::resolve::{resolve_stream, ResolveError};
use crate::range::HttpError;
use player::decode::{asc_for_lc, Codec};
use player::fmp4::InitInfo;
use player::source::{PreparedTrack, SegmentData, SourceError, TrackId, TrackSource};
use reqwest::{header, Response};
use std::collections::BTreeMap;
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use symphonia::core::codecs::{CODEC_TYPE_AAC, CODEC_TYPE_MP3};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::{FormatOptions, FormatReader};
use symphonia::core::io::{MediaSource, MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

pub const LIVE_SEGMENT: Duration = Duration::from_secs(5);
/// Intentos de reconexión seguidos antes de rendirse (con `retry_delay` entre ellos).
pub const RECONNECTS: u32 = 3;
const RETRY_DELAY: Duration = Duration::from_secs(1);
const UNSUPPORTED: &str = "unsupported format";

pub struct LiveSource {
    http: reqwest::Client,
    resolver: Arc<dyn UrlResolver>,
    rt: tokio::runtime::Handle,
    retry_delay: Duration,
}

impl LiveSource {
    pub fn new(http: reqwest::Client, resolver: Arc<dyn UrlResolver>, rt: tokio::runtime::Handle) -> Self {
        LiveSource { http, resolver, rt, retry_delay: RETRY_DELAY }
    }

    /// Espera entre intentos de reconexión (por defecto 1 s).
    pub fn with_retry_delay(mut self, d: Duration) -> Self {
        self.retry_delay = d;
        self
    }
}

/// Cuerpo de una respuesta HTTP como `Read` secuencial, bloque a bloque.
struct BodyReader {
    rt: tokio::runtime::Handle,
    resp: Response,
    /// Bloque pendiente de entregar y posición dentro de él.
    chunk: Vec<u8>,
    pos: usize,
}

impl Read for BodyReader {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() {
            return Ok(0);
        }
        while self.pos >= self.chunk.len() {
            match self.rt.block_on(self.resp.chunk()) {
                Ok(Some(c)) => {
                    self.chunk = c.to_vec();
                    self.pos = 0;
                }
                Ok(None) => return Ok(0),
                Err(e) => return Err(io::Error::other(HttpError::Net(e.to_string()))),
            }
        }
        let n = out.len().min(self.chunk.len() - self.pos);
        out[..n].copy_from_slice(&self.chunk[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

/// `MediaSource` no seekable sobre un `Read`.
struct Sequential<R>(R);

impl<R: Read> Read for Sequential<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.read(buf)
    }
}
impl<R> Seek for Sequential<R> {
    fn seek(&mut self, _: SeekFrom) -> io::Result<u64> {
        Err(io::Error::new(io::ErrorKind::Unsupported, "live stream: no seek"))
    }
}
impl<R: Read + Send + Sync> MediaSource for Sequential<R> {
    fn is_seekable(&self) -> bool {
        false
    }
    fn byte_len(&self) -> Option<u64> {
        None
    }
}

/// Parámetros del audio de una conexión; deben mantenerse al reconectar.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Params {
    codec: Codec,
    asc: Vec<u8>,
    sample_rate: u32,
    channels: u16,
}

struct Opened {
    reader: Box<dyn FormatReader>,
    track_id: u32,
    params: Params,
    tb: (u32, u32),
}

struct Ctx {
    http: reqwest::Client,
    resolver: Arc<dyn UrlResolver>,
    rt: tokio::runtime::Handle,
    id: TrackId,
}

fn mime(resp: &Response) -> Option<String> {
    let ct = resp.headers().get(header::CONTENT_TYPE)?.to_str().ok()?;
    Some(ct.split(';').next()?.trim().to_ascii_lowercase())
}

fn net(e: reqwest::Error) -> SourceError {
    SourceError::Network(e.to_string())
}

/// Resuelve el id, sigue listas y abre el stream; devuelve la respuesta del audio.
fn connect(ctx: &Ctx) -> Result<Response, SourceError> {
    let url =
        ctx.resolver.resolve(&ctx.id).ok_or_else(|| SourceError::Unavailable(format!("no URL for {}", ctx.id)))?.url;
    match ctx.rt.block_on(resolve_stream(&ctx.http, &url)) {
        Ok(resolved) => Ok(resolved.response),
        Err(ResolveError::Http(e)) => Err(net(e)),
        Err(ResolveError::Status(c)) => {
            let transient = c == 408 || c == 429;
            if (400..500).contains(&c) && !transient {
                Err(SourceError::Unavailable(format!("HTTP {c}")))
            } else {
                Err(SourceError::Network(format!("HTTP {c}")))
            }
        }
        Err(ResolveError::Unsupported) => Err(SourceError::Format(UNSUPPORTED.into())),
        Err(ResolveError::TooManyHops) => Err(SourceError::Format("too many playlist hops".into())),
        Err(ResolveError::ListTooBig) => Err(SourceError::Format("lista demasiado grande".into())),
        Err(ResolveError::EmptyList) => Err(SourceError::Format("playlist without streams".into())),
    }
}

/// Abre una conexión nueva y prueba el formato. El título ICY se publica en `title`.
fn open(ctx: &Ctx, title: &Arc<Mutex<Option<String>>>) -> Result<Opened, SourceError> {
    let resp = connect(ctx)?;
    let ct = mime(&resp);
    let metaint =
        resp.headers().get("icy-metaint").and_then(|v| v.to_str().ok()).and_then(|v| v.trim().parse::<usize>().ok());
    let body = BodyReader { rt: ctx.rt.clone(), resp, chunk: Vec::new(), pos: 0 };
    let icy = IcyReader::new(body, metaint, title.clone());
    let mut hint = Hint::new();
    match ct.as_deref() {
        Some("audio/mpeg") => {
            hint.with_extension("mp3");
        }
        Some("audio/aac" | "audio/aacp") => {
            hint.with_extension("aac");
        }
        _ => {}
    }
    let mss = MediaSourceStream::new(Box::new(Sequential(icy)), MediaSourceStreamOptions::default());
    let format = symphonia::default::get_probe()
        .format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())
        .map_err(sym_to_source)?
        .format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec == CODEC_TYPE_AAC || t.codec_params.codec == CODEC_TYPE_MP3)
        .ok_or_else(|| SourceError::Format("unsupported codec".into()))?;
    let p = &track.codec_params;
    let sample_rate = p.sample_rate.ok_or_else(|| SourceError::Format("no sample rate".into()))?;
    let channels = p.channels.map(|c| c.count() as u16).ok_or_else(|| SourceError::Format("no channels".into()))?;
    let (codec, asc) = if p.codec == CODEC_TYPE_AAC {
        let asc = match &p.extra_data {
            Some(d) if !d.is_empty() => d.to_vec(),
            _ => asc_for_lc(sample_rate, channels)
                .ok_or_else(|| SourceError::Format("AAC with unsupported parameters".into()))?
                .to_vec(),
        };
        (Codec::Aac, asc)
    } else {
        (Codec::Mp3, Vec::new())
    };
    let tb = p.time_base.map(|t| (t.numer, t.denom)).unwrap_or((1, sample_rate));
    let track_id = track.id;
    Ok(Opened { reader: format, track_id, params: Params { codec, asc, sample_rate, channels }, tb })
}

struct State {
    ctx: Ctx,
    retry_delay: Duration,
    reader: Box<dyn FormatReader>,
    track_id: u32,
    params: Params,
    tb: (u32, u32),
    /// Título ICY más reciente publicado por el lector (compartido entre conexiones).
    title: Arc<Mutex<Option<String>>>,
    /// Último título entregado en un segmento.
    sent_title: Option<String>,
    /// Muestras entregadas hasta ahora (da un `start_time` continuo aunque se reconecte).
    samples: u64,
    /// Siguiente segmento que se espera pedir.
    next: usize,
    /// Segmentos leídos por adelantado (peticiones concurrentes desordenadas).
    ready: BTreeMap<usize, SegmentData>,
    /// Fallo definitivo (reconexiones agotadas): se devuelve sin volver a conectar.
    dead: Option<SourceError>,
}

struct LiveHandle {
    state: Arc<Mutex<State>>,
}

enum Pull {
    Packet(symphonia::core::formats::Packet),
    /// Corte de red o EOF: hay que reconectar.
    Dropped,
}

impl State {
    fn pull(&mut self) -> Result<Pull, SourceError> {
        loop {
            match self.reader.next_packet() {
                Ok(p) if p.track_id() == self.track_id => return Ok(Pull::Packet(p)),
                Ok(_) => continue,
                Err(SymError::IoError(_)) => return Ok(Pull::Dropped),
                // Un paquete corrupto aislado no corta la emisora: se salta.
                Err(SymError::DecodeError(_)) => continue,
                Err(e) => return Err(sym_to_source(e)),
            }
        }
    }

    fn reconnect(&mut self) -> Result<(), SourceError> {
        for _ in 0..RECONNECTS {
            std::thread::sleep(self.retry_delay);
            match open(&self.ctx, &self.title) {
                Ok(o) if o.params == self.params => {
                    self.reader = o.reader;
                    self.track_id = o.track_id;
                    self.tb = o.tb;
                    return Ok(());
                }
                Ok(_) => return Err(SourceError::Format("the stream changed format".into())),
                // HLS u Ogg al reconectar es definitivo; un probe fallido (cuerpo vacío o cortado) se reintenta.
                Err(SourceError::Format(m)) if m == UNSUPPORTED => return Err(SourceError::Format(m)),
                Err(_) => {}
            }
        }
        let e = SourceError::Unavailable("the station is not responding".into());
        self.dead = Some(e.clone());
        Err(e)
    }

    fn to_samples(&self, dur: u64) -> u64 {
        let (n, d) = self.tb;
        (dur as u128 * n as u128 * self.params.sample_rate as u128 / d as u128) as u64
    }

    fn read_segment(&mut self, i: usize) -> Result<SegmentData, SourceError> {
        if let Some(e) = &self.dead {
            return Err(e.clone());
        }
        if let Some(d) = self.ready.remove(&i) {
            return Ok(d);
        }
        if i < self.next {
            return Err(SourceError::Format(format!("segment {i} already consumed")));
        }
        for j in self.next..i {
            let d = self.read_one()?;
            self.ready.insert(j, d);
        }
        self.read_one()
    }

    /// Lee el siguiente segmento en directo. Si falla, los paquetes leídos se pierden y `next`
    /// no avanza: el reintento pide el mismo índice.
    fn read_one(&mut self) -> Result<SegmentData, SourceError> {
        let target = LIVE_SEGMENT.as_secs() * self.params.sample_rate as u64;
        let (start, mut got) = (self.samples, 0u64);
        let mut frames = Vec::new();
        while got < target {
            match self.pull()? {
                Pull::Packet(p) => {
                    got += self.to_samples(p.dur());
                    frames.push(p.buf().to_vec());
                }
                Pull::Dropped => self.reconnect()?,
            }
        }
        self.samples += got;
        self.next += 1;
        let current = self.title.lock().ok().and_then(|t| t.clone());
        let title = if current != self.sent_title && current.is_some() {
            self.sent_title = current.clone();
            current
        } else {
            None
        };
        Ok(SegmentData { frames, start_time: Some(start), title })
    }
}

#[async_trait::async_trait]
impl TrackSource for LiveSource {
    async fn prepare(&self, id: &TrackId) -> Result<PreparedTrack, SourceError> {
        let ctx = Ctx { http: self.http.clone(), resolver: self.resolver.clone(), rt: self.rt.clone(), id: id.clone() };
        let retry_delay = self.retry_delay;
        let id = id.clone();
        self.rt
            .spawn_blocking(move || {
                let title = Arc::new(Mutex::new(None));
                let o = open(&ctx, &title)?;
                let init =
                    InitInfo::plain(o.params.codec, o.params.asc.clone(), o.params.sample_rate, o.params.channels);
                let state = State {
                    ctx,
                    retry_delay,
                    reader: o.reader,
                    track_id: o.track_id,
                    params: o.params,
                    tb: o.tb,
                    title,
                    sent_title: None,
                    samples: 0,
                    next: 0,
                    ready: BTreeMap::new(),
                    dead: None,
                };
                Ok(PreparedTrack {
                    id,
                    duration: Duration::ZERO,
                    init,
                    segment_durations: vec![LIVE_SEGMENT],
                    live: true,
                    handle: Box::new(LiveHandle { state: Arc::new(Mutex::new(state)) }),
                })
            })
            .await
            .map_err(|e| SourceError::Network(e.to_string()))?
    }

    async fn segment(&self, track: &PreparedTrack, index: usize) -> Result<Vec<Vec<u8>>, SourceError> {
        Ok(self.segment_timed(track, index).await?.frames)
    }

    async fn segment_timed(&self, track: &PreparedTrack, index: usize) -> Result<SegmentData, SourceError> {
        let handle =
            track.handle.downcast_ref::<LiveHandle>().ok_or_else(|| SourceError::Format("handle ajeno".into()))?;
        let state = handle.state.clone();
        self.rt
            .spawn_blocking(move || {
                let mut s = state.lock().map_err(|_| SourceError::Format("estado envenenado".into()))?;
                s.read_segment(index)
            })
            .await
            .map_err(|e| SourceError::Network(e.to_string()))?
    }

    async fn release(&self, _track: PreparedTrack) {}
}
