//! `PlainSource`: audio normal por HTTP como segmentos virtuales de 10 s.
use crate::range::{http_error, HttpError, RangeReader};
use player::decode::{asc_for_lc, Codec};
use player::fmp4::InitInfo;
use player::source::{PreparedTrack, SegmentData, SourceError, TrackId, TrackSource};
use std::collections::BTreeMap;
use std::io;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use symphonia::core::codecs::{CODEC_TYPE_AAC, CODEC_TYPE_MP3};
use symphonia::core::errors::{Error as SymError, SeekErrorKind};
use symphonia::core::formats::{FormatOptions, FormatReader, Packet, SeekMode, SeekTo};
use symphonia::core::io::{MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units::Time;

pub const SEGMENT: Duration = Duration::from_secs(10);
pub const CHUNK: u64 = 256 * 1024;

pub struct ResolvedAudio {
    pub url: String,
    pub duration_hint: Option<Duration>,
}

pub trait UrlResolver: Send + Sync {
    fn resolve(&self, id: &str) -> Option<ResolvedAudio>;
}

pub struct PlainSource {
    http: reqwest::Client,
    resolver: Arc<dyn UrlResolver>,
    rt: tokio::runtime::Handle,
}

impl PlainSource {
    pub fn new(http: reqwest::Client, resolver: Arc<dyn UrlResolver>, rt: tokio::runtime::Handle) -> Self {
        PlainSource { http, resolver, rt }
    }
}

struct State {
    reader: Box<dyn FormatReader>,
    track_id: u32,
    /// Siguiente segmento que se espera pedir.
    next: usize,
    /// Primer paquete del siguiente segmento, ya leído.
    pending: Option<Packet>,
    /// Segmentos ya leídos por adelantado (peticiones concurrentes que llegan desordenadas).
    ready: BTreeMap<usize, SegmentData>,
    sample_rate: u32,
    /// Base de tiempo de la pista: segundos = ts * numer / denom.
    tb_numer: u32,
    tb_denom: u32,
    segments: usize,
}

struct PlainHandle {
    state: Arc<Mutex<State>>,
}

pub(crate) fn io_to_source(e: &io::Error) -> SourceError {
    match http_error(e) {
        Some(HttpError::Status(s @ (404 | 410))) => SourceError::Unavailable(format!("HTTP {s}")),
        Some(HttpError::Status(s)) => SourceError::Network(format!("HTTP {s}")),
        Some(HttpError::Net(m)) => SourceError::Network(m.clone()),
        None => SourceError::Network(e.to_string()),
    }
}

pub(crate) fn sym_to_source(e: SymError) -> SourceError {
    match e {
        SymError::IoError(e) => io_to_source(&e),
        other => SourceError::Format(other.to_string()),
    }
}

fn extension(url: &str) -> Option<String> {
    let path = url.split(['?', '#']).next()?;
    let last = path.rsplit('/').next()?;
    let (_, ext) = last.rsplit_once('.')?;
    Some(ext.to_ascii_lowercase())
}

fn segment_durations(total: Duration) -> Vec<Duration> {
    let mut out = Vec::new();
    let mut left = total;
    while left > Duration::ZERO {
        let d = left.min(SEGMENT);
        out.push(d);
        left -= d;
    }
    out
}

impl State {
    fn to_samples(&self, ts: u64) -> u64 {
        (ts as u128 * self.tb_numer as u128 * self.sample_rate as u128 / self.tb_denom as u128) as u64
    }

    /// `ts` (unidades de la pista) a partir del cual empieza el segmento `i`.
    fn boundary(&self, i: usize) -> u64 {
        (i as u128 * SEGMENT.as_secs() as u128 * self.tb_denom as u128 / self.tb_numer as u128) as u64
    }

    /// `ts` (unidades de la pista) que ocupan `n` segmentos.
    fn boundary_len(&self, n: usize) -> u64 {
        self.boundary(n)
    }

    fn next_packet(&mut self) -> Result<Option<Packet>, SourceError> {
        loop {
            match self.reader.next_packet() {
                Ok(p) if p.track_id() == self.track_id => return Ok(Some(p)),
                Ok(_) => continue,
                Err(SymError::IoError(e)) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
                Err(e) => return Err(sym_to_source(e)),
            }
        }
    }

    /// Atiende `i` sin seeks espurios aunque lleguen dos peticiones vecinas en cualquier orden:
    /// si `i` ya se leyó, sale de `ready`; si está 1-2 por delante de `next`, se leen en orden
    /// los intermedios y se guardan. Solo se hace seek hacia atrás o más allá de `next + 2`.
    fn read_segment(&mut self, i: usize) -> Result<SegmentData, SourceError> {
        if i >= self.segments {
            return Err(SourceError::Format(format!("segment {i} out of range")));
        }
        if let Some(d) = self.ready.remove(&i) {
            return Ok(d);
        }
        if i > self.next && i - self.next <= 2 {
            for j in self.next..i {
                let d = self.read_one(j)?;
                self.ready.insert(j, d);
            }
        }
        self.read_one(i)
    }

    /// Lee el segmento `i`; ante cualquier error invalida la posición para que el
    /// reintento haga seek al inicio del segmento.
    fn read_one(&mut self, i: usize) -> Result<SegmentData, SourceError> {
        let res = self.read_one_inner(i);
        if res.is_err() {
            self.invalidate();
        }
        res
    }

    fn invalidate(&mut self) {
        self.next = usize::MAX;
        self.pending = None;
    }

    fn read_one_inner(&mut self, i: usize) -> Result<SegmentData, SourceError> {
        if i != self.next {
            self.pending = None;
            self.ready.clear();
            let to = SeekTo::Time { time: Time::new(i as u64 * SEGMENT.as_secs(), 0.0), track_id: Some(self.track_id) };
            match self.reader.seek(SeekMode::Coarse, to) {
                Ok(_) => {}
                // Más allá del final (p. ej. la duración del feed excede el audio): vacío.
                Err(SymError::SeekError(SeekErrorKind::OutOfRange)) => return Ok(self.empty_past_eof()),
                Err(SymError::IoError(e)) if e.kind() == io::ErrorKind::UnexpectedEof => {
                    return Ok(self.empty_past_eof())
                }
                Err(e) => return Err(sym_to_source(e)),
            }
        }
        // El último segmento llega como mucho a 2 × SEGMENT más allá de su inicio: si la duración
        // se subestimó, se trunca la cola en vez de cargar minutos de audio en memoria.
        let last = i + 1 >= self.segments;
        let end = Some(if last { self.boundary(i) + self.boundary_len(2) } else { self.boundary(i + 1) });
        let mut truncating = false;
        let mut frames = Vec::new();
        let mut start_time = None;
        let mut leftover = None;
        loop {
            let packet = match self.pending.take() {
                Some(p) => Some(p),
                None => self.next_packet()?,
            };
            let Some(p) = packet else { break };
            if end.is_some_and(|e| p.ts() >= e) && !frames.is_empty() {
                if last {
                    truncating = true;
                } else {
                    leftover = Some(p);
                }
                break;
            }
            if start_time.is_none() {
                start_time = Some(self.to_samples(p.ts()));
            }
            frames.push(p.buf().to_vec());
        }
        self.pending = leftover;
        // Tras truncar no se sabe dónde está el lector respecto a un siguiente segmento: obliga a seek.
        self.next = if truncating { usize::MAX } else { i + 1 };
        Ok(SegmentData { frames, start_time, title: None })
    }

    fn empty_past_eof(&mut self) -> SegmentData {
        self.invalidate();
        SegmentData { frames: Vec::new(), start_time: None, title: None }
    }
}

fn probe(
    http: reqwest::Client,
    rt: tokio::runtime::Handle,
    url: String,
    hint_duration: Option<Duration>,
    id: TrackId,
) -> Result<PreparedTrack, SourceError> {
    let reader = RangeReader::open(http, &url, rt).map_err(|e| io_to_source(&e))?;
    let mut hint = Hint::new();
    if let Some(ext) = extension(&url) {
        hint.with_extension(&ext);
    }
    let mss = MediaSourceStream::new(Box::new(reader), MediaSourceStreamOptions::default());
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
    // La duración del contenedor manda; el hint del feed solo si falta (un hint largo haría
    // que «terminó» no se detecte). Un hint corto no infla el último segmento: ver `read_one_inner`.
    let from_frames = p.n_frames.map(|n| Duration::from_secs_f64(n as f64 / sample_rate as f64));
    let duration = from_frames
        .or(hint_duration)
        .ok_or_else(|| SourceError::Format("unknown duration".into()))?;
    let segment_durations = segment_durations(duration);
    let tb = p.time_base.map(|t| (t.numer, t.denom)).unwrap_or((1, sample_rate));
    let state = State {
        track_id: track.id,
        reader: format,
        next: 0,
        pending: None,
        ready: BTreeMap::new(),
        sample_rate,
        tb_numer: tb.0,
        tb_denom: tb.1,
        segments: segment_durations.len(),
    };
    Ok(PreparedTrack {
        id,
        duration,
        init: InitInfo::plain(codec, asc, sample_rate, channels),
        segment_durations,
        live: false,
        handle: Box::new(PlainHandle { state: Arc::new(Mutex::new(state)) }),
    })
}

#[async_trait::async_trait]
impl TrackSource for PlainSource {
    async fn prepare(&self, id: &TrackId) -> Result<PreparedTrack, SourceError> {
        let resolved = self
            .resolver
            .resolve(id)
            .ok_or_else(|| SourceError::Unavailable(format!("no URL for {id}")))?;
        let (http, rt, id) = (self.http.clone(), self.rt.clone(), id.clone());
        self.rt
            .spawn_blocking(move || probe(http, rt, resolved.url, resolved.duration_hint, id))
            .await
            .map_err(|e| SourceError::Network(e.to_string()))?
    }

    async fn segment(&self, track: &PreparedTrack, index: usize) -> Result<Vec<Vec<u8>>, SourceError> {
        Ok(self.segment_timed(track, index).await?.frames)
    }

    async fn segment_timed(&self, track: &PreparedTrack, index: usize) -> Result<SegmentData, SourceError> {
        let handle = track
            .handle
            .downcast_ref::<PlainHandle>()
            .ok_or_else(|| SourceError::Format("handle ajeno".into()))?;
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
