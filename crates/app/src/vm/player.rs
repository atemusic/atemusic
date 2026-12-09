//! View-model de reproducción: estado de la barra y de la cola, y las intenciones del usuario
//! como `Command`. Puro (sin GTK).
use std::collections::{HashMap, HashSet};
use std::time::Duration;

use library::{Artwork, TrackMeta};
use player::engine::{Command, EngineSnapshot, ErrorKind, Event, PlaybackState};
use player::RepeatMode;

use crate::vm::media::{kind_of, MediaKind};

/// Fila de la cola con sus metadatos (si ya se conocen).
#[derive(Debug, Clone, PartialEq)]
pub struct QueueRow {
    pub index: usize,
    pub id: String,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub art: Option<Artwork>,
    pub current: bool,
    /// Emisora en directo (`radio:`): no tiene duración.
    pub live: bool,
}

#[derive(Debug, Clone)]
pub struct PlayerVm {
    pub state: PlaybackState,
    pub position: Duration,
    pub duration: Duration,
    pub volume: f32,
    /// Modo aleatorio del motor.
    pub shuffle: bool,
    /// Modo de repetición del motor.
    pub repeat: RepeatMode,
    queue: Vec<String>,
    index: Option<usize>,
    meta: HashMap<String, TrackMeta>,
    /// Ids ya pedidos a la biblioteca y sin respuesta todavía (no se piden dos veces).
    in_flight: HashSet<String>,
    relogin: bool,
    error: Option<String>,
    /// La pista actual es un directo (sin duración ni seek).
    live: bool,
    /// Título del stream en directo (ICY) de la pista actual.
    stream_title: Option<String>,
}

impl Default for PlayerVm {
    fn default() -> Self {
        PlayerVm {
            state: PlaybackState::Stopped,
            position: Duration::ZERO,
            duration: Duration::ZERO,
            volume: 1.0,
            shuffle: false,
            repeat: RepeatMode::Off,
            queue: Vec::new(),
            index: None,
            meta: HashMap::new(),
            in_flight: HashSet::new(),
            relogin: false,
            error: None,
            live: false,
            stream_title: None,
        }
    }
}

/// Agrupa los `change-value` de la barra de progreso: solo emite el último valor cuando pasa
/// `delay` sin nuevos cambios. Puro: el tiempo lo aporta quien llama.
#[derive(Debug, Clone)]
pub struct SeekDebounce {
    delay: Duration,
    pending: Option<(f64, Duration)>,
}

impl SeekDebounce {
    pub fn new(delay: Duration) -> Self {
        SeekDebounce { delay, pending: None }
    }

    pub fn change(&mut self, frac: f64, now: Duration) {
        self.pending = Some((frac, now));
    }

    pub fn is_pending(&self) -> bool {
        self.pending.is_some()
    }

    /// El valor a enviar si ya venció la ventana; lo consume.
    pub fn poll(&mut self, now: Duration) -> Option<f64> {
        let (f, at) = self.pending?;
        if now.saturating_sub(at) >= self.delay {
            self.pending = None;
            Some(f)
        } else {
            None
        }
    }
}

/// Siguiente modo de repetición al pulsar el botón: Off → All → One → Off.
pub fn next_repeat(m: RepeatMode) -> RepeatMode {
    match m {
        RepeatMode::Off => RepeatMode::All,
        RepeatMode::All => RepeatMode::One,
        RepeatMode::One => RepeatMode::Off,
    }
}

