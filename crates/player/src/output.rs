//! Salida de audio por PipeWire con ring buffer (~500 ms) y volumen por software.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::sink::{AudioSink, WriteError};
use ringbuf::traits::{Consumer, Observer, Producer, Split};
use ringbuf::{HeapCons, HeapProd, HeapRb};

use pipewire as pw;
use pw::{properties::properties, spa};
use spa::pod::Pod;

#[derive(Debug, thiserror::Error)]
pub enum OutputError {
    #[error("PipeWire: {0}")]
    PipeWire(String),
    #[error("invalid audio parameters: {0}")]
    BadParams(String),
    #[error("the audio output stopped consuming (stalled)")]
    Stalled,
    #[error("write interrupted by shutdown")]
    Interrupted,
}

/// Tiempo máximo sin que avance la reproducción antes de declarar `Stalled`.
const STALL_TIMEOUT: Duration = Duration::from_secs(2);

struct Shared {
    volume: AtomicU32,
    /// Frames consumidos por el callback desde el último flush/configure.
    played: AtomicU64,
    /// El escritor pide al callback que vacíe el ring buffer; el callback lo baja al hacerlo.
    flush_req: AtomicBool,
}

enum Cmd {
    Active(bool),
    Quit,
}

/// Un stream PipeWire con su hilo y su ring buffer SPSC.
struct Stream {
    shared: Arc<Shared>,
    prod: HeapProd<f32>,
    cmd: pw::channel::Sender<Cmd>,
    thread: Option<JoinHandle<()>>,
}

pub struct PipeWireOutput {
    interrupt: Option<Arc<AtomicBool>>,
    stream: Stream,
    rate: u32,
    channels: u16,
    paused: bool,
    volume: f32,
    latency: Duration,
    /// Un `flush` agotó su plazo y el callback aún no ha vaciado el ring: hasta que lo
    /// confirme no se encola audio nuevo (se perdería con el vaciado tardío).
    flush_pending: bool,
}

