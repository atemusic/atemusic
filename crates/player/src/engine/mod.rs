//! Motor de reproducción: cola, pausa, seek, volumen, gapless y precarga.
//!
//! Un hilo propio gestiona el estado y escribe al sink; las descargas y la preparación
//! de pistas van en el runtime tokio recibido. La API es `Command` hacia dentro y
//! `Event` hacia fuera.

mod queue;
mod worker;

use crate::sink::AudioSink;
use crate::source::{TrackId, TrackSource};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Modo de repetición: nada, toda la cola o la pista actual.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// Sustituye la cola y empieza a reproducir en `start`.
    Load { queue: Vec<TrackId>, start: usize },
    /// Como `Load`, pero la primera pista arranca en `position` (sin emitir `Seeked`).
    LoadAt { queue: Vec<TrackId>, start: usize, position: Duration },
    Play,
    Pause,
    TogglePause,
    Next,
    Previous,
    Seek(Duration),
    SetVolume(f32),
    /// Activa o desactiva el aleatorio: la pista actual sigue y el resto de la cola se
    /// reordena al azar; al desactivarlo vuelve el orden original.
    SetShuffle(bool),
    SetRepeat(RepeatMode),
    Enqueue(Vec<TrackId>),
    PlayNext(TrackId),
    /// Inserta en bloque, en orden, tras la pista actual (un solo `QueueChanged`). Sin pista
    /// actual, equivale a `Load { queue, start: 0 }`.
    PlayNextMany(Vec<TrackId>),
    Remove(usize),
    Move { from: usize, to: usize },
    Stop,
    Shutdown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackState {
    Stopped,
    Buffering,
    Playing,
    Paused,
}

/// Clase de un error del motor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    Auth,
    Network,
    Drm,
    Output,
    Format,
    Unavailable,
}

/// Error del motor: de qué tipo, en qué pista (si se sabe) y el mensaje.
#[derive(Debug, Clone, PartialEq)]
pub struct EngineError {
    pub kind: ErrorKind,
    pub id: Option<TrackId>,
    pub message: String,
}

impl EngineError {
    pub fn new(kind: ErrorKind, id: Option<TrackId>, message: impl Into<String>) -> Self {
        EngineError { kind, id, message: message.into() }
    }
}

