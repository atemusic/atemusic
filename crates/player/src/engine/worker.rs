//! Hilo del motor: máquina de estados, cola, decodificación y escritura al sink.
//!
//! Un único canal (`Msg`) lleva tanto los comandos como los resultados de las tareas de
//! red, de modo que el hilo solo bloquea en `recv_timeout` o en `AudioSink::write`
//! (que como mucho espera el buffer de ~500 ms y el atasco de 2 s).

use super::queue::Queue;
use super::{Command, EngineConfig, EngineError, ErrorKind, Event, Live, PlaybackState, RepeatMode, Shared};
use crate::decode::AudioDecoder;
use crate::gapless::{trim_params, Trimmer};
use crate::output::OutputError;
use crate::sink::AudioSink;
use crate::source::{PreparedTrack, SegmentData, SourceError, TrackId, TrackSource};
use std::collections::{BTreeMap, VecDeque};
use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::runtime::Handle;

/// Frames de pre-roll al decodificar tras un seek: el MDCT de AAC solapa con el frame
/// anterior, así que se decodifican (y descartan) 2 frames antes del punto exacto.
const PREROLL_FRAMES: u64 = 2048;
/// "Anterior" reinicia la pista si la posición supera este umbral.
const PREVIOUS_RESTART: Duration = Duration::from_secs(3);
/// Cada cuánto se sondea el sink cuando se espera a que consuma.
const FAST_POLL: Duration = Duration::from_millis(5);

/// Siguiente pista en la reproducción continua (sin intervención del usuario) según el
/// modo. `One` repite la misma salvo en directo (no tiene fin); `All` da la vuelta.
pub(crate) fn follow(repeat: RepeatMode, live: bool, cur: u64, next: Option<u64>, first: Option<u64>) -> Option<u64> {
    match repeat {
        RepeatMode::One if !live => Some(cur),
        RepeatMode::All => next.or(first),
        _ => next,
    }
}