/// `m:ss` o `h:mm:ss`.
pub fn fmt_time(d: Duration) -> String {
    let s = d.as_secs();
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

impl PlayerVm {
    /// Aplica un evento del motor.
    pub fn apply(&mut self, ev: &Event) {
        match ev {
            Event::TrackChanged { index, id, duration, live } => {
                self.live = *live;
                self.stream_title = None;
                self.index = Some(*index);
                self.duration = *duration;
                self.position = Duration::ZERO;
                if self.queue.get(*index) != Some(id) {
                    // La cola aún no llegó (o cambió): al menos la pista actual es correcta.
                    if *index < self.queue.len() {
                        self.queue[*index] = id.clone();
                    } else {
                        self.queue.resize(*index + 1, String::new());
                        self.queue[*index] = id.clone();
                    }
                }
            }
            Event::Position(p) => self.position = self.clamp(*p),
            Event::Seeked(p) => self.position = self.clamp(*p),
            Event::State(s) => self.state = *s,
            Event::QueueChanged(ids) => {
                // El índice sigue a la pista actual aunque se editen las anteriores.
                let cur = self.current_id().map(str::to_owned);
                self.queue = ids.clone();
                self.index = match cur {
                    Some(id) => self.queue.iter().position(|q| *q == id).or_else(|| self.index.filter(|i| *i < self.queue.len())),
                    None => None,
                };
                if self.queue.is_empty() {
                    self.index = None;
                }
                self.prune_meta();
            }
            Event::Error(e) => {
                if e.kind == ErrorKind::Auth {
                    self.relogin = true;
                }
                let is_radio = e.id.as_deref().is_some_and(|id| matches!(kind_of(id), MediaKind::Station(_)));
                let text = is_radio.then(|| crate::vm::radio::playback_error_text(e.kind)).flatten();
                self.error = Some(text.map_or_else(|| crate::user_error::playback(e.kind, &e.message), crate::tr::tr));
            }
            Event::EndOfQueue => {
                self.state = PlaybackState::Stopped;
                self.position = Duration::ZERO;
            }
            Event::Volume(v) => self.volume = v.clamp(0.0, 1.0),
            Event::Shuffle(on) => self.shuffle = *on,
            Event::Repeat(m) => self.repeat = *m,
            Event::StreamTitle { id, title } => {
                if self.current_id() == Some(id.as_str()) {
                    self.stream_title = Some(title.clone());
                }
            }
        }
    }

    /// Sincroniza todo el estado con una foto del motor (arranque y ediciones de cola).
    pub fn apply_snapshot(&mut self, s: &EngineSnapshot) {
        self.state = s.state;
        self.queue = s.queue.clone();
        self.index = s.index.filter(|i| *i < self.queue.len());
        self.position = s.position;
        self.duration = s.duration;
        self.volume = s.volume;
        self.shuffle = s.shuffle;
        self.repeat = s.repeat;
        self.live = s.live;
        self.prune_meta();
    }

    /// Descarta los metadatos (y peticiones) de ids que ya no están en la cola.
    fn prune_meta(&mut self) {
        if self.meta.is_empty() && self.in_flight.is_empty() {
            return;
        }
        let live: HashSet<&str> = self.queue.iter().map(String::as_str).collect();
        self.meta.retain(|id, _| live.contains(id.as_str()));
        self.in_flight.retain(|id| live.contains(id.as_str()));
    }

    fn clamp(&self, p: Duration) -> Duration {
        if self.duration.is_zero() {
            p
        } else {
            p.min(self.duration)
        }
    }

    // ---- lectura ----

    pub fn current_id(&self) -> Option<&str> {
        self.index.and_then(|i| self.queue.get(i)).map(String::as_str).filter(|s| !s.is_empty())
    }

    pub fn current_meta(&self) -> Option<&TrackMeta> {
        self.current_id().and_then(|id| self.meta.get(id))
    }

    /// Con título de stream (directo), ese; si no, el de los metadatos.
    pub fn title(&self) -> String {
        match (&self.stream_title, self.live) {
            (Some(t), true) => t.clone(),
            _ => self.current_meta().map(|m| m.title.clone()).unwrap_or_default(),
        }
    }

    /// Con título de stream, el artista es el nombre de la emisora (el título de sus metadatos).
    pub fn artist(&self) -> String {
        match (&self.stream_title, self.live) {
            (Some(_), true) => self.current_meta().map(|m| m.title.clone()).unwrap_or_default(),
            _ => self.current_meta().map(|m| m.artist.clone()).unwrap_or_default(),
        }
    }

    pub fn is_live(&self) -> bool {
        self.live
    }

    /// Se puede mover la posición (no en directo).
    pub fn can_seek(&self) -> bool {
        !self.live
    }

    /// Texto de la barra: «En directo» o `pos / duración`.
    pub fn time_text(&self) -> String {
        if self.live {
            crate::tr::tr("player-live")
        } else {
            format!("{} / {}", fmt_time(self.position), fmt_time(self.duration))
        }
    }

    pub fn art(&self) -> Option<Artwork> {
        self.current_meta().and_then(|m| m.artwork.clone())
    }

    pub fn is_playing(&self) -> bool {
        matches!(self.state, PlaybackState::Playing | PlaybackState::Buffering)
    }

    pub fn has_track(&self) -> bool {
        self.current_id().is_some()
    }

    /// Fracción 0..=1 de la pista.
    pub fn progress(&self) -> f64 {
        if self.live || self.duration.is_zero() {
            0.0
        } else {
            (self.position.as_secs_f64() / self.duration.as_secs_f64()).clamp(0.0, 1.0)
        }
    }

    pub fn queue_ids(&self) -> &[String] {
        &self.queue
    }

    /// Filas visibles de la cola: desde la pista actual (o desde el principio si no hay)
    /// hasta el final. Las ya sonadas se ocultan, pero siguen en la cola del motor.
    /// Cada fila lleva su índice absoluto en la cola.
    pub fn queue_rows(&self) -> Vec<QueueRow> {
        let start = self.index.unwrap_or(0);
        (start..self.queue.len()).filter_map(|i| self.row_for(i)).collect()
    }

    /// Tras un cambio de pista: cuántas filas del principio de `shown` hay que quitar para
    /// que la lista empiece en la pista actual. `None` = hay que refrescar la lista entera
    /// (lista vacía, o la pista actual no está entre las mostradas, p. ej. al retroceder).
    pub fn rows_to_trim(&self, shown: &[QueueRow]) -> Option<usize> {
        let start = self.index.unwrap_or(0);
        shown.iter().position(|r| r.index == start)
    }

    // ---- metadatos ----

    pub fn set_meta(&mut self, m: TrackMeta) {
        self.in_flight.remove(&m.id);
        self.meta.insert(m.id.clone(), m);
    }

    /// De `ids`, los que no tienen metadatos ni se están pidiendo ya (sin repetir); quedan
    /// marcados como pedidos. Es lo único que debe enviarse a `Library::track_meta_batch`.
    pub fn take_unknown<I, S>(&mut self, ids: I) -> Vec<String>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut out = Vec::new();
        for id in ids {
            let id = id.as_ref();
            if !id.is_empty() && !self.meta.contains_key(id) && self.in_flight.insert(id.to_owned()) {
                out.push(id.to_owned());
            }
        }
        out
    }

    /// Ids que la barra necesita: la pista actual y la siguiente.
    pub fn current_and_next_ids(&self) -> Vec<String> {
        let Some(i) = self.index else { return Vec::new() };
        [self.queue.get(i), self.queue.get(i + 1)].into_iter().flatten().filter(|s| !s.is_empty()).cloned().collect()
    }

    /// Ids de las filas `range` de la cola (para pedir solo las visibles).
    pub fn ids_in(&self, range: std::ops::Range<usize>) -> Vec<String> {
        let end = range.end.min(self.queue.len());
        let start = range.start.min(end);
        self.queue[start..end].to_vec()
    }

    /// Aplica la respuesta de un lote pedido con `asked`: guarda lo recibido y libera los
    /// ids sin datos (la biblioteca ya espera antes de reintentarlos). Devuelve los ids que
    /// siguen en la cola y han recibido metadatos.
    pub fn apply_meta(&mut self, asked: &[String], mut got: HashMap<String, TrackMeta>) -> Vec<String> {
        let mut arrived = Vec::new();
        for id in asked {
            self.in_flight.remove(id);
            // Una respuesta tardía de un id que ya salió de la cola se descarta.
            if !self.queue.contains(id) {
                continue;
            }
            if let Some(m) = got.remove(id) {
                self.meta.insert(id.clone(), m);
                arrived.push(id.clone());
            }
        }
        arrived
    }

    pub fn meta_len(&self) -> usize {
        self.meta.len()
    }

    pub fn row_for(&self, i: usize) -> Option<QueueRow> {
        let id = self.queue.get(i)?;
        let m = self.meta.get(id);
        let current = self.index == Some(i);
        let live = matches!(kind_of(id), MediaKind::Station(_));
        // La emisora actual muestra el título ICY si lo hay; su nombre pasa a ser el artista.
        let icy = self.stream_title.as_ref().filter(|_| current && live && self.live);
        Some(QueueRow {
            index: i,
            id: id.clone(),
            title: match icy {
                Some(t) => Some(t.clone()),
                None => m.map(|m| m.title.clone()),
            },
            artist: match icy {
                Some(_) => m.map(|m| m.title.clone()),
                None => m.map(|m| m.artist.clone()),
            },
            art: m.and_then(|m| m.artwork.clone()),
            current,
            live,
        })
    }

    /// Filas que deben sustituirse en la lista mostrada (`shown`) porque llegaron metadatos
    /// de sus `ids`: `(posición, fila nueva)`.
    pub fn meta_row_updates(&self, shown: &[QueueRow], ids: &[String]) -> Vec<(usize, QueueRow)> {
        shown.iter().enumerate().filter(|(_, r)| ids.contains(&r.id)).filter_map(|(i, r)| Some((i, self.row_for(r.index)?))).collect()
    }

    /// Filas de `shown` cuya marca de pista actual ya no coincide: `(posición, fila nueva)`.
    pub fn current_row_updates(&self, shown: &[QueueRow]) -> Vec<(usize, QueueRow)> {
        shown.iter().enumerate().filter(|(_, r)| r.current != (self.index == Some(r.index))).filter_map(|(i, r)| Some((i, self.row_for(r.index)?))).collect()
    }

    pub fn current_index(&self) -> Option<usize> {
        self.index
    }

    /// Canciones por delante de la actual (toda la cola si no hay pista actual).
    pub fn remaining_after_current(&self) -> usize {
        match self.index {
            Some(i) => self.queue.len().saturating_sub(i + 1),
            None => self.queue.len(),
        }
    }

    // ---- errores ----

    /// `true` una sola vez si el motor informó de un error de autenticación.
    pub fn take_relogin(&mut self) -> bool {
        std::mem::take(&mut self.relogin)
    }

    pub fn take_error(&mut self) -> Option<String> {
        self.error.take()
    }

    // ---- intenciones: cada una devuelve el `Command` que hay que enviar ----

    pub fn intent_toggle(&self) -> Command {
        Command::TogglePause
    }

    pub fn next(&self) -> Command {
        Command::Next
    }

    pub fn prev(&self) -> Command {
        Command::Previous
    }

    /// `frac` 0..=1 de la duración; `None` si aún no hay duración.
    pub fn seek(&self, frac: f64) -> Option<Command> {
        if self.live || self.duration.is_zero() {
            return None;
        }
        let f = if frac.is_nan() { 0.0 } else { frac.clamp(0.0, 1.0) };
        Some(Command::Seek(self.duration.mul_f64(f)))
    }

    pub fn volume(&self, v: f32) -> Command {
        Command::SetVolume(if v.is_nan() { 0.0 } else { v.clamp(0.0, 1.0) })
    }

    /// Volumen actual en porcentaje entero (0..=100); NaN cuenta como 0 %.
    pub fn volume_pct(&self) -> u32 {
        if self.volume.is_nan() {
            return 0;
        }
        (self.volume * 100.0).round().clamp(0.0, 100.0) as u32
    }

    /// Sube o baja el volumen `delta_pct` puntos partiendo del valor redondeado,
    /// para evitar la deriva de los float.
    pub fn volume_step(&self, delta_pct: i32) -> Command {
        let n = (self.volume_pct() as i32 + delta_pct).clamp(0, 100);
        Command::SetVolume(n as f32 / 100.0)
    }

    /// Interruptor de aleatorio de la barra.
    pub fn intent_toggle_shuffle(&self) -> Command {
        Command::SetShuffle(!self.shuffle)
    }

    /// Botón de repetir de la barra: cicla el modo.
    pub fn intent_cycle_repeat(&self) -> Command {
        Command::SetRepeat(next_repeat(self.repeat))
    }

    pub fn play_queue(&self, ids: Vec<String>, start: usize) -> Command {
        Command::Load { queue: ids, start }
    }

    /// Salta a la entrada `i` de la cola actual.
    pub fn play_at(&self, i: usize) -> Option<Command> {
        (i < self.queue.len()).then(|| Command::Load { queue: self.queue.clone(), start: i })
    }

    pub fn enqueue(&self, ids: Vec<String>) -> Command {
        Command::Enqueue(ids)
    }

    pub fn play_next(&self, id: String) -> Command {
        Command::PlayNext(id)
    }

    pub fn remove(&self, i: usize) -> Command {
        Command::Remove(i)
    }

    pub fn move_item(&self, from: usize, to: usize) -> Command {
        Command::Move { from, to }
    }
}