impl Stream {
    fn new(sample_rate: u32, channels: u16, volume: f32) -> Result<Stream, OutputError> {
        if sample_rate == 0 || channels == 0 || channels as usize > spa::param::audio::MAX_CHANNELS
        {
            return Err(OutputError::BadParams(format!("{sample_rate} Hz, {channels} channels")));
        }
        let capacity = (sample_rate as usize / 2) * channels as usize; // ~500 ms
        let (prod, cons) = HeapRb::<f32>::new(capacity).split();
        let shared = Arc::new(Shared {
            volume: AtomicU32::new(volume.to_bits()),
            played: AtomicU64::new(0),
            flush_req: AtomicBool::new(false),
        });
        let (cmd_tx, cmd_rx) = pw::channel::channel::<Cmd>();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
        let sh = shared.clone();
        let thread = std::thread::Builder::new()
            .name("atemusic-pw".into())
            .spawn(move || {
                if let Err(e) = run_loop(sh, cons, sample_rate, channels, cmd_rx, &ready_tx) {
                    let _ = ready_tx.send(Err(e.to_string()));
                }
            })
            .map_err(|e| OutputError::PipeWire(e.to_string()))?;
        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Stream { shared, prod, cmd: cmd_tx, thread: Some(thread) }),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(OutputError::PipeWire(e))
            }
            Err(_) => Err(OutputError::PipeWire("the PipeWire thread ended".into())),
        }
    }

    fn set_active(&self, active: bool) {
        let _ = self.cmd.send(Cmd::Active(active));
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        let _ = self.cmd.send(Cmd::Quit);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl PipeWireOutput {
    pub fn open(sample_rate: u32, channels: u16) -> Result<PipeWireOutput, OutputError> {
        Ok(PipeWireOutput {
            interrupt: None,
            stream: Stream::new(sample_rate, channels, 1.0)?,
            rate: sample_rate,
            channels,
            paused: false,
            volume: 1.0,
            latency: Duration::from_millis(100),
            flush_pending: false,
        })
    }

    /// Bloquea hasta que se haya reproducido todo lo encolado (o la salida se atasque).
    pub fn drain(&self) {
        let mut last = self.stream.shared.played.load(Ordering::Relaxed);
        let mut since = Instant::now();
        while !self.stream.prod.is_empty() {
            std::thread::sleep(Duration::from_millis(10));
            let now = self.stream.shared.played.load(Ordering::Relaxed);
            if now != last {
                last = now;
                since = Instant::now();
            } else if since.elapsed() >= STALL_TIMEOUT {
                return;
            }
        }
        std::thread::sleep(self.latency);
    }
}

impl AudioSink for PipeWireOutput {
    fn configure(&mut self, sample_rate: u32, channels: u16) -> Result<(), OutputError> {
        if sample_rate == self.rate && channels == self.channels {
            self.flush();
            return Ok(());
        }
        // Se destruye primero el stream viejo (Drop) y se crea el nuevo.
        let new = Stream::new(sample_rate, channels, self.volume)?;
        self.stream = new;
        self.rate = sample_rate;
        self.channels = channels;
        self.paused = false;
        self.flush_pending = false;
        Ok(())
    }

    fn write(&mut self, pcm: &[f32]) -> Result<(), WriteError> {
        let ch = usize::from(self.channels.max(1));
        let mut rest = pcm;
        let mut last = self.stream.shared.played.load(Ordering::Relaxed);
        let mut since = Instant::now();
        let stalled = |rest: &[f32]| WriteError {
            written_frames: (pcm.len() - rest.len()) / ch,
            error: OutputError::Stalled,
        };
        let interrupted = |rest: &[f32]| WriteError {
            written_frames: (pcm.len() - rest.len()) / ch,
            error: OutputError::Interrupted,
        };
        let is_interrupted = || self.interrupt.as_ref().is_some_and(|f| f.load(Ordering::SeqCst));
        // Un flush anterior que no llegó a ejecutarse: se espera su confirmación.
        while self.flush_pending {
            if is_interrupted() {
                return Err(interrupted(rest));
            }
            if !self.stream.shared.flush_req.load(Ordering::SeqCst) {
                self.flush_pending = false;
                break;
            }
            if since.elapsed() >= STALL_TIMEOUT {
                return Err(stalled(rest));
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        while !rest.is_empty() {
            if is_interrupted() {
                return Err(interrupted(rest));
            }
            let take = rest.len().min(self.stream.prod.vacant_len()) / ch * ch;
            let n = self.stream.prod.push_slice(&rest[..take]);
            if n > 0 {
                rest = &rest[n..];
                // Escribir con espacio libre tampoco es prueba de atasco.
                since = Instant::now();
                continue;
            }
            let now = self.stream.shared.played.load(Ordering::Relaxed);
            if now != last {
                last = now;
                since = Instant::now();
            } else if since.elapsed() >= STALL_TIMEOUT {
                return Err(stalled(rest));
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        Ok(())
    }

    fn flush(&mut self) {
        let sh = self.stream.shared.clone();
        sh.flush_req.store(true, Ordering::SeqCst);
        // Con el stream inactivo el callback no corre: se activa un momento para que vacíe.
        if self.paused {
            self.stream.set_active(true);
        }
        let t = Instant::now();
        while sh.flush_req.load(Ordering::SeqCst) && t.elapsed() < Duration::from_millis(500) {
            std::thread::sleep(Duration::from_millis(1));
        }
        if self.paused {
            self.stream.set_active(false);
        }
        // `played` lo pone a 0 el callback al vaciar; el productor no lo toca para no
        // pisar audio nuevo. Si el callback no llegó a tiempo, la petición sigue activa
        // y `write` esperará su confirmación antes de encolar nada.
        self.flush_pending = sh.flush_req.load(Ordering::SeqCst);
    }

    fn pause(&mut self) {
        self.paused = true;
        self.stream.set_active(false);
    }

    fn resume(&mut self) {
        self.paused = false;
        self.stream.set_active(true);
    }

    fn set_volume(&mut self, v: f32) {
        self.volume = v.clamp(0.0, 1.0);
        self.stream.shared.volume.store(self.volume.to_bits(), Ordering::Relaxed);
    }

    fn played_frames(&self) -> u64 {
        self.stream.shared.played.load(Ordering::Relaxed)
    }

    fn set_interrupt(&mut self, flag: Arc<AtomicBool>) {
        self.interrupt = Some(flag);
    }
}

fn run_loop(
    shared: Arc<Shared>,
    mut cons: HeapCons<f32>,
    rate: u32,
    channels: u16,
    cmd_rx: pw::channel::Receiver<Cmd>,
    ready: &mpsc::Sender<Result<(), String>>,
) -> Result<(), pw::Error> {
    pw::init();
    let mainloop = pw::main_loop::MainLoopRc::new(None)?;
    let context = pw::context::ContextRc::new(&mainloop, None)?;
    let core = context.connect_rc(None)?;

    let stream = pw::stream::StreamRc::new(
        core.clone(),
        "atemusic",
        properties! {
            *pw::keys::MEDIA_TYPE => "Audio",
            *pw::keys::MEDIA_ROLE => "Music",
            *pw::keys::MEDIA_CATEGORY => "Playback",
            *pw::keys::NODE_NAME => "atemusic",
            *pw::keys::NODE_LATENCY => format!("1024/{rate}"),
        },
    )?;

    let stride = std::mem::size_of::<f32>() * channels as usize;
    let sh = shared.clone();
    let _listener = stream
        .add_local_listener_with_user_data(())
        .process(move |stream, _| {
            let Some(mut buffer) = stream.dequeue_buffer() else { return };
            let buffer_requested = buffer.requested();
            let datas = buffer.datas_mut();
            let data = &mut datas[0];
            let mut n_frames = 0;
            if let Some(slice) = data.data() {
                n_frames = slice.len() / stride;
                let requested = buffer_requested as usize;
                if requested > 0 {
                    n_frames = n_frames.min(requested);
                }
                let want = n_frames * channels as usize;
                let vol = f32::from_bits(sh.volume.load(Ordering::Relaxed));
                if sh.flush_req.load(Ordering::SeqCst) {
                    cons.clear();
                    sh.played.store(0, Ordering::SeqCst);
                    sh.flush_req.store(false, Ordering::SeqCst);
                }
                // Sin Mutex ni asignaciones: se lee del SPSC directamente a un array en pila.
                let mut tmp = [0.0f32; 1024];
                let mut got_total = 0;
                while got_total < want {
                    let take = (want - got_total).min(tmp.len());
                    let got = cons.pop_slice(&mut tmp[..take]);
                    for (j, s) in tmp[..take].iter().enumerate() {
                        // silencio si hay underrun (j >= got)
                        let v = if j < got { *s * vol } else { 0.0 };
                        let o = (got_total + j) * 4;
                        slice[o..o + 4].copy_from_slice(&v.to_le_bytes());
                    }
                    got_total += take;
                    sh.played.fetch_add((got / channels as usize) as u64, Ordering::Relaxed);
                    if got < take {
                        // underrun: el resto hasta `want` es silencio
                        for o in got_total..want {
                            slice[o * 4..o * 4 + 4].copy_from_slice(&0.0f32.to_le_bytes());
                        }
                        break;
                    }
                }
            }
            let chunk = data.chunk_mut();
            *chunk.offset_mut() = 0;
            *chunk.stride_mut() = stride as _;
            *chunk.size_mut() = (stride * n_frames) as _;
        })
        .register()?;

    let mut info = spa::param::audio::AudioInfoRaw::new();
    info.set_format(spa::param::audio::AudioFormat::F32LE);
    info.set_rate(rate);
    info.set_channels(channels as u32);
    if channels == 1 {
        let mut pos = [0; spa::param::audio::MAX_CHANNELS];
        pos[0] = spa::sys::SPA_AUDIO_CHANNEL_MONO;
        info.set_position(pos);
    } else if channels == 2 {
        let mut pos = [0; spa::param::audio::MAX_CHANNELS];
        pos[0] = spa::sys::SPA_AUDIO_CHANNEL_FL;
        pos[1] = spa::sys::SPA_AUDIO_CHANNEL_FR;
        info.set_position(pos);
    }
    let values: Vec<u8> = pw::spa::pod::serialize::PodSerializer::serialize(
        std::io::Cursor::new(Vec::new()),
        &pw::spa::pod::Value::Object(pw::spa::pod::Object {
            type_: spa::sys::SPA_TYPE_OBJECT_Format,
            id: spa::sys::SPA_PARAM_EnumFormat,
            properties: info.into(),
        }),
    )
    .unwrap()
    .0
    .into_inner();
    let mut params = [Pod::from_bytes(&values).unwrap()];

    stream.connect(
        spa::utils::Direction::Output,
        None,
        pw::stream::StreamFlags::AUTOCONNECT
            | pw::stream::StreamFlags::MAP_BUFFERS
            | pw::stream::StreamFlags::RT_PROCESS,
        &mut params,
    )?;

    let ml = mainloop.clone();
    let st = stream.clone();
    let _cmd = cmd_rx.attach(mainloop.loop_(), move |c| match c {
        Cmd::Active(a) => {
            let _ = st.set_active(a);
        }
        Cmd::Quit => ml.quit(),
    });

    let _ = ready.send(Ok(()));
    mainloop.run();
    Ok(())
}
