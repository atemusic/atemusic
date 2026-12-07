#![allow(dead_code)]
//! Fakes para probar el motor sin red ni hardware.

use player::decode::{asc_from_adts, AacDecoder};
use player::fmp4::{EditList, InitInfo, Scheme};
use player::output::OutputError;
use player::sink::AudioSink;
use player::sink::WriteError;
use player::source::{PreparedTrack, SegmentData, SourceError, TrackId, TrackSource};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const SR: u32 = 44100;
pub const CH: u16 = 2;
pub const SEG_FRAMES: usize = 10;
pub const PRIMING: u64 = 2112;

/// Frames AAC crudos (sin ADTS) del fixture y su AudioSpecificConfig.
pub fn fixture() -> (Vec<Vec<u8>>, [u8; 2]) {
    let data = include_bytes!("../fixtures/sine440.aac");
    let mut out = Vec::new();
    let mut pos = 0;
    while pos + 7 <= data.len() {
        let len = (((data[pos + 3] & 0x03) as usize) << 11)
            | ((data[pos + 4] as usize) << 3)
            | ((data[pos + 5] as usize) >> 5);
        assert!(len >= 7 && pos + len <= data.len(), "ADTS truncado");
        out.push(data[pos + 7..pos + len].to_vec());
        pos += len;
    }
    (out, asc_from_adts(&data[..7]))
}

#[derive(Clone)]
pub struct TrackSpec {
    pub frames: Vec<Vec<u8>>,
    pub asc: [u8; 2],
    pub fail_segment: Option<usize>,
    pub fail_prepare: bool,
    /// Frames que se suman a la duración de cada segmento en `segment_durations`
    /// (simula EXTINF redondeados); `tfdt` sigue siendo el real.
    pub extinf_skew: u64,
    /// Pista en directo: segmentos sin fin (el fixture en bucle).
    pub live: bool,
    /// Título que trae el segmento `idx` (solo con `live`).
    pub title_at: Option<(usize, String)>,
}

impl TrackSpec {
    /// El fixture repetido `loops` veces.
    pub fn looped(loops: usize) -> TrackSpec {
        let (f, asc) = fixture();
        let mut frames = Vec::new();
        for _ in 0..loops {
            frames.extend(f.iter().cloned());
        }
        TrackSpec { frames, asc, fail_segment: None, fail_prepare: false, extinf_skew: 0, live: false, title_at: None }
    }

    pub fn with_extinf_skew(mut self, frames: u64) -> TrackSpec {
        self.extinf_skew = frames;
        self
    }

    /// Pista en directo: sin duración, un único valor en `segment_durations`.
    pub fn live(mut self) -> TrackSpec {
        self.live = true;
        self
    }

    pub fn with_title_at(mut self, idx: usize, title: &str) -> TrackSpec {
        self.title_at = Some((idx, title.to_string()));
        self
    }

    pub fn failing_segment(mut self, idx: usize) -> TrackSpec {
        self.fail_segment = Some(idx);
        self
    }

    pub fn decoded_frames(&self) -> u64 {
        self.frames.len() as u64 * 1024
    }

    pub fn init(&self) -> InitInfo {
        InitInfo {
            codec: player::decode::Codec::Aac,
            audio_specific_config: self.asc.to_vec(),
            sample_rate: SR,
            channels: CH,
            timescale: SR,
            movie_timescale: SR,
            // Quita el priming y 600 frames de relleno al final.
            edit: Some(EditList {
                media_time: PRIMING as i64,
                segment_duration: self.decoded_frames() - PRIMING - 600,
            }),
            scheme: Scheme::None,
            default_kid: None,
            default_iv_size: 0,
            constant_iv: None,
            pattern: None,
            default_sample_duration: 1024,
            default_sample_size: 0,
        }
    }

    /// Frames de salida válidos (tras el recorte).
    pub fn valid_frames(&self) -> u64 {
        player::gapless::trim_params(&self.init()).1.unwrap_or(self.decoded_frames())
    }

    /// PCM entrelazado de la pista entera decodificada de seguido, sin recortar.
    pub fn reference_pcm(&self) -> Vec<f32> {
        let mut d = AacDecoder::new(&self.asc).unwrap();
        self.frames.iter().flat_map(|f| d.decode(f).unwrap()).collect()
    }
}

