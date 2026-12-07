//! Gestor de emisora: decide cuándo pedir lotes de `next-tracks` y qué comando enviar al motor.
//! Puro (sin GTK, sin red, sin hilos): el llamador hace las peticiones y aplica los comandos.
use std::collections::HashSet;

use am_api::Song;
use player::engine::{Command, Event};

use super::actions::{no_station_songs_message, playable_ids};
use crate::tr::{tr, tr_args, Arg};

/// Canciones por delante de la actual a partir de las cuales se pide otro lote.
const REFILL_THRESHOLD: usize = 3;

/// ¿Un comando lanzado por el usuario sustituye la cola y por tanto desactiva la emisora?
/// Solo las cargas; editar la cola, saltar o buscar la dejan activa.
fn deactivates_station(cmd: &Command) -> bool {
    matches!(cmd, Command::Load { .. } | Command::LoadAt { .. })
}

/// Comando para aplicar un lote de relleno `fresh`. Con el motor sonando se encola; si está
/// parado tras el fin de cola (`Enqueue` solo añadiría, sin arrancar) se recarga la cola entera
/// empezando en la primera canción nueva.
fn refill_command(queue: &[String], fresh: Vec<String>, stopped_at_end: bool) -> Command {
    if stopped_at_end {
        let start = queue.len();
        let mut all = queue.to_vec();
        all.extend(fresh);
        Command::Load { queue: all, start }
    } else {
        Command::Enqueue(fresh)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Idle,
    /// Emisora registrada; su primer lote aún no se ha reflejado en la cola del motor.
    Starting,
    Active,
}

#[derive(Debug)]
struct StationRunner {
    phase: Phase,
    id: Option<String>,
    name: String,
    /// Ya se avisó del fallo de relleno de la racha actual.
    failure_noted: bool,
    fed: HashSet<String>,
    in_flight: bool,
    retried: bool,
}

#[derive(Debug, Clone, PartialEq)]
enum BatchOutcome {
    Load(Command),
    Enqueue(Command),
    Empty,
    Retry,
    Failed,
}

impl Default for StationRunner {
    fn default() -> Self {
        Self::new()
    }
}

impl StationRunner {
    /// Sin emisora.
    fn new() -> Self {
        Self { phase: Phase::Idle, id: None, name: String::new(), failure_noted: false, fed: HashSet::new(), in_flight: false, retried: false }
    }

    /// `true` en `Starting` o `Active`.
    fn is_active(&self) -> bool {
        self.phase != Phase::Idle
    }

    fn station_id(&self) -> Option<&str> {
        self.id.as_deref()
    }

    /// Nombre de la emisora activa.
    fn name(&self) -> Option<&str> {
        self.id.as_ref().map(|_| self.name.as_str())
    }

    /// Canciones de la emisora (en `fed`) por delante de la actual; las que añadió el usuario
    /// no cuentan. Sin actual cuenta toda la cola.
    fn ahead(&self, queue: &[String], current: Option<usize>) -> usize {
        let from = current.map_or(0, |i| i + 1);
        queue.iter().skip(from).filter(|id| self.fed.contains(*id)).count()
    }

    /// Anota un fallo de relleno: `true` solo la primera vez de una racha (un lote correcto la
    /// rearma).
    fn note_failure(&mut self) -> bool {
        !std::mem::replace(&mut self.failure_noted, true)
    }

    /// Registra una emisora nueva (estado `Starting`) y descarta la anterior. El primer lote
    /// queda marcado «en vuelo»: el llamador debe pedirlo.
    fn begin(&mut self, station_id: &str, name: &str) {
        *self = Self { phase: Phase::Starting, id: Some(station_id.to_owned()), name: name.to_owned(), in_flight: true, ..Self::new() };
    }

    /// Lote recibido (o error). Primer lote: `Load`; después: `Enqueue`. Los ids ya vistos se
    /// filtran. Sin canciones reproducibles nuevas, `Empty`.
    fn on_batch(&mut self, res: Result<Vec<Song>, String>) -> BatchOutcome {
        if self.phase == Phase::Idle {
            return BatchOutcome::Empty;
        }
        let songs = match res {
            Ok(songs) => songs,
            Err(_) if !self.retried => {
                self.retried = true;
                return BatchOutcome::Retry;
            }
            Err(_) => {
                self.in_flight = false;
                self.retried = false;
                // Si falla el primer lote no hay emisora: la cola actual no se toca.
                if self.phase == Phase::Starting {
                    self.deactivate();
                }
                return BatchOutcome::Failed;
            }
        };
        self.in_flight = false;
        self.retried = false;
        self.failure_noted = false;
        let mut fresh = Vec::new();
        for id in playable_ids(&songs) {
            if self.fed.insert(id.clone()) {
                fresh.push(id);
            }
        }
        if fresh.is_empty() {
            if self.phase == Phase::Starting {
                self.deactivate();
            }
            return BatchOutcome::Empty;
        }
        if self.phase == Phase::Starting && self.fed.len() == fresh.len() {
            BatchOutcome::Load(Command::Load { queue: fresh, start: 0 })
        } else {
            BatchOutcome::Enqueue(Command::Enqueue(fresh))
        }
    }

    /// Evento del motor. `remaining` = canciones por delante de la actual. Devuelve el id de
    /// emisora si hay que pedir un lote.
    fn on_event(&mut self, ev: &Event, remaining: usize) -> Option<String> {
        match ev {
            Event::TrackChanged { .. } => self.request_if_low(remaining),
            Event::QueueChanged(q) => {
                let overlaps = q.iter().any(|id| self.fed.contains(id));
                match self.phase {
                    Phase::Idle => {}
                    // Un evento de la cola anterior no debe desactivar: se espera a ver la nuestra.
                    Phase::Starting => {
                        if overlaps {
                            self.phase = Phase::Active;
                        }
                    }
                    Phase::Active => {
                        if !overlaps {
                            self.deactivate();
                        }
                    }
                }
                None
            }
            // Fin de cola: el motor no arranca solo con un `Enqueue`, así que se pide relleno
            // sin mirar el umbral (el usuario saltó hasta el final o el relleno anterior falló).
            Event::EndOfQueue => self.request_if_low(0),
            _ => None,
        }
    }

    /// Tras `Enqueue`: ¿hace falta otro lote ya?
    fn want_more(&mut self, remaining_after: usize) -> Option<String> {
        self.request_if_low(remaining_after)
    }

    fn deactivate(&mut self) {
        *self = Self::new();
    }

    fn request_if_low(&mut self, remaining: usize) -> Option<String> {
        // Sin `fed` aún no se cargó nada: el primer lote lo gestiona `begin`.
        if self.phase == Phase::Idle || self.in_flight || self.fed.is_empty() || remaining > REFILL_THRESHOLD {
            return None;
        }
        self.in_flight = true;
        self.id.clone()
    }
}

/// Estado del player que `AppleStation` necesita para decidir (lo construye el llamador).
#[derive(Debug, Clone, Copy)]
pub struct PlayerSnapshot<'a> {
    pub queue: &'a [String],
    pub current: Option<usize>,
    pub stopped_at_end: bool,
}