impl From<&crate::source::SourceError> for ErrorKind {
    fn from(e: &crate::source::SourceError) -> Self {
        use crate::source::SourceError as S;
        match e {
            S::Network(_) => ErrorKind::Network,
            S::Auth(_) => ErrorKind::Auth,
            S::Drm(_) => ErrorKind::Drm,
            S::Format(_) => ErrorKind::Format,
            S::Unavailable(_) => ErrorKind::Unavailable,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    TrackChanged { index: usize, id: TrackId, duration: Duration, live: bool },
    /// Cambió el título del stream de una pista en directo (al sonar el segmento que lo trae).
    StreamTitle { id: TrackId, title: String },
    Position(Duration),
    State(PlaybackState),
    QueueChanged(Vec<TrackId>),
    Error(EngineError),
    EndOfQueue,
    /// El motor aplicó un seek (a la posición indicada) de la pista actual.
    Seeked(Duration),
    /// El volumen cambió (ya acotado a 0.0..=1.0).
    Volume(f32),
    /// Estado del aleatorio (se emite en cada `SetShuffle`, aunque no cambie).
    Shuffle(bool),
    /// Modo de repetición (se emite en cada `SetRepeat`, aunque no cambie).
    Repeat(RepeatMode),
}

/// Foto del estado del motor, para consultarla sin esperar eventos.
#[derive(Debug, Clone, PartialEq)]
pub struct EngineSnapshot {
    pub state: PlaybackState,
    /// Índice en `queue` de la pista actual (la que ve el usuario).
    pub index: Option<usize>,
    pub queue: Vec<TrackId>,
    /// Id estable de cada entrada de `queue` (paralelo a ella).
    pub queue_qids: Vec<u64>,
    /// Id estable de la entrada actual (la de `index`).
    pub current_qid: Option<u64>,
    /// Posición en la pista actual. En `EngineHandle::snapshot()` se calcula al leer.
    pub position: Duration,
    pub duration: Duration,
    /// La pista actual es en directo (sin duración ni seek).
    pub live: bool,
    pub volume: f32,
    pub shuffle: bool,
    pub repeat: RepeatMode,
}

impl Default for EngineSnapshot {
    fn default() -> Self {
        EngineSnapshot {
            state: PlaybackState::Stopped,
            index: None,
            queue: Vec::new(),
            queue_qids: Vec::new(),
            current_qid: None,
            position: Duration::ZERO,
            duration: Duration::ZERO,
            live: false,
            volume: 1.0,
            shuffle: false,
            repeat: RepeatMode::Off,
        }
    }
}

/// Estado compartido que el motor actualiza; los lectores solo copian.
pub(crate) type Shared = Arc<Mutex<SharedState>>;

/// `snap.position` es la base medida por el motor; si `since` es `Some`, la posición
/// real es la base más el tiempo transcurrido desde ese instante (solo en `Playing`).
#[derive(Default)]
pub(crate) struct SharedState {
    pub snap: EngineSnapshot,
    pub since: Option<Instant>,
}

/// Cuenta de pistas preparadas aún sin `release` terminado.
pub(crate) type Live = Arc<AtomicUsize>;

/// Valores ajustables (los de `Default` son los fijados por el diseño).
#[derive(Debug, Clone)]
pub struct EngineConfig {
    /// Esperas antes de cada reintento de red (3 reintentos).
    pub backoff: [Duration; 3],
    /// Se precarga la siguiente pista cuando faltan como mucho este tiempo.
    pub prefetch_lead: Duration,
    /// Cadencia de los eventos `Position`.
    pub position_interval: Duration,
    /// Tiempo sin que avance la salida (al escribir o al drenar el final de la cola)
    /// antes de pausar con un error.
    pub stall_timeout: Duration,
    /// Semilla del mezclado (para tests deterministas); `None` = aleatoria.
    pub shuffle_seed: Option<u64>,
}

impl Default for EngineConfig {
    fn default() -> Self {
        EngineConfig {
            backoff: [Duration::from_millis(500), Duration::from_secs(1), Duration::from_secs(2)],
            prefetch_lead: Duration::from_secs(20),
            position_interval: Duration::from_millis(500),
            stall_timeout: Duration::from_secs(2),
            shuffle_seed: None,
        }
    }
}

pub struct Engine;

impl Engine {
    pub fn spawn(
        source: Arc<dyn TrackSource>,
        sink: Box<dyn AudioSink>,
        rt: tokio::runtime::Handle,
    ) -> (EngineHandle, Receiver<Event>) {
        Self::spawn_with_config(source, sink, rt, EngineConfig::default())
    }

    pub fn spawn_with_config(
        source: Arc<dyn TrackSource>,
        sink: Box<dyn AudioSink>,
        rt: tokio::runtime::Handle,
        config: EngineConfig,
    ) -> (EngineHandle, Receiver<Event>) {
        let (tx, rx) = mpsc::channel::<worker::Msg>();
        let (ev_tx, ev_rx) = mpsc::channel::<Event>();
        let shared: Shared = Arc::new(Mutex::new(SharedState::default()));
        let live: Live = Arc::default();
        let stop = Arc::new(AtomicBool::new(false));
        let w = worker::Worker::new(rx, tx.clone(), ev_tx.clone(), source, sink, rt, config, shared.clone(), live.clone(), stop.clone());
        let spawned = std::thread::Builder::new()
            .name("atemusic-engine".into())
            .spawn(move || w.run());
        let join = match spawned {
            Ok(j) => Some(j),
            Err(e) => {
                let _ = ev_tx.send(Event::Error(EngineError::new(
                    ErrorKind::Output,
                    None,
                    format!("could not create the engine thread: {e}"),
                )));
                None
            }
        };
        let guard = Arc::new(Guard(tx.clone(), stop.clone()));
        let handle = EngineHandle { tx, shared, live, join: Arc::new(Mutex::new(join)), stop, _guard: guard };
        (handle, ev_rx)
    }
}

/// Al soltarse el último `EngineHandle`, el motor se apaga.
struct Guard(Sender<worker::Msg>, Arc<AtomicBool>);

impl Drop for Guard {
    fn drop(&mut self) {
        self.1.store(true, Ordering::SeqCst);
        let _ = self.0.send(worker::Msg::Cmd(Command::Shutdown));
    }
}

#[derive(Clone)]
pub struct EngineHandle {
    tx: Sender<worker::Msg>,
    shared: Shared,
    live: Live,
    stop: Arc<AtomicBool>,
    join: Arc<Mutex<Option<std::thread::JoinHandle<()>>>>,
    _guard: Arc<Guard>,
}

impl EngineHandle {
    pub fn send(&self, c: Command) {
        let _ = self.tx.send(worker::Msg::Cmd(c));
    }

    /// Copia del último estado publicado por el motor. No espera al motor: solo toma un
    /// cerrojo que el motor mantiene el tiempo de copiar unos campos. `position` se
    /// calcula al leer (base publicada más el tiempo transcurrido si suena), acotada a
    /// la duración.
    pub fn snapshot(&self) -> EngineSnapshot {
        let g = self.shared.lock().unwrap_or_else(|p| p.into_inner());
        let mut s = g.snap.clone();
        if let Some(t) = g.since {
            s.position += t.elapsed();
            if !s.duration.is_zero() {
                s.position = s.position.min(s.duration);
            }
        }
        s
    }

    /// Apaga el motor con un plazo por defecto de 2 s. Ver `shutdown_and_join_until`.
    pub fn shutdown_and_join(self) {
        self.shutdown_and_join_until(Instant::now() + Duration::from_secs(2));
    }

    /// Apaga el motor y espera, como mucho hasta `deadline`, a que termine su hilo y a que
    /// se completen los `release` de las pistas. Devuelve `true` si todo terminó a tiempo.
    pub fn shutdown_and_join_until(self, deadline: Instant) -> bool {
        // Primero el flag: saca al hilo de un `write` bloqueado antes de que lea `Shutdown`.
        self.stop.store(true, Ordering::SeqCst);
        let _ = self.tx.send(worker::Msg::Cmd(Command::Shutdown));
        let join = self.join.lock().unwrap_or_else(|p| p.into_inner()).take();
        if let Some(j) = join {
            while !j.is_finished() {
                if Instant::now() >= deadline {
                    return false;
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            let _ = j.join();
        }
        // En un runtime `current_thread` bloqueado por este hilo los `release` no pueden
        // avanzar: esperarlos sería en vano.
        if tokio::runtime::Handle::try_current()
            .is_ok_and(|h| h.runtime_flavor() == tokio::runtime::RuntimeFlavor::CurrentThread)
        {
            return true;
        }
        while self.live.load(Ordering::SeqCst) > 0 {
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        true
    }
}