#[derive(Default)]
pub struct FakeSource {
    tracks: Mutex<HashMap<TrackId, TrackSpec>>,
    pub prepares: AtomicUsize,
    pub releases: AtomicUsize,
    attempts: Mutex<HashMap<(TrackId, usize), usize>>,
    /// Espera dentro de `release` (para probar `shutdown_and_join`).
    pub release_delay: Mutex<Duration>,
}

impl FakeSource {
    pub fn with(tracks: Vec<(&str, TrackSpec)>) -> Arc<FakeSource> {
        let s = FakeSource::default();
        {
            let mut m = s.tracks.lock().unwrap();
            for (id, spec) in tracks {
                m.insert(id.to_string(), spec);
            }
        }
        Arc::new(s)
    }

    pub fn attempts(&self, id: &str, seg: usize) -> usize {
        *self.attempts.lock().unwrap().get(&(id.to_string(), seg)).unwrap_or(&0)
    }

    pub fn counts(&self) -> (usize, usize) {
        (self.prepares.load(Ordering::SeqCst), self.releases.load(Ordering::SeqCst))
    }
}

fn dur(frames: usize) -> Duration {
    Duration::from_nanos(frames as u64 * 1_000_000_000 / u64::from(SR))
}

#[async_trait::async_trait]
impl TrackSource for FakeSource {
    async fn prepare(&self, id: &TrackId) -> Result<PreparedTrack, SourceError> {
        let spec = self
            .tracks
            .lock()
            .unwrap()
            .get(id)
            .cloned()
            .ok_or_else(|| SourceError::Unavailable(id.clone()))?;
        if spec.fail_prepare {
            return Err(SourceError::Unavailable("prepare".into()));
        }
        self.prepares.fetch_add(1, Ordering::SeqCst);
        let n = spec.frames.len();
        if spec.live {
            let mut init = spec.init();
            init.edit = None;
            return Ok(PreparedTrack {
                id: id.clone(),
                duration: Duration::ZERO,
                init,
                segment_durations: vec![dur(SEG_FRAMES * 1024)],
                live: true,
                handle: Box::new(spec),
            });
        }
        let segs: Vec<Duration> = (0..n.div_ceil(SEG_FRAMES))
            .map(|i| dur((n - i * SEG_FRAMES).min(SEG_FRAMES) * 1024 + spec.extinf_skew as usize))
            .collect();
        Ok(PreparedTrack {
            id: id.clone(),
            duration: dur(n * 1024),
            init: spec.init(),
            segment_durations: segs,
            live: false,
            handle: Box::new(spec),
        })
    }

    async fn segment(&self, track: &PreparedTrack, index: usize) -> Result<Vec<Vec<u8>>, SourceError> {
        *self.attempts.lock().unwrap().entry((track.id.clone(), index)).or_insert(0) += 1;
        let spec = track
            .handle
            .downcast_ref::<TrackSpec>()
            .ok_or_else(|| SourceError::Format("handle".into()))?;
        if spec.fail_segment == Some(index) {
            return Err(SourceError::Network("caída".into()));
        }
        if spec.live {
            let n = spec.frames.len();
            return Ok((0..SEG_FRAMES).map(|k| spec.frames[(index * SEG_FRAMES + k) % n].clone()).collect());
        }
        let from = index * SEG_FRAMES;
        spec.frames
            .get(from..(from + SEG_FRAMES).min(spec.frames.len()))
            .map(|s| s.to_vec())
            .ok_or_else(|| SourceError::Format("segmento fuera de rango".into()))
    }

    async fn segment_timed(&self, track: &PreparedTrack, index: usize) -> Result<SegmentData, SourceError> {
        let frames = self.segment(track, index).await?;
        let title = track
            .handle
            .downcast_ref::<TrackSpec>()
            .and_then(|s| s.title_at.as_ref().filter(|(i, _)| *i == index).map(|(_, t)| t.clone()));
        Ok(SegmentData { frames, start_time: Some((index * SEG_FRAMES * 1024) as u64), title })
    }

    async fn release(&self, _track: PreparedTrack) {
        let d = *self.release_delay.lock().unwrap();
        if !d.is_zero() {
            tokio::time::sleep(d).await;
        }
        self.releases.fetch_add(1, Ordering::SeqCst);
    }
}