/// Petición de lote opaca: el llamador la devuelve tal cual a `on_batch`.
#[derive(Debug, Clone, PartialEq)]
pub struct BatchRequest {
    pub station_id: String,
    pub first: bool,
}

/// Efecto que el llamador debe ejecutar.
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    /// Directo al motor (sin desactivar la emisora).
    Send(Command),
    Toast(String),
    FetchBatch(BatchRequest),
    RequestMeta(Vec<String>),
    /// Cambio de emisora activa (nombre) o fin de ella (`None`).
    PhaseChanged(Option<String>),
}

/// Sesión de emisora Apple: envuelve el runner y devuelve efectos como valores.
#[derive(Debug, Default)]
pub struct AppleStation {
    runner: StationRunner,
}

impl AppleStation {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn name(&self) -> Option<&str> {
        self.runner.name()
    }

    /// Empieza una emisora nueva y pide su primer lote.
    pub fn begin(&mut self, station_id: &str, name: &str) -> Vec<Effect> {
        self.runner.begin(station_id, name);
        vec![
            Effect::PhaseChanged(Some(name.to_owned())),
            Effect::FetchBatch(BatchRequest { station_id: station_id.to_owned(), first: true }),
        ]
    }

    /// Resultado de un lote. Ignora lotes de una emisora que ya no es la actual.
    pub fn on_batch(&mut self, req: BatchRequest, res: Result<Vec<Song>, String>, p: PlayerSnapshot) -> Vec<Effect> {
        if self.runner.station_id() != Some(req.station_id.as_str()) {
            return Vec::new();
        }
        let outcome = self.runner.on_batch(res);
        let notify_failure = !req.first && outcome == BatchOutcome::Failed && self.runner.note_failure();
        let mut fx = Vec::new();
        if !self.runner.is_active() {
            // El primer lote falló o vino vacío: la emisora no llegó a existir.
            fx.push(Effect::PhaseChanged(None));
        }
        // Un fallo o un lote vacío del primero nunca envían comandos (la cola actual no se toca);
        // los fallos posteriores solo avisan si `notify_failure` (una vez por racha).
        let (send, toast) = match outcome {
            BatchOutcome::Load(cmd) => (Some(cmd), Some(tr("station-started"))),
            BatchOutcome::Enqueue(cmd) => (Some(cmd), None),
            BatchOutcome::Retry => {
                fx.push(Effect::FetchBatch(req));
                return fx;
            }
            BatchOutcome::Empty if req.first => (None, Some(no_station_songs_message())),
            BatchOutcome::Failed if req.first => (None, Some(tr("station-start-failed"))),
            BatchOutcome::Failed if notify_failure => (None, Some(tr("station-extend-failed"))),
            BatchOutcome::Empty | BatchOutcome::Failed => (None, None),
        };
        let mut refill = false;
        if let Some(mut cmd) = send {
            if let Command::Enqueue(fresh) = cmd {
                cmd = refill_command(p.queue, fresh, p.stopped_at_end);
            }
            let (ids, enqueued) = match &cmd {
                Command::Load { queue, .. } => (queue.clone(), false),
                Command::Enqueue(ids) => (ids.clone(), true),
                _ => (Vec::new(), false),
            };
            let remaining = self.runner.ahead(p.queue, p.current);
            fx.push(Effect::Send(cmd));
            fx.push(Effect::RequestMeta(ids.clone()));
            if enqueued {
                refill = self.runner.want_more(remaining + ids.len()).is_some();
            }
        }
        if let Some(t) = toast {
            fx.push(Effect::Toast(t));
        }
        if refill {
            fx.push(Effect::FetchBatch(BatchRequest { station_id: req.station_id, first: false }));
        }
        fx
    }