/// Número pseudoaleatorio en `0..n` (xorshift64*); suficiente para mezclar una cola.
fn xorshift(state: &mut u64, n: usize) -> usize {
    let mut x = *state;
    x ^= x >> 12;
    x ^= x << 25;
    x ^= x >> 27;
    *state = x;
    (x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as usize % n.max(1)
}

pub(crate) enum Msg {
    Cmd(Command),
    Prepared { epoch: u64, res: Result<Arc<TrackInner>, SourceError> },
    Segment { epoch: u64, idx: usize, res: Result<SegmentData, SourceError> },
}

/// Una pista preparada. `release` se llama exactamente una vez, al soltarse la última
/// referencia (el motor y las tareas de descarga en vuelo comparten el `Arc`).
pub(crate) struct TrackInner {
    source: Arc<dyn TrackSource>,
    rt: Handle,
    prepared: Option<PreparedTrack>,
    /// Pistas vivas (preparadas y aún sin `release` terminado); la cuenta baja al acabar.
    live: Live,
}

impl TrackInner {
    fn new(source: Arc<dyn TrackSource>, rt: Handle, prepared: PreparedTrack, live: Live) -> Self {
        live.fetch_add(1, Ordering::SeqCst);
        TrackInner { source, rt, prepared: Some(prepared), live }
    }
}

/// Baja la cuenta de pistas vivas al soltarse (también si la tarea se descarta).
struct LiveGuard(Live);

impl Drop for LiveGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Drop for TrackInner {
    fn drop(&mut self) {
        let live = self.live.clone();
        match self.prepared.take() {
            Some(p) => {
                let source = self.source.clone();
                // Si el runtime ya se apagó, la tarea se descarta sin ejecutarse: la
                // guarda baja la cuenta al soltarse, la tarea acabe o no.
                let guard = LiveGuard(live);
                self.rt.spawn(async move {
                    source.release(p).await;
                    drop(guard);
                });
            }
            None => {
                live.fetch_sub(1, Ordering::SeqCst);
            }
        }
    }
}

#[derive(Clone)]
struct Ctx {
    source: Arc<dyn TrackSource>,
    rt: Handle,
    tx: Sender<Msg>,
    backoff: Arc<[Duration]>,
    live: Live,
}

async fn retry<T, F, Fut>(backoff: &[Duration], mut f: F) -> Result<T, SourceError>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<T, SourceError>>,
{
    let mut tries = 0;
    loop {
        match f().await {
            Ok(v) => return Ok(v),
            Err(e) if e.is_retryable() && tries < backoff.len() => {
                tokio::time::sleep(backoff[tries]).await;
                tries += 1;
            }
            Err(e) => return Err(e),
        }
    }
}

/// Frames seguidos que pueden no decodificar en directo antes de dar la pista por fallida.
const MAX_BAD_FRAMES: u32 = 10;

fn frames_of(d: Duration, sample_rate: u32) -> u64 {
    (d.as_secs_f64() * f64::from(sample_rate)).round() as u64
}

/// Una pista en el pipeline de decodificación (la que suena o la precargada).
struct Slot {
    epoch: u64,
    qid: u64,
    id: TrackId,
    track: Option<Arc<TrackInner>>,
    err: Option<(ErrorKind, String)>,
    start_at: Duration,
    /// Frames de salida del punto de arranque (seek) en la pista.
    start_frames: u64,
    /// `true` cuando ya se registró su cambio de pista (o no hay que registrarlo).
    announced: bool,
    /// Título ICY visto antes de que se registre el cambio de pista: se emite tras `TrackChanged`.
    held_title: Option<String>,
    /// Frames seguidos que no decodificaron (solo en directo).
    bad_run: u32,
    decoder: Option<AudioDecoder>,
    trimmer: Option<Trimmer>,
    valid_left: Option<u64>,
    discard: u64,
    nseg: usize,
    next_req: usize,
    next_consume: usize,
    /// Solo se piden segmentos con índice menor que `limit` (la precarga pide uno).
    limit: usize,
    ready: BTreeMap<usize, Result<SegmentData, SourceError>>,
    frames: VecDeque<Vec<u8>>,
    sr: u32,
    ch: u16,
    /// El arranque cae más allá del final: no hay nada que reproducir.
    exhausted: bool,
    /// Frame del medio (con priming) al que debe empezar la salida.
    target: u64,
    /// Timescale del medio, para convertir el `tfdt`.
    tscale: u32,
    /// Falta consumir el primer segmento: su `tfdt` ajusta `discard`.
    first_pending: bool,
    /// Pista en directo: `nseg` es ilimitado y no hay seek ni valid_left.
    live: bool,
}

impl Slot {
    fn new(epoch: u64, qid: u64, id: TrackId, start_at: Duration, limit: usize) -> Slot {
        Slot {
            epoch,
            qid,
            id,
            track: None,
            err: None,
            start_at,
            start_frames: 0,
            announced: false,
            held_title: None,
            bad_run: 0,
            decoder: None,
            trimmer: None,
            valid_left: None,
            discard: 0,
            nseg: 0,
            next_req: 0,
            next_consume: 0,
            limit,
            ready: BTreeMap::new(),
            frames: VecDeque::new(),
            sr: 0,
            ch: 0,
            exhausted: false,
            target: 0,
            tscale: 1,
            first_pending: false,
            live: false,
        }
    }

    /// Engancha la pista preparada y calcula desde qué segmento hay que decodificar.
    fn attach(&mut self, track: Arc<TrackInner>) {
        let Some(p) = track.prepared.as_ref() else {
            self.err = Some((ErrorKind::Unavailable, "pista ya liberada".into()));
            return;
        };
        let init = &p.init;
        self.sr = init.sample_rate;
        self.ch = init.channels;
        self.live = p.live;
        self.nseg = if p.live { usize::MAX } else { p.segment_durations.len() };
        if p.segment_durations.is_empty() || self.sr == 0 || self.ch == 0 {
            self.err = Some((ErrorKind::Format, "the track has no segments or its format is invalid".into()));
            return;
        }
        if p.live {
            // En directo no hay posición de arranque.
            self.start_at = Duration::ZERO;
        }
        if !self.start_at.is_zero() && self.start_at >= p.duration {
            self.exhausted = true;
            self.track = Some(track);
            return;
        }
        let decoder = match AudioDecoder::new(init.codec, &init.audio_specific_config, init.sample_rate, init.channels) {
            Ok(d) => d,
            Err(e) => {
                self.err = Some((ErrorKind::Format, e.to_string()));
                return;
            }
        };
        let (priming, valid) = trim_params(init);
        let t = frames_of(self.start_at, self.sr);
        let d = t + priming;
        let x = d.saturating_sub(PREROLL_FRAMES);
        let (mut s0, mut s0_start, mut acc) = (0usize, 0u64, 0u64);
        for (i, dur) in p.segment_durations.iter().enumerate().filter(|_| !p.live) {
            if acc > x {
                break;
            }
            s0 = i;
            s0_start = acc;
            acc += frames_of(*dur, self.sr);
        }
        self.start_frames = t;
        // Estimación con los EXTINF (redondeados); se corrige con el `tfdt` del primer segmento.
        self.discard = d.saturating_sub(s0_start);
        self.target = d;
        self.tscale = init.timescale.max(1);
        self.first_pending = !p.live;
        self.next_req = s0;
        self.next_consume = s0;
        let left = valid.filter(|_| !p.live).map(|v| v.saturating_sub(t));
        self.valid_left = left;
        self.trimmer = Some(Trimmer::new(0, left, self.ch));
        self.decoder = Some(decoder);
        self.track = Some(track);
    }

    /// Pide segmentos hasta tener uno decodificándose y uno de adelanto.
    fn request(&mut self, ctx: &Ctx) {
        let Some(track) = self.track.clone() else { return };
        while self.err.is_none()
            && !self.exhausted
            && self.next_req < self.nseg.min(self.limit)
            && self.next_req < self.next_consume + 2
        {
            let idx = self.next_req;
            self.next_req += 1;
            // `LiveSource` ya gestiona sus reconexiones: el motor no las multiplica.
            let backoff: Arc<[Duration]> = if self.live { Arc::from(Vec::new()) } else { ctx.backoff.clone() };
            let (epoch, tx, source) = (self.epoch, ctx.tx.clone(), ctx.source.clone());
            let track = track.clone();
            ctx.rt.spawn(async move {
                let t = &track;
                let s: &dyn TrackSource = &*source;
                let res = retry(&backoff, move || async move {
                    match t.prepared.as_ref() {
                        Some(p) => s.segment_timed(p, idx).await,
                        None => Err(SourceError::Unavailable("pista liberada".into())),
                    }
                })
                .await;
                let _ = tx.send(Msg::Segment { epoch, idx, res });
            });
        }
    }

}

struct Pending {
    boundary: u64,
    qid: u64,
    base: u64,
    track: Arc<TrackInner>,
    /// Título ICY que debe emitirse justo después del `TrackChanged` de esta pista.
    title: Option<String>,
}

enum Outcome {
    Progress,
    Wait,
    Done,
    Failed(ErrorKind, String),
    SinkError(String),
    /// El sink falló al escribir y `write_out` ya pausó y avisó.
    Handled,
}

pub(crate) struct Worker {
    rx: Receiver<Msg>,
    ctx: Ctx,
    events: Sender<Event>,
    sink: Box<dyn AudioSink>,
    cfg: EngineConfig,
    queue: Queue,
    /// Pista actual lógica (la que ve el usuario).
    cur: Option<u64>,
    cur_track: Option<(u64, Arc<TrackInner>)>,
    writer: Option<Slot>,
    preload: Option<Slot>,
    /// Última pista cuya escritura se inició; la siguiente se calcula a partir de ella.
    tail: Option<u64>,
    pending: VecDeque<Pending>,
    out: Vec<f32>,
    fmt: Option<(u32, u16)>,
    written: u64,
    pos_sink_start: u64,
    pos_seek_base: u64,
    pos_sr: u32,
    state: PlaybackState,
    shared: Shared,
    /// Último avance visto del sink mientras se drena el final de la cola.
    drain_mark: Option<(u64, Instant)>,
    paused: bool,
    draining: bool,
    fast_poll: bool,
    volume: f32,
    epoch: u64,
    next_pos: Instant,
    stop_index: usize,
    shuffle: bool,
    repeat: RepeatMode,
    rng: u64,
}

impl Worker {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        rx: Receiver<Msg>,
        tx: Sender<Msg>,
        events: Sender<Event>,
        source: Arc<dyn TrackSource>,
        sink: Box<dyn AudioSink>,
        rt: Handle,
        cfg: EngineConfig,
        shared: Shared,
        live: Live,
        stop: Arc<AtomicBool>,
    ) -> Worker {
        let mut sink = sink;
        sink.set_interrupt(stop);
        let rng = cfg.shuffle_seed.unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(1, |d| d.as_nanos() as u64)
        }) | 1;
        let backoff: Arc<[Duration]> = Arc::from(cfg.backoff.to_vec());
        Worker {
            rx,
            ctx: Ctx { source, rt, tx, backoff, live },
            events,
            sink,
            cfg,
            queue: Queue::default(),
            cur: None,
            cur_track: None,
            writer: None,
            preload: None,
            tail: None,
            pending: VecDeque::new(),
            out: Vec::new(),
            fmt: None,
            written: 0,
            pos_sink_start: 0,
            pos_seek_base: 0,
            pos_sr: 44100,
            state: PlaybackState::Stopped,
            shared,
            drain_mark: None,
            paused: false,
            draining: false,
            fast_poll: false,
            volume: 1.0,
            epoch: 0,
            next_pos: Instant::now(),
            stop_index: 0,
            shuffle: false,
            repeat: RepeatMode::Off,
            rng,
        }
    }

    pub(crate) fn run(mut self) {
        loop {
            while let Ok(m) = self.rx.try_recv() {
                if self.handle(m) {
                    return;
                }
            }
            if self.step() {
                continue;
            }
            match self.rx.recv_timeout(self.wait_timeout()) {
                Ok(m) => {
                    if self.handle(m) {
                        return;
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    fn wait_timeout(&self) -> Duration {
        let mut t = self.cfg.position_interval.max(Duration::from_millis(50));
        if self.state == PlaybackState::Playing {
            t = t.min(self.next_pos.saturating_duration_since(Instant::now()));
        }
        if self.fast_poll || !self.pending.is_empty() || self.draining {
            t = t.min(FAST_POLL);
        }
        t
    }

    fn emit(&self, e: Event) {
        let _ = self.events.send(e);
    }

    fn emit_error(&self, kind: ErrorKind, id: Option<TrackId>, message: String) {
        self.emit(Event::Error(EngineError { kind, id, message }));
    }

    fn snap(&self, f: impl FnOnce(&mut super::EngineSnapshot)) {
        let mut g = self.shared.lock().unwrap_or_else(|p| p.into_inner());
        f(&mut g.snap);
    }

    /// Publica la base de la posición; si suena, el lector la extrapola desde ahora.
    fn publish_pos(&self, p: Duration) {
        let mut g = self.shared.lock().unwrap_or_else(|p| p.into_inner());
        g.snap.position = p;
        g.since = (self.state == PlaybackState::Playing).then(Instant::now);
    }

    /// Publica pista actual (índice, duración) y posición en el estado compartido.
    fn publish_cur(&self) {
        let index = self.cur.and_then(|q| self.queue.index_of(q));
        let live = match (&self.cur_track, self.cur) {
            (Some((q, t)), Some(c)) if *q == c => t.prepared.as_ref().is_some_and(|p| p.live),
            _ => false,
        };
        let duration = match (&self.cur_track, self.cur) {
            (Some((q, t)), Some(c)) if *q == c => t.prepared.as_ref().map_or(Duration::ZERO, |p| p.duration),
            _ => Duration::ZERO,
        };
        let position = self.position().unwrap_or(Duration::ZERO);
        let current_qid = self.cur.filter(|_| index.is_some());
        self.snap(|s| {
            s.index = index;
            s.current_qid = current_qid;
            s.duration = duration;
            s.live = live;
        });
        self.publish_pos(position);
    }

    fn queue_changed(&self) {
        let ids = self.queue.ids();
        let qids = self.queue.qids();
        self.snap(|s| {
            s.queue = ids.clone();
            s.queue_qids = qids;
        });
        self.publish_cur();
        self.emit(Event::QueueChanged(ids));
    }

    fn set_state(&mut self, s: PlaybackState) {
        if self.state != s {
            self.state = s;
            let position = self.position().unwrap_or(Duration::ZERO);
            self.snap(|sn| sn.state = s);
            self.publish_pos(position);
            self.emit(Event::State(s));
        }
    }

    fn next_epoch(&mut self) -> u64 {
        self.epoch += 1;
        self.epoch
    }

    fn position(&self) -> Option<Duration> {
        let (q, _) = self.cur_track.as_ref()?;
        if Some(*q) != self.cur {
            return None;
        }
        let f = self.pos_seek_base + self.sink.played_frames().saturating_sub(self.pos_sink_start);
        Some(Duration::from_secs_f64(f as f64 / f64::from(self.pos_sr.max(1))))
    }

    // ---------------------------------------------------------------- mensajes

    /// Devuelve `true` si hay que apagar el motor.
    fn handle(&mut self, m: Msg) -> bool {
        match m {
            Msg::Cmd(Command::Shutdown) => {
                self.teardown();
                return true;
            }
            Msg::Cmd(c) => self.command(c),
            Msg::Prepared { epoch, res } => {
                let ctx = self.ctx.clone();
                if let Some(slot) = self.slot_mut(epoch) {
                    match res {
                        Ok(track) => {
                            slot.attach(track);
                            slot.request(&ctx);
                        }
                        Err(e) => slot.err = Some((ErrorKind::from(&e), e.to_string())),
                    }
                }
                // Si no hay slot (obsoleto), `res` se suelta aquí y se libera la pista.
            }
            Msg::Segment { epoch, idx, res } => {
                let ctx = self.ctx.clone();
                if let Some(slot) = self.slot_mut(epoch) {
                    slot.ready.insert(idx, res);
                    slot.request(&ctx);
                }
            }
        }
        false
    }

    fn slot_mut(&mut self, epoch: u64) -> Option<&mut Slot> {
        if let Some(w) = self.writer.as_mut().filter(|s| s.epoch == epoch) {
            return Some(w);
        }
        self.preload.as_mut().filter(|s| s.epoch == epoch)
    }

    // ---------------------------------------------------------------- comandos

    fn load(&mut self, queue: Vec<TrackId>, start: usize, position: Duration) {
        self.teardown();
        self.queue.set(queue);
        let mut i = start.min(self.queue.len().saturating_sub(1));
        if self.shuffle {
            // La pista de `start` queda la primera y el resto se mezcla.
            self.queue.begin_shuffle();
            self.queue.move_item(i, 0);
            i = 0;
            self.shuffle_queue_from(1);
        }
        self.queue_changed();
        if self.queue.len() == 0 {
            self.set_state(PlaybackState::Stopped);
            return;
        }
        self.unpause();
        if let Some(q) = self.queue.qid_at(i) {
            self.start_new_at(q, position);
        }
    }

    fn command(&mut self, c: Command) {
        match c {
            Command::Load { queue, start } => self.load(queue, start, Duration::ZERO),
            Command::LoadAt { queue, start, position } => self.load(queue, start, position),
            Command::Play => {
                if self.paused {
                    self.unpause();
                    if let Some(q) = self.cur.filter(|_| self.cur_is_live()) {
                        // Directo: reanudar sería oír lo viejo; se recarga la pista.
                        self.start_new(q);
                    } else {
                        self.set_state(PlaybackState::Buffering);
                    }
                } else if self.cur.is_none() && self.queue.len() > 0 {
                    let i = self.stop_index.min(self.queue.len() - 1);
                    if let Some(q) = self.queue.qid_at(i) {
                        self.start_new(q);
                    }
                }
            }
            Command::Pause => self.pause(),
            Command::TogglePause => {
                if self.paused {
                    self.command(Command::Play);
                } else {
                    self.pause();
                }
            }
            Command::Next => self.next(),
            Command::Previous => self.previous(),
            Command::Seek(d) => self.seek(d),
            Command::SetVolume(v) => {
                self.volume = if v.is_finite() { v.clamp(0.0, 1.0) } else { self.volume };
                self.sink.set_volume(self.volume);
                let v = self.volume;
                self.snap(|s| s.volume = v);
                self.emit(Event::Volume(v));
            }
            Command::SetShuffle(on) => self.set_shuffle(on),
            Command::SetRepeat(r) => {
                self.repeat = r;
                self.snap(|s| s.repeat = r);
                self.emit(Event::Repeat(r));
                // La precarga y lo ya encolado deben seguir el modo nuevo.
                self.revalidate();
            }
            Command::Enqueue(ids) => {
                self.queue.enqueue(ids);
                self.queue_edited();
            }
            Command::PlayNext(id) => {
                let at = self.cur.and_then(|q| self.queue.index_of(q)).map_or(0, |i| i + 1);
                self.queue.insert_at(at, id);
                self.queue_edited();
            }
            Command::PlayNextMany(ids) => {
                if ids.is_empty() {
                    return;
                }
                if self.cur.is_none() {
                    return self.command(Command::Load { queue: ids, start: 0 });
                }
                let at = self.cur.and_then(|q| self.queue.index_of(q)).map_or(0, |i| i + 1);
                self.queue.insert_many_at(at, ids);
                self.queue_edited();
            }
            Command::Remove(i) => {
                let Some(qid) = self.queue.qid_at(i) else { return };
                self.queue.remove(i);
                self.queue_changed();
                if Some(qid) == self.cur {
                    match self.queue.qid_at(i).or_else(|| self.wrap_start()) {
                        Some(q) => self.start_new(q),
                        None => self.end_of_queue(),
                    }
                } else {
                    self.revalidate();
                }
            }
            Command::Move { from, to } => {
                if self.queue.move_item(from, to) {
                    self.queue_edited();
                }
            }
            Command::Stop => {
                self.stop_index = self.cur.and_then(|q| self.queue.index_of(q)).unwrap_or(0);
                self.teardown();
                self.unpause();
                self.set_state(PlaybackState::Stopped);
            }
            Command::Shutdown => {}
        }
    }

    fn shuffle_queue_from(&mut self, start: usize) {
        let mut st = self.rng;
        self.queue.shuffle_from(start, &mut |n| xorshift(&mut st, n));
        self.rng = st;
    }

    fn set_shuffle(&mut self, on: bool) {
        if on != self.shuffle {
            self.shuffle = on;
            if on {
                // Lo anterior y la cadena ya encolada (gapless) quedan; se mezcla lo que sigue.
                let at = self
                    .tail
                    .or(self.cur)
                    .and_then(|q| self.queue.index_of(q))
                    .map_or(0, |i| i + 1);
                self.shuffle_queue_from(at);
            } else {
                self.queue.unshuffle();
            }
            self.snap(|s| s.shuffle = on);
            // Primero la cola (y su foto), así quien reciba `Shuffle` ya ve el orden nuevo.
            self.queue_edited();
            self.emit(Event::Shuffle(on));
        } else {
            self.emit(Event::Shuffle(on));
        }
    }

    /// Vuelta a empezar al llegar al final con repetir activo: con aleatorio se vuelve a
    /// mezclar toda la cola. `None` si no hay nada que repetir.
    fn wrap_start(&mut self) -> Option<u64> {
        if self.repeat == RepeatMode::Off || self.queue.len() == 0 {
            return None;
        }
        if self.shuffle && self.queue.len() > 1 {
            self.shuffle_queue_from(0);
            self.queue_changed();
        }
        self.queue.first_qid()
    }

    /// Qué pista del pipeline es en directo (conocida solo si ya se preparó).
    fn is_live(&self, qid: u64) -> bool {
        let prep = |t: &Arc<TrackInner>| t.prepared.as_ref().is_some_and(|p| p.live);
        self.cur_track.as_ref().is_some_and(|(q, t)| *q == qid && prep(t))
            || self.writer.as_ref().is_some_and(|w| w.qid == qid && w.live)
            || self.preload.as_ref().is_some_and(|w| w.qid == qid && w.live)
    }

    /// Pista que sigue a `qid` en la reproducción continua según el modo (sin tocar nada).
    fn peek_next(&self, qid: u64) -> Option<u64> {
        follow(self.repeat, self.is_live(qid), qid, self.queue.next_after(qid), self.queue.first_qid())
    }

    /// Como `peek_next`, pero al dar la vuelta con aleatorio reordena la cola: la cadena
    /// ya encolada pasa al frente y lo demás se mezcla detrás.
    fn advance(&mut self, qid: u64) -> Option<u64> {
        if self.repeat == RepeatMode::All
            && self.shuffle
            && self.queue.len() > 1
            && self.queue.next_after(qid).is_none()
            && self.queue.index_of(qid).is_some()
        {
            let anchor = self.cur.filter(|c| self.queue.index_of(*c).is_some()).unwrap_or(qid);
            let mut st = self.rng;
            self.queue.reshuffle_wrap(anchor, &mut |n| xorshift(&mut st, n));
            self.rng = st;
            self.queue_changed();
        }
        self.peek_next(qid)
    }

    /// `w` es la pista que suena (o la que va a empezar), no una continuación suya: con
    /// repetir-una la continuación tiene el mismo `qid` pero otra pista preparada.
    fn writer_is_current(&self, w: &Slot) -> bool {
        Some(w.qid) == self.cur
            && match (&self.cur_track, &w.track) {
                (Some((_, ct)), Some(wt)) => Arc::ptr_eq(ct, wt),
                (Some(_), None) => w.announced,
                _ => true,
            }
    }

    /// El escritor es una pista de continuación (aún no sonando): otra pista, o la misma
    /// repetida.
    fn writer_is_link(&self) -> bool {
        self.writer
            .as_ref()
            .is_some_and(|w| Some(w.qid) != self.cur || (!w.announced && self.cur_track.is_some()))
    }

    fn cur_is_live(&self) -> bool {
        self.cur_track
            .as_ref()
            .filter(|(q, _)| Some(*q) == self.cur)
            .and_then(|(_, t)| t.prepared.as_ref())
            .is_some_and(|p| p.live)
    }

    fn queue_edited(&mut self) {
        self.queue_changed();
        self.revalidate();
    }

    fn pause(&mut self) {
        if self.cur.is_some() && !self.paused {
            self.paused = true;
            self.sink.pause();
            self.set_state(PlaybackState::Paused);
        }
    }

    fn unpause(&mut self) {
        self.drain_mark = None;
        if self.paused {
            self.paused = false;
            self.sink.resume();
        }
    }

    fn next(&mut self) {
        let Some(i) = self.cur.and_then(|q| self.queue.index_of(q)) else { return };
        let cur = self.queue.qid_at(i);
        let next = self.queue.qid_at(i + 1).or_else(|| {
            // Al final con repetir activo, «Siguiente» da la vuelta.
            let cur = cur?;
            if self.repeat != RepeatMode::Off && self.shuffle && self.queue.len() > 1 {
                let mut st = self.rng;
                self.queue.reshuffle_wrap(cur, &mut |n| xorshift(&mut st, n));
                self.rng = st;
                self.queue_changed();
                return self.queue.next_after(cur);
            }
            self.wrap_start()
        });
        match next {
            Some(q) => {
                self.unpause();
                self.start_new(q);
            }
            None => self.end_of_queue(),
        }
    }

    fn previous(&mut self) {
        let Some(i) = self.cur.and_then(|q| self.queue.index_of(q)) else { return };
        let pos = self.position().unwrap_or(Duration::ZERO);
        if (pos > PREVIOUS_RESTART && !self.cur_is_live()) || i == 0 {
            self.seek(Duration::ZERO);
        } else if let Some(q) = self.queue.qid_at(i - 1) {
            self.unpause();
            self.start_new(q);
        }
    }

    fn seek(&mut self, d: Duration) {
        self.seek_inner(d, true);
    }

    /// Reinicia la salida en `d` dentro de la pista actual. `announce`: emitir `Seeked`.
    fn seek_inner(&mut self, d: Duration, announce: bool) {
        if std::env::var_os("ATEMUSIC_DEBUG_SEEK").is_some_and(|v| v == "1") {
            let dur = self.cur_track.as_ref().and_then(|(_, t)| t.prepared.as_ref()).map(|p| p.duration);
            eprintln!("[seek] engine seek d={d:?} cur={:?} prepared_duration={dur:?}", self.cur);
        }
        let Some(cur) = self.cur else { return };
        if self.cur_is_live() {
            return;
        }
        let track = match &self.cur_track {
            Some((q, t)) if *q == cur => Some(t.clone()),
            _ => self.writer.as_ref().filter(|w| w.qid == cur).and_then(|w| w.track.clone()),
        };
        let Some(track) = track else {
            // Todavía preparándose: el arranque se aplica al engancharse la pista.
            if let Some(w) = self.writer.as_mut().filter(|w| w.qid == cur) {
                w.start_at = d;
            }
            return;
        };
        let Some(p) = track.prepared.as_ref() else { return };
        if d >= p.duration {
            self.next();
            return;
        }
        let sr = p.init.sample_rate;
        let Some(id) = self.queue.id_of(cur) else { return };
        self.reset_output();
        let epoch = self.next_epoch();
        let mut slot = Slot::new(epoch, cur, id, d, usize::MAX);
        slot.announced = true;
        slot.attach(track.clone());
        slot.request(&self.ctx);
        self.writer = Some(slot);
        self.tail = Some(cur);
        self.cur_track = Some((cur, track));
        self.pos_sink_start = 0;
        self.pos_seek_base = frames_of(d, sr);
        self.pos_sr = sr;
        self.publish_cur();
        self.emit(Event::Position(d));
        if announce {
            self.emit(Event::Seeked(d));
        }
        if !self.paused {
            self.set_state(PlaybackState::Buffering);
        }
    }

    // ---------------------------------------------------------------- pipeline

    /// Descarta lo pendiente de la salida (con `flush`) y el escritor actual.
    fn reset_output(&mut self) {
        if self.fmt.is_some() {
            self.sink.flush();
        }
        self.written = 0;
        self.pending.clear();
        self.out.clear();
        self.draining = false;
        self.drain_mark = None;
        self.writer = None;
    }

    /// Libera todo (escritor, precarga, pista actual) y deja el motor sin pista.
    fn teardown(&mut self) {
        self.reset_output();
        self.preload = None;
        self.cur_track = None;
        self.cur = None;
        self.tail = None;
        self.publish_cur();
    }

    fn new_slot(&mut self, qid: u64, limit: usize, start_at: Duration) -> Option<Slot> {
        let id = self.queue.id_of(qid)?;
        let epoch = self.next_epoch();
        let ctx = self.ctx.clone();
        let (tx, source, rt, backoff, tid, live) =
            (ctx.tx.clone(), ctx.source.clone(), ctx.rt.clone(), ctx.backoff.clone(), id.clone(), ctx.live.clone());
        ctx.rt.spawn(async move {
            let s: &dyn TrackSource = &*source;
            let idr = &tid;
            let res = retry(&backoff, move || s.prepare(idr)).await.map(|p| {
                Arc::new(TrackInner::new(source.clone(), rt, p, live))
            });
            let _ = tx.send(Msg::Prepared { epoch, res });
        });
        Some(Slot::new(epoch, qid, id, start_at, limit))
    }

    /// Empieza una pista desde el principio, descartando lo que sonaba.
    fn start_new(&mut self, qid: u64) {
        self.start_new_at(qid, Duration::ZERO);
    }

    /// Arranca `qid` en `position` (el mismo `start_at` del `Slot` que usa el seek).
    fn start_new_at(&mut self, qid: u64, position: Duration) {
        // Si la pista ya estaba preparada (escritor, en la ventana gapless o actual),
        // se reaprovecha en vez de volver a prepararla.
        let reuse = self
            .writer
            .as_ref()
            .filter(|w| w.qid == qid)
            .and_then(|w| w.track.clone())
            .or_else(|| self.pending.iter().find(|p| p.qid == qid).map(|p| p.track.clone()))
            .or_else(|| self.cur_track.as_ref().filter(|(q, _)| *q == qid).map(|(_, t)| t.clone()))
            // Un directo no se reaprovecha: hay que reconectar para oír lo actual.
            .filter(|t| !t.prepared.as_ref().is_some_and(|p| p.live));
        self.reset_output();
        self.cur_track = None;
        self.cur = Some(qid);
        self.tail = Some(qid);
        let slot = match self.preload.take() {
            Some(mut s) if s.qid == qid => {
                s.limit = usize::MAX;
                s.request(&self.ctx);
                Some(s)
            }
            _ => match (reuse, self.queue.id_of(qid)) {
                (Some(track), Some(id)) => {
                    let epoch = self.next_epoch();
                    let mut s = Slot::new(epoch, qid, id, position, usize::MAX);
                    s.attach(track);
                    s.request(&self.ctx);
                    Some(s)
                }
                _ => self.new_slot(qid, usize::MAX, position),
            },
        };
        self.writer = slot;
        self.publish_cur();
        if !self.paused {
            self.set_state(PlaybackState::Buffering);
        }
    }

    fn end_of_queue(&mut self) {
        self.teardown();
        self.unpause();
        self.stop_index = 0;
        self.set_state(PlaybackState::Stopped);
        self.emit(Event::EndOfQueue);
    }

    /// `true` si lo que ya está en la salida (pistas pendientes y escritor) sigue la
    /// cola tras la pista actual, eslabón a eslabón.
    fn gapless_chain_ok(&self, cur: u64) -> bool {
        let mut prev = cur;
        for p in &self.pending {
            if self.peek_next(prev) != Some(p.qid) {
                return false;
            }
            prev = p.qid;
        }
        match &self.writer {
            Some(w) if w.qid != prev || (!w.announced && self.cur_track.is_some()) => {
                self.peek_next(prev) == Some(w.qid)
            }
            _ => true,
        }
    }

    /// Reinicia la salida en la posición actual de la pista que suena (descarta lo que
    /// ya se había encolado de las pistas siguientes).
    fn rebuild_from_current(&mut self) {
        let Some(cur) = self.cur else { return };
        match self.position() {
            Some(_) if self.cur_is_live() => self.start_new(cur),
            Some(p) => self.seek_inner(p, false),
            None => self.start_new(cur),
        }
    }

    /// Tras editar la cola, descarta lo que ya no es coherente.
    fn revalidate(&mut self) {
        self.process_pending();
        if let Some(cur) = self.cur.filter(|c| self.queue.index_of(*c).is_some()) {
            if !self.gapless_chain_ok(cur) {
                if self.pending.is_empty() {
                    // Aún no hay audio de las siguientes en la salida: basta soltar al escritor.
                    if self.writer_is_link() {
                        self.writer = None;
                        self.out.clear();
                        self.draining = false;
                        self.tail = Some(cur);
                    }
                } else {
                    self.rebuild_from_current();
                    return;
                }
            }
        }
        if self.tail.is_some_and(|t| self.queue.index_of(t).is_none()) {
            self.tail = self.cur;
        }
        let expect = self.tail.and_then(|t| self.peek_next(t));
        if self.preload.as_ref().is_some_and(|p| Some(p.qid) != expect) {
            self.preload = None;
        }
        if self.writer.as_ref().is_some_and(|w| self.queue.index_of(w.qid).is_none()) {
            self.writer = None;
            self.out.clear();
        }
        let queue = &self.queue;
        self.pending.retain(|p| queue.index_of(p.qid).is_some());
    }

    // ---------------------------------------------------------------- bucle

    /// Hace un trozo de trabajo; `true` si progresó (hay que volver a iterar sin esperar).
    fn step(&mut self) -> bool {
        self.fast_poll = false;
        self.process_pending();
        self.tick_position();
        if self.paused || (self.cur.is_none() && self.writer.is_none()) {
            return false;
        }
        self.maybe_preload();
        self.produce()
    }

    fn process_pending(&mut self) {
        let played = self.sink.played_frames();
        while self.pending.front().is_some_and(|p| p.boundary <= played) {
            let Some(p) = self.pending.pop_front() else { break };
            let (Some(index), Some(id)) = (self.queue.index_of(p.qid), self.queue.id_of(p.qid))
            else {
                continue;
            };
            let Some(info) = p.track.prepared.as_ref().map(|t| (t.duration, t.init.sample_rate, t.live))
            else {
                continue;
            };
            self.cur = Some(p.qid);
            self.pos_sink_start = p.boundary;
            self.pos_seek_base = p.base;
            self.pos_sr = info.1;
            self.cur_track = Some((p.qid, p.track));
            self.next_pos = Instant::now() + self.cfg.position_interval;
            self.publish_cur();
            self.emit(Event::TrackChanged { index, id: id.clone(), duration: info.0, live: info.2 });
            if let Some(title) = p.title {
                self.emit(Event::StreamTitle { id, title });
            }
        }
    }

    fn tick_position(&mut self) {
        if self.state == PlaybackState::Playing && Instant::now() >= self.next_pos {
            self.next_pos = Instant::now() + self.cfg.position_interval;
            if let Some(p) = self.position() {
                self.publish_pos(p);
                self.emit(Event::Position(p));
            }
        }
    }

    fn maybe_preload(&mut self) {
        if self.preload.is_some() {
            return;
        }
        let Some(w) = self.writer.as_ref() else { return };
        if !self.writer_is_current(w) {
            return;
        }
        let Some(p) = w.track.as_ref().and_then(|t| t.prepared.as_ref()) else {
            return;
        };
        if p.live {
            return;
        }
        let (dur, wq) = (p.duration, w.qid);
        let pos = self.position().unwrap_or(Duration::ZERO);
        if dur.saturating_sub(pos) > self.cfg.prefetch_lead {
            return;
        }
        let Some(next) = self.advance(wq) else { return };
        self.preload = self.new_slot(next, 1, Duration::ZERO);
    }

    fn start_next_writer(&mut self) -> bool {
        let tail = self.tail;
        let Some(next) = tail.and_then(|t| self.advance(t)) else {
            self.draining = true;
            return false;
        };
        self.draining = false;
        let slot = match self.preload.take() {
            Some(mut s) if s.qid == next => {
                s.limit = usize::MAX;
                s.request(&self.ctx);
                Some(s)
            }
            _ => self.new_slot(next, usize::MAX, Duration::ZERO),
        };
        self.tail = Some(next);
        self.writer = slot;
        true
    }

    fn produce(&mut self) -> bool {
        if !self.out.is_empty() {
            return self.write_out();
        }
        if self.writer.is_none() && !self.start_next_writer() {
            return self.finish_if_drained();
        }
        let Some(mut w) = self.writer.take() else { return false };
        let outcome = self.produce_slot(&mut w);
        match outcome {
            Outcome::Progress => {
                self.writer = Some(w);
                true
            }
            Outcome::Wait => {
                self.writer = Some(w);
                false
            }
            Outcome::Done => true,
            Outcome::Failed(kind, message) => {
                self.emit_error(kind, Some(w.id.clone()), message);
                true
            }
            Outcome::SinkError(message) => {
                self.writer = Some(w);
                self.sink_failed(message);
                false
            }
            Outcome::Handled => {
                self.writer = Some(w);
                false
            }
        }
    }

    fn finish_if_drained(&mut self) -> bool {
        if self.draining {
            let played = self.sink.played_frames();
            if played >= self.written {
                self.end_of_queue();
                return true;
            }
            // Si la salida deja de consumir con audio pendiente, no se espera para siempre.
            let now = Instant::now();
            match self.drain_mark {
                Some((p, t)) if p == played => {
                    if now.duration_since(t) >= self.cfg.stall_timeout {
                        self.drain_mark = None;
                        self.sink_failed(OutputError::Stalled.to_string());
                        return false;
                    }
                }
                _ => self.drain_mark = Some((played, now)),
            }
        }
        self.fast_poll = true;
        false
    }

    fn sink_failed(&mut self, message: String) {
        self.sink.pause();
        self.paused = true;
        let id = self.cur.and_then(|q| self.queue.id_of(q));
        self.emit_error(ErrorKind::Output, id, message);
        self.set_state(PlaybackState::Paused);
    }

    /// Escribe `self.out` al sink. `true` si se escribió.
    fn write_out(&mut self) -> bool {
        let ch = usize::from(self.fmt.map_or(1, |f| f.1).max(1));
        match self.sink.write(&self.out) {
            Ok(()) => {
                self.written += (self.out.len() / ch) as u64;
                self.out.clear();
                if !self.paused {
                    self.set_state(PlaybackState::Playing);
                }
                true
            }
            Err(e) if matches!(e.error, OutputError::Interrupted) => {
                // Apagado en curso: sin error ni cambio de estado.
                let n = e.written_frames.min(self.out.len() / ch);
                self.written += n as u64;
                self.out.drain(..n * ch);
                false
            }
            Err(e) => {
                // Lo que sí se encoló antes del fallo no se repite al reanudar.
                let n = e.written_frames.min(self.out.len() / ch);
                self.written += n as u64;
                self.out.drain(..n * ch);
                self.sink_failed(e.to_string());
                false
            }
        }
    }

    fn produce_slot(&mut self, w: &mut Slot) -> Outcome {
        if let Some((kind, e)) = w.err.take() {
            return Outcome::Failed(kind, e);
        }
        let Some(track) = w.track.clone() else {
            self.set_state(PlaybackState::Buffering);
            return Outcome::Wait;
        };
        if w.exhausted || w.valid_left == Some(0) {
            return Outcome::Done;
        }
        let fmt = (w.sr, w.ch);
        if self.fmt != Some(fmt) {
            if self.fmt.is_some() {
                // Cambio de formato: se deja sonar lo pendiente antes de reconfigurar.
                if self.sink.played_frames() < self.written {
                    self.fast_poll = true;
                    return Outcome::Wait;
                }
                self.process_pending();
                self.sink.flush();
                self.written = 0;
            }
            if let Err(e) = self.sink.configure(fmt.0, fmt.1) {
                return Outcome::SinkError(e.to_string());
            }
            self.sink.set_volume(self.volume);
            self.fmt = Some(fmt);
        }
        let ch = usize::from(w.ch);
        loop {
            if w.frames.is_empty() {
                if w.next_consume >= w.nseg {
                    return Outcome::Done;
                }
                match w.ready.remove(&w.next_consume) {
                    Some(Ok(seg)) => {
                        if std::mem::take(&mut w.first_pending) {
                            if let Some(t) = seg.start_time {
                                // El `tfdt` da el inicio real del segmento (los EXTINF van
                                // redondeados): el descarte se mide desde ahí.
                                let tf = (u128::from(t) * u128::from(w.sr) / u128::from(w.tscale)) as u64;
                                w.discard = w.target.saturating_sub(tf);
                            }
                        }
                        if let Some(title) = seg.title {
                            if !w.announced {
                                w.held_title = Some(title);
                            } else if let Some(p) = self.pending.iter_mut().find(|p| p.qid == w.qid) {
                                p.title = Some(title);
                            } else {
                                self.emit(Event::StreamTitle { id: w.id.clone(), title });
                            }
                        }
                        w.frames = seg.frames.into();
                        w.next_consume += 1;
                        w.request(&self.ctx);
                    }
                    Some(Err(e)) => return Outcome::Failed(ErrorKind::from(&e), e.to_string()),
                    None => {
                        self.set_state(PlaybackState::Buffering);
                        return Outcome::Wait;
                    }
                }
                continue;
            }
            let (Some(frame), Some(dec), Some(trim)) =
                (w.frames.pop_front(), w.decoder.as_mut(), w.trimmer.as_mut())
            else {
                return Outcome::Failed(ErrorKind::Format, "invalid decoding state".into());
            };
            let pcm = match dec.decode(&frame) {
                Ok(p) => {
                    w.bad_run = 0;
                    p
                }
                // En directo un frame corrupto aislado se salta (como hace `Mp3Decoder`).
                Err(_) if w.live && w.bad_run < MAX_BAD_FRAMES => {
                    w.bad_run += 1;
                    continue;
                }
                Err(e) => return Outcome::Failed(ErrorKind::Format, e.to_string()),
            };
            let n = (pcm.len() / ch) as u64;
            let skip = w.discard.min(n);
            w.discard -= skip;
            let rest = pcm.get(skip as usize * ch..).unwrap_or(&[]);
            let trimmed = trim.push(rest);
            if trimmed.is_empty() {
                if w.valid_left == Some(0) {
                    return Outcome::Done;
                }
                continue;
            }
            if let Some(l) = w.valid_left.as_mut() {
                *l = l.saturating_sub((trimmed.len() / ch) as u64);
            }
            self.out = trimmed.to_vec();
            break;
        }
        if !w.announced {
            w.announced = true;
            self.pending.push_back(Pending {
                boundary: self.written,
                qid: w.qid,
                base: w.start_frames,
                track,
                title: w.held_title.take(),
            });
        }
        if self.write_out() {
            Outcome::Progress
        } else {
            Outcome::Handled
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use RepeatMode::*;

    #[test]
    fn follow_by_mode() {
        // (modo, en directo, siguiente en cola, primera) → siguiente continuo
        assert_eq!(follow(Off, false, 1, Some(2), Some(1)), Some(2));
        assert_eq!(follow(Off, false, 2, None, Some(1)), None);
        assert_eq!(follow(All, false, 2, None, Some(1)), Some(1));
        assert_eq!(follow(All, false, 1, Some(2), Some(1)), Some(2));
        assert_eq!(follow(One, false, 1, Some(2), Some(1)), Some(1));
        // Un directo no tiene fin que repetir.
        assert_eq!(follow(One, true, 1, Some(2), Some(1)), Some(2));
        assert_eq!(follow(One, true, 2, None, Some(1)), None);
    }

    #[test]
    fn xorshift_stays_in_range() {
        let mut st = 7;
        for n in 1..50 {
            assert!(xorshift(&mut st, n) < n);
        }
    }
}