pub struct SinkState {
    /// PCM recibido desde el último flush.
    pub pcm: Vec<f32>,
    /// PCM que había en cada flush (en orden).
    pub flushed: Vec<Vec<f32>>,
    /// Frames escritos en total (no se reinicia).
    pub total_frames: u64,
    played: u64,
    pub configs: Vec<(u32, u16)>,
    pub paused: bool,
    pub volume: f32,
    /// Frames que aún puede aceptar antes de bloquear `write`.
    pub allowance: u64,
    /// `write` está bloqueado esperando `allowance`.
    pub blocked: bool,
    /// `write` devuelve `Stalled`.
    pub stall: bool,
    /// Consumo detenido: lo escrito no avanza `played_frames` hasta `set_hold(false)`.
    pub hold: bool,
    held: u64,
    /// El próximo `write` acepta solo este número de frames y falla con `Stalled`.
    pub stall_after: Option<usize>,
}

impl SinkState {
    pub fn set_hold(&mut self, hold: bool) {
        self.hold = hold;
        if !hold {
            self.played += self.held;
            self.held = 0;
        }
    }
}

pub type Probe = Arc<Mutex<SinkState>>;

/// Consume al instante; `allowance` y `stall` permiten sincronizar los tests sin sleeps.
pub struct FakeSink(Probe, Option<Arc<AtomicBool>>);

impl FakeSink {
    pub fn new() -> (Box<FakeSink>, Probe) {
        let p = Arc::new(Mutex::new(SinkState {
            pcm: Vec::new(),
            flushed: Vec::new(),
            total_frames: 0,
            played: 0,
            configs: Vec::new(),
            paused: false,
            volume: 1.0,
            allowance: u64::MAX,
            blocked: false,
            stall: false,
            hold: false,
            held: 0,
            stall_after: None,
        }));
        (Box::new(FakeSink(p.clone(), None)), p)
    }
}

impl AudioSink for FakeSink {
    fn configure(&mut self, sample_rate: u32, channels: u16) -> Result<(), OutputError> {
        let mut s = self.0.lock().unwrap();
        s.configs.push((sample_rate, channels));
        s.played = 0;
        Ok(())
    }

    fn write(&mut self, pcm: &[f32]) -> Result<(), WriteError> {
        let frames = (pcm.len() / usize::from(CH)) as u64;
        let start = Instant::now();
        loop {
            if self.1.as_ref().is_some_and(|f| f.load(std::sync::atomic::Ordering::SeqCst)) {
                return Err(WriteError { written_frames: 0, error: OutputError::Interrupted });
            }
            {
                let mut s = self.0.lock().unwrap();
                if s.stall {
                    return Err(WriteError { written_frames: 0, error: OutputError::Stalled });
                }
                if let Some(n) = s.stall_after.take() {
                    let n = n.min(frames as usize);
                    s.pcm.extend_from_slice(&pcm[..n * usize::from(CH)]);
                    s.total_frames += n as u64;
                    s.played += n as u64;
                    return Err(WriteError { written_frames: n, error: OutputError::Stalled });
                }
                if frames <= s.allowance {
                    s.allowance -= frames;
                    s.blocked = false;
                    s.pcm.extend_from_slice(pcm);
                    s.total_frames += frames;
                    if s.hold {
                        s.held += frames;
                    } else {
                        s.played += frames;
                    }
                    return Ok(());
                }
                s.blocked = true;
            }
            if start.elapsed() > Duration::from_secs(20) {
                return Err(WriteError { written_frames: 0, error: OutputError::Stalled });
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn flush(&mut self) {
        let mut s = self.0.lock().unwrap();
        let old = std::mem::take(&mut s.pcm);
        s.flushed.push(old);
        s.played = 0;
        s.held = 0;
    }

    fn pause(&mut self) {
        self.0.lock().unwrap().paused = true;
    }

    fn resume(&mut self) {
        self.0.lock().unwrap().paused = false;
    }

    fn set_volume(&mut self, v: f32) {
        self.0.lock().unwrap().volume = v;
    }

    fn played_frames(&self) -> u64 {
        self.0.lock().unwrap().played
    }

    fn set_interrupt(&mut self, flag: Arc<AtomicBool>) {
        self.1 = Some(flag);
    }
}