    /// Evento del motor ya aplicado al player (`p` es el estado posterior).
    pub fn on_engine_event(&mut self, ev: &Event, p: PlayerSnapshot) -> Vec<Effect> {
        let was = self.runner.is_active();
        let remaining = self.runner.ahead(p.queue, p.current);
        let refill = self.runner.on_event(ev, remaining);
        let mut fx = Vec::new();
        if was && !self.runner.is_active() {
            fx.push(Effect::PhaseChanged(None));
        }
        if let Some(station_id) = refill {
            fx.push(Effect::FetchBatch(BatchRequest { station_id, first: false }));
        }
        fx
    }

    /// Orden lanzada por el usuario: las cargas sustituyen la cola y desactivan la emisora.
    pub fn on_user_command(&mut self, cmd: &Command) -> Vec<Effect> {
        if deactivates_station(cmd) {
            self.stop()
        } else {
            Vec::new()
        }
    }

    /// Detiene la emisora; avisa solo si estaba activa.
    pub fn stop(&mut self) -> Vec<Effect> {
        let was = self.runner.is_active();
        self.runner.deactivate();
        if was { vec![Effect::PhaseChanged(None)] } else { Vec::new() }
    }
}

/// Texto de la etiqueta de la cola: `None` (oculta) si no hay emisora activa.
pub fn station_label(name: &Option<String>) -> Option<String> {
    name.as_ref().map(|n| tr_args("station-label", &[("name", Arg::Str(n))]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn song(id: &str, playable: bool) -> Song {
        Song {
            id: id.into(),
            name: id.into(),
            artist_name: "a".into(),
            album_name: "b".into(),
            duration_ms: 1000,
            track_number: None,
            artwork: None,
            playable,
            catalog_id: None,
            artist_id: None,
            album_id: None,
        }
    }
    fn songs(ids: &[&str]) -> Vec<Song> {
        ids.iter().map(|i| song(i, true)).collect()
    }
    fn ids(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }
    fn tc() -> Event {
        Event::TrackChanged { index: 0, id: "x".into(), duration: Duration::ZERO, live: false }
    }
    fn qc(v: &[&str]) -> Event {
        Event::QueueChanged(ids(v))
    }
    fn snap<'a>(queue: &'a [String], current: Option<usize>, stopped_at_end: bool) -> PlayerSnapshot<'a> {
        PlayerSnapshot { queue, current, stopped_at_end }
    }
    fn req(id: &str, first: bool) -> BatchRequest {
        BatchRequest { station_id: id.into(), first }
    }
    /// AppleStation con primer lote a,b,c aplicado.
    fn apple_started() -> AppleStation {
        let mut s = AppleStation::new();
        s.begin("s1", "Mi emisora");
        s.on_batch(req("s1", true), Ok(songs(&["a", "b", "c"])), snap(&[], None, false));
        // El motor ya refleja la cola: la emisora pasa a Active.
        let q = ids(&["a", "b", "c"]);
        assert!(s.on_engine_event(&qc(&["a", "b", "c"]), snap(&q, Some(0), false)).is_empty());
        s
    }

    #[test]
    fn apple_track_changed_requests_batch_once_when_low() {
        let mut s = apple_started();
        let q = ids(&["a", "b", "c"]);
        let fx = s.on_engine_event(&tc(), snap(&q, Some(0), false));
        assert_eq!(fx, vec![Effect::FetchBatch(req("s1", false))]);
        assert!(s.on_engine_event(&tc(), snap(&q, Some(0), false)).is_empty());
    }

    #[test]
    fn apple_no_refill_above_threshold() {
        let mut s = apple_started();
        let q = ids(&["a", "b", "c", "d", "e", "f"]);
        s.runner.fed.extend(ids(&["d", "e", "f"]));
        assert!(s.on_engine_event(&tc(), snap(&q, Some(0), false)).is_empty());
    }

    #[test]
    fn apple_end_of_queue_requests_batch_without_threshold() {
        let mut s = apple_started();
        let q = ids(&["a", "b", "c"]);
        let fx = s.on_engine_event(&Event::EndOfQueue, snap(&q, Some(2), true));
        assert_eq!(fx, vec![Effect::FetchBatch(req("s1", false))]);
        // Solo una vez (lote en vuelo) y nunca sin emisora.
        assert!(s.on_engine_event(&Event::EndOfQueue, snap(&q, Some(2), true)).is_empty());
        assert!(AppleStation::new().on_engine_event(&Event::EndOfQueue, snap(&q, Some(2), true)).is_empty());
    }

    #[test]
    fn apple_track_changed_during_starting_requests_non_first_batch() {
        let mut s = AppleStation::new();
        s.begin("s1", "Mi emisora");
        s.on_batch(req("s1", true), Ok(songs(&["a", "b", "c"])), snap(&[], None, false));
        // Aún no llegó QueueChanged: el snapshot es de la cola antigua.
        let old = ids(&["x", "y"]);
        let fx = s.on_engine_event(&tc(), snap(&old, Some(0), false));
        assert_eq!(fx, vec![Effect::FetchBatch(req("s1", false))]);
    }

    #[test]
    fn apple_ahead_ignores_user_added_songs() {
        let mut s = apple_started();
        // Por delante hay 5 ids (> umbral), pero solo b y c son de la emisora.
        let q = ids(&["a", "u1", "u2", "u3", "b", "c"]);
        let fx = s.on_engine_event(&tc(), snap(&q, Some(0), false));
        assert_eq!(fx, vec![Effect::FetchBatch(req("s1", false))]);
        let mut s = apple_started();
        let q = ids(&["a", "u1", "u2", "u3", "u4", "u5"]);
        // Sin canciones de la emisora por delante también se pide (0 <= umbral).
        assert_eq!(s.on_engine_event(&tc(), snap(&q, Some(0), false)).len(), 1);
    }

    #[test]
    fn apple_stale_queue_changed_before_load_keeps_starting() {
        let mut s = AppleStation::new();
        s.begin("s1", "Mi emisora");
        s.on_batch(req("s1", true), Ok(songs(&["a", "b", "c"])), snap(&[], None, false));
        let old = ids(&["x"]);
        assert!(s.on_engine_event(&qc(&["x"]), snap(&old, Some(0), false)).is_empty());
        assert_eq!(s.name(), Some("Mi emisora"));
        assert!(s.runner.is_active());
        let q = ids(&["a", "b", "c"]);
        assert!(s.on_engine_event(&qc(&["a", "b", "c"]), snap(&q, Some(0), false)).is_empty());
        // Ya Active: una cola ajena la desactiva.
        let other = ids(&["z"]);
        assert_eq!(
            s.on_engine_event(&qc(&["z"]), snap(&other, Some(0), false)),
            vec![Effect::PhaseChanged(None)]
        );
    }

    #[test]
    fn apple_unrelated_queue_deactivates() {
        let mut s = apple_started();
        let q = ids(&["z"]);
        assert_eq!(s.on_engine_event(&qc(&["z"]), snap(&q, Some(0), false)), vec![Effect::PhaseChanged(None)]);
        assert!(s.on_engine_event(&qc(&["z"]), snap(&q, Some(0), false)).is_empty());
    }

    #[test]
    fn apple_user_enqueue_keeps_station_active() {
        let mut s = apple_started();
        let q = ids(&["a", "b", "c", "u1"]);
        assert!(s.on_engine_event(&qc(&["a", "b", "c", "u1"]), snap(&q, Some(0), false)).is_empty());
        assert!(s.runner.is_active());
    }

    #[test]
    fn apple_user_load_deactivates_other_commands_do_not() {
        let load = Command::Load { queue: ids(&["a"]), start: 0 };
        let load_at = Command::LoadAt { queue: ids(&["a"]), start: 0, position: Duration::ZERO };
        for c in [&load, &load_at] {
            let mut s = apple_started();
            assert_eq!(s.on_user_command(c), vec![Effect::PhaseChanged(None)]);
            assert!(s.on_user_command(c).is_empty());
        }
        let mut s = apple_started();
        for c in [
            Command::Enqueue(ids(&["a"])),
            Command::PlayNext("a".into()),
            Command::PlayNextMany(ids(&["a"])),
            Command::Seek(Duration::ZERO),
            Command::Next,
            Command::Pause,
            Command::Remove(0),
        ] {
            assert!(s.on_user_command(&c).is_empty());
        }
        assert!(s.runner.is_active());
        assert!(AppleStation::new().on_user_command(&load).is_empty());
    }

    #[test]
    fn apple_stop_emits_phase_none_once() {
        let mut s = apple_started();
        assert_eq!(s.stop(), vec![Effect::PhaseChanged(None)]);
        assert!(s.stop().is_empty());
    }

    #[test]
    fn apple_full_sequence() {
        let mut s = AppleStation::new();
        assert_eq!(
            s.begin("s1", "Mi emisora"),
            vec![Effect::PhaseChanged(Some("Mi emisora".into())), Effect::FetchBatch(req("s1", true))]
        );
        let first = ids(&["a", "b", "c", "d", "e"]);
        let fx = s.on_batch(req("s1", true), Ok(songs(&["a", "b", "c", "d", "e"])), snap(&[], None, false));
        assert_eq!(fx[0], Effect::Send(Command::Load { queue: first.clone(), start: 0 }));
        assert!(s.on_engine_event(&qc(&["a", "b", "c", "d", "e"]), snap(&first, Some(0), false)).is_empty());
        // Con 3 por delante se pide relleno.
        let fx = s.on_engine_event(&tc(), snap(&first, Some(1), false));
        assert_eq!(fx, vec![Effect::FetchBatch(req("s1", false))]);
        let fx = s.on_batch(req("s1", false), Ok(songs(&["f", "g"])), snap(&first, Some(1), false));
        assert_eq!(
            fx,
            vec![Effect::Send(Command::Enqueue(ids(&["f", "g"]))), Effect::RequestMeta(ids(&["f", "g"]))]
        );
        // El motor se para al final de la cola.
        let all = ids(&["a", "b", "c", "d", "e", "f", "g"]);
        let fx = s.on_engine_event(&Event::EndOfQueue, snap(&all, Some(6), true));
        assert_eq!(fx, vec![Effect::FetchBatch(req("s1", false))]);
        let fx = s.on_batch(req("s1", false), Ok(songs(&["h", "i"])), snap(&all, Some(6), true));
        assert_eq!(
            fx[0],
            Effect::Send(Command::Load { queue: ids(&["a", "b", "c", "d", "e", "f", "g", "h", "i"]), start: 7 })
        );
    }

    #[test]
    fn apple_begin_emits_phase_and_first_fetch() {
        let mut s = AppleStation::new();
        assert_eq!(
            s.begin("s1", "Mi emisora"),
            vec![Effect::PhaseChanged(Some("Mi emisora".into())), Effect::FetchBatch(req("s1", true))]
        );
        assert_eq!(s.name(), Some("Mi emisora"));
    }

    #[test]
    fn apple_first_batch_loads_and_requests_meta() {
        let mut s = AppleStation::new();
        s.begin("s1", "Mi emisora");
        let fx = s.on_batch(req("s1", true), Ok(songs(&["a", "b", "c"])), snap(&[], None, false));
        assert_eq!(
            fx,
            vec![
                Effect::Send(Command::Load { queue: ids(&["a", "b", "c"]), start: 0 }),
                Effect::RequestMeta(ids(&["a", "b", "c"])),
                Effect::Toast(tr("station-started")),
            ]
        );
    }

    #[test]
    fn apple_first_batch_error_retries_once_then_fails() {
        let mut s = AppleStation::new();
        s.begin("s1", "Mi emisora");
        assert_eq!(s.on_batch(req("s1", true), Err("x".into()), snap(&[], None, false)), vec![Effect::FetchBatch(req("s1", true))]);
        assert!(s.name().is_some());
        assert_eq!(
            s.on_batch(req("s1", true), Err("x".into()), snap(&[], None, false)),
            vec![Effect::PhaseChanged(None), Effect::Toast(tr("station-start-failed"))]
        );
        assert_eq!(s.name(), None);
    }

    #[test]
    fn apple_first_batch_empty_deactivates_with_toast() {
        let mut s = AppleStation::new();
        s.begin("s1", "Mi emisora");
        let fx = s.on_batch(req("s1", true), Ok(vec![song("a", false)]), snap(&[], None, false));
        assert_eq!(fx, vec![Effect::PhaseChanged(None), Effect::Toast(super::super::actions::no_station_songs_message())]);
    }

    #[test]
    fn apple_stale_batch_is_ignored() {
        let mut s = AppleStation::new();
        s.begin("s1", "Uno");
        s.begin("s2", "Dos");
        assert_eq!(s.on_batch(req("s1", true), Ok(songs(&["a"])), snap(&[], None, false)), vec![]);
        assert_eq!(s.name(), Some("Dos"));
        // El primer lote de s2 sigue siendo válido.
        assert!(!s.on_batch(req("s2", true), Ok(songs(&["z"])), snap(&[], None, false)).is_empty());
    }

    #[test]
    fn apple_batch_after_stop_is_ignored() {
        let mut s = AppleStation::new();
        s.begin("s1", "Mi emisora");
        s.on_batch(req("s1", true), Err("x".into()), snap(&[], None, false));
        s.on_batch(req("s1", true), Err("x".into()), snap(&[], None, false));
        assert_eq!(s.name(), None);
        assert_eq!(s.on_batch(req("s1", true), Ok(songs(&["a"])), snap(&[], None, false)), vec![]);
    }

    #[test]
    fn apple_later_batch_enqueues_without_duplicates() {
        let mut s = apple_started();
        let q = ids(&["a", "b", "c"]);
        let fx = s.on_batch(req("s1", false), Ok(songs(&["c", "d", "e"])), snap(&q, Some(0), false));
        assert_eq!(
            fx,
            vec![Effect::Send(Command::Enqueue(ids(&["d", "e"]))), Effect::RequestMeta(ids(&["d", "e"]))]
        );
    }

    #[test]
    fn apple_later_batch_stopped_at_end_reloads() {
        let mut s = apple_started();
        let q = ids(&["a", "b", "c"]);
        let fx = s.on_batch(req("s1", false), Ok(songs(&["c", "d", "e"])), snap(&q, Some(2), true));
        assert_eq!(
            fx,
            vec![
                Effect::Send(Command::Load { queue: ids(&["a", "b", "c", "d", "e"]), start: 3 }),
                Effect::RequestMeta(ids(&["a", "b", "c", "d", "e"])),
            ]
        );
    }

    #[test]
    fn apple_enqueue_requests_more_when_still_low() {
        let mut s = apple_started();
        let q = ids(&["a", "b", "c"]);
        let fx = s.on_batch(req("s1", false), Ok(songs(&["d", "e"])), snap(&q, Some(2), false));
        assert_eq!(fx.last(), Some(&Effect::FetchBatch(req("s1", false))));
        // Con muchos por delante no se pide más.
        let mut s = apple_started();
        let fx = s.on_batch(req("s1", false), Ok(songs(&["d", "e"])), snap(&q, Some(0), false));
        assert!(!fx.iter().any(|e| matches!(e, Effect::FetchBatch(_))));
    }

    #[test]
    fn apple_refill_threshold_boundary_and_no_current() {
        // Con 3 por delante (= umbral) se pide; con 4 no.
        let mut s = apple_started();
        s.runner.fed.extend(ids(&["d"]));
        let q = ids(&["a", "b", "c", "d"]);
        assert_eq!(s.on_engine_event(&tc(), snap(&q, Some(0), false)), vec![Effect::FetchBatch(req("s1", false))]);
        let mut s = apple_started();
        s.runner.fed.extend(ids(&["d", "e"]));
        let q = ids(&["a", "b", "c", "d", "e"]);
        assert!(s.on_engine_event(&tc(), snap(&q, Some(0), false)).is_empty());
        // Sin actual cuenta toda la cola: 4 canciones de la emisora no piden, 3 sí.
        let q4 = ids(&["a", "b", "c", "d"]);
        let mut s = apple_started();
        s.runner.fed.extend(ids(&["d"]));
        assert!(s.on_engine_event(&tc(), snap(&q4, None, false)).is_empty());
        let mut s = apple_started();
        assert_eq!(s.on_engine_event(&tc(), snap(&q4[..3], None, false)), vec![Effect::FetchBatch(req("s1", false))]);
    }

    #[test]
    fn apple_enqueue_more_boundary() {
        // 1 por delante + 2 nuevas = 3 (umbral): pide más; 2 + 2 = 4: no.
        let mut s = apple_started();
        let q = ids(&["a", "b", "c"]);
        let fx = s.on_batch(req("s1", false), Ok(songs(&["d", "e"])), snap(&q, Some(1), false));
        assert_eq!(fx.last(), Some(&Effect::FetchBatch(req("s1", false))));
        let mut s = apple_started();
        let fx = s.on_batch(req("s1", false), Ok(songs(&["d", "e"])), snap(&q, Some(0), false));
        assert!(!fx.iter().any(|e| matches!(e, Effect::FetchBatch(_))));
    }

    #[test]
    fn apple_first_batch_skips_unplayable() {
        let mut s = AppleStation::new();
        s.begin("s1", "Mi emisora");
        let batch = vec![song("a", true), song("n", false), song("b", true)];
        let fx = s.on_batch(req("s1", true), Ok(batch), snap(&[], None, false));
        assert_eq!(fx[0], Effect::Send(Command::Load { queue: ids(&["a", "b"]), start: 0 }));
    }

    #[test]
    fn apple_later_batch_without_news_sends_nothing_and_stays_active() {
        let mut s = apple_started();
        let q = ids(&["a", "b", "c"]);
        // Todo repetido o no reproducible: nada nuevo, sin aviso, la emisora sigue activa.
        assert!(s.on_batch(req("s1", false), Ok(songs(&["a", "c"])), snap(&q, Some(0), false)).is_empty());
        assert!(s.on_batch(req("s1", false), Ok(vec![song("z", false)]), snap(&q, Some(0), false)).is_empty());
        assert_eq!(s.name(), Some("Mi emisora"));
    }

    #[test]
    fn apple_failed_refill_releases_in_flight_for_next_track() {
        let mut s = apple_started();
        let q = ids(&["a", "b", "c"]);
        let r = req("s1", false);
        assert_eq!(s.on_engine_event(&tc(), snap(&q, Some(0), false)), vec![Effect::FetchBatch(r.clone())]);
        assert_eq!(s.on_batch(r.clone(), Err("red".into()), snap(&q, Some(0), false)), vec![Effect::FetchBatch(r.clone())]);
        s.on_batch(r.clone(), Err("red".into()), snap(&q, Some(0), false));
        assert_eq!(s.name(), Some("Mi emisora"));
        // El siguiente TrackChanged vuelve a pedir y se reintenta una vez.
        assert_eq!(s.on_engine_event(&tc(), snap(&q, Some(0), false)), vec![Effect::FetchBatch(r.clone())]);
        assert_eq!(s.on_batch(r.clone(), Err("red".into()), snap(&q, Some(0), false)), vec![Effect::FetchBatch(r)]);
    }

    #[test]
    fn apple_later_failure_toasts_once_per_streak() {
        let mut s = apple_started();
        let q = ids(&["a", "b", "c"]);
        let sn = || snap(&q, Some(0), false);
        let r = req("s1", false);
        assert_eq!(s.on_batch(r.clone(), Err("x".into()), sn()), vec![Effect::FetchBatch(r.clone())]);
        assert_eq!(s.on_batch(r.clone(), Err("x".into()), sn()), vec![Effect::Toast(tr("station-extend-failed"))]);
        assert_eq!(s.on_batch(r.clone(), Err("x".into()), sn()), vec![Effect::FetchBatch(r.clone())]);
        assert_eq!(s.on_batch(r.clone(), Err("x".into()), sn()), vec![]);
        // Un lote correcto rearma el aviso.
        assert!(!s.on_batch(r.clone(), Ok(songs(&["d"])), sn()).is_empty());
        s.on_batch(r.clone(), Err("x".into()), sn());
        assert_eq!(s.on_batch(r, Err("x".into()), sn()), vec![Effect::Toast(tr("station-extend-failed"))]);
    }

    #[test]
    fn station_label_only_when_active() {
        assert_eq!(station_label(&None), None);
        let l = station_label(&Some("Jazz".into())).unwrap();
        assert!(l.ends_with(": Jazz"));
    }
}
