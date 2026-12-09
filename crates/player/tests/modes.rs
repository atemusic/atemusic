//! Modos de reproducción (aleatorio y repetir) del motor.
#[path = "support/fakes.rs"]
mod fakes;

use fakes::*;
use player::source::TrackId;
use player::engine::{Command, Engine, EngineConfig, EngineHandle, Event, RepeatMode};
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(20);

struct H {
    handle: EngineHandle,
    rx: Receiver<Event>,
    probe: Probe,
    source: Arc<FakeSource>,
    seen: Vec<Event>,
    _rt: tokio::runtime::Runtime,
}

fn harness(tracks: Vec<(&str, TrackSpec)>) -> H {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_time()
        .build()
        .unwrap();
    let source = FakeSource::with(tracks);
    let (sink, probe) = FakeSink::new();
    let cfg = EngineConfig { backoff: [Duration::from_millis(1); 3], stall_timeout: Duration::from_millis(300), shuffle_seed: Some(7), ..EngineConfig::default() };
    let (handle, rx) = Engine::spawn_with_config(source.clone(), sink, rt.handle().clone(), cfg);
    H { handle, rx, probe, source, seen: Vec::new(), _rt: rt }
}

impl H {
    fn send(&self, c: Command) {
        self.handle.send(c);
    }

    /// Espera un evento que cumpla `f`, descartando los anteriores.
    fn wait(&mut self, what: &str, f: impl Fn(&Event) -> bool) -> Event {
        let deadline = Instant::now() + TIMEOUT;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match self.rx.recv_timeout(left) {
                Ok(e) => {
                    self.seen.push(e.clone());
                    if f(&e) {
                        return e;
                    }
                }
                Err(_) => panic!("timeout esperando {what}; eventos vistos: {:?}", self.seen),
            }
        }
    }

    fn wait_track(&mut self, index: usize) {
        self.wait("TrackChanged", |e| matches!(e, Event::TrackChanged { index: i, .. } if *i == index));
    }

    /// Recoge los eventos ya emitidos (para no confundirlos con los de un comando nuevo).
    fn drain(&mut self) {
        while let Ok(e) = self.rx.try_recv() {
            self.seen.push(e);
        }
    }

    fn wait_end(&mut self) {
        self.wait("EndOfQueue", |e| matches!(e, Event::EndOfQueue));
    }

    fn set_allowance(&self, n: u64) {
        self.probe.lock().unwrap().allowance = n;
    }

    /// Espera a que el motor esté bloqueado en `write` por falta de `allowance`.
    fn wait_blocked(&self) {
        let deadline = Instant::now() + TIMEOUT;
        while !self.probe.lock().unwrap().blocked {
            assert!(Instant::now() < deadline, "el motor no llegó a bloquearse en write");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn total(&self) -> u64 {
        self.probe.lock().unwrap().total_frames
    }
}

fn ids_of_track_changes(seen: &[Event]) -> Vec<String> {
    seen.iter()
        .filter_map(|e| match e {
            Event::TrackChanged { id, .. } => Some(id.clone()),
            _ => None,
        })
        .collect()
}

/// Espera a que el sink haya recibido `n` frames en total.
fn wait_total(h: &H, n: u64) {
    let deadline = Instant::now() + TIMEOUT;
    while h.total() < n {
        assert!(Instant::now() < deadline, "solo {} de {n} frames", h.total());
        std::thread::sleep(Duration::from_millis(1));
    }
}

// ---------------------------------------------------------------- modos

fn ids5() -> Vec<TrackId> {
    ["a", "b", "c", "d", "e"].iter().map(|s| s.to_string()).collect()
}

fn five() -> H {
    let t = || TrackSpec::looped(1);
    harness(vec![("a", t()), ("b", t()), ("c", t()), ("d", t()), ("e", t())])
}

fn sorted(mut v: Vec<TrackId>) -> Vec<TrackId> {
    v.sort();
    v
}

#[test]
fn mode_events_and_snapshot_even_when_unchanged() {
    let mut h = five();
    h.send(Command::SetShuffle(true));
    h.wait("Shuffle(true)", |e| *e == Event::Shuffle(true));
    h.send(Command::SetShuffle(true));
    h.wait("Shuffle(true) otra vez", |e| *e == Event::Shuffle(true));
    h.send(Command::SetRepeat(RepeatMode::One));
    h.wait("Repeat(One)", |e| *e == Event::Repeat(RepeatMode::One));
    let s = h.handle.snapshot();
    assert!(s.shuffle);
    assert_eq!(s.repeat, RepeatMode::One);
    assert_eq!(player::engine::EngineSnapshot::default().repeat, RepeatMode::Off);
}

#[test]
fn shuffle_keeps_current_and_restores_order() {
    let mut h = five();
    h.set_allowance(5_000);
    h.send(Command::Load { queue: ids5(), start: 1 });
    h.wait_blocked();
    h.drain();
    h.send(Command::SetShuffle(true));
    h.set_allowance(1024);
    let Event::QueueChanged(q) = h.wait("shuffled", |e| matches!(e, Event::QueueChanged(_))) else { unreachable!() };
    assert_eq!(q[..2], ["a", "b"], "lo anterior y la actual quedan: {q:?}");
    assert_eq!(sorted(q.clone()), ids5());
    assert_ne!(q, ids5(), "el resto debe cambiar de orden");
    assert_eq!(h.handle.snapshot().index, Some(1));
    h.send(Command::SetShuffle(false));
    h.set_allowance(1024);
    let Event::QueueChanged(q) = h.wait("restored", |e| matches!(e, Event::QueueChanged(_))) else { unreachable!() };
    assert_eq!(q, ids5());
    assert_eq!(h.handle.snapshot().index, Some(1));
    assert!(!h.handle.snapshot().shuffle);
}

#[test]
fn shuffle_off_never_enabled_changes_nothing() {
    let mut h = five();
    h.set_allowance(5_000);
    h.send(Command::Load { queue: ids5(), start: 0 });
    h.wait_blocked();
    h.send(Command::SetShuffle(false));
    h.set_allowance(1024);
    h.wait("Shuffle(false)", |e| *e == Event::Shuffle(false));
    assert_eq!(h.handle.snapshot().queue, ids5());
}

#[test]
fn shuffle_with_empty_or_single_queue() {
    let mut h = five();
    h.send(Command::SetShuffle(true));
    h.wait("Shuffle", |e| *e == Event::Shuffle(true));
    h.send(Command::Load { queue: vec!["a".into()], start: 0 });
    h.wait_track(0);
    h.wait_end();
    h.send(Command::SetShuffle(false));
    h.wait("Shuffle(false)", |e| *e == Event::Shuffle(false));
}

#[test]
fn load_with_shuffle_starts_at_start_and_mixes_rest() {
    let mut h = five();
    h.set_allowance(5_000);
    h.send(Command::SetShuffle(true));
    h.wait("Shuffle", |e| *e == Event::Shuffle(true));
    h.send(Command::Load { queue: ids5(), start: 3 });
    let Event::TrackChanged { index, id, .. } = h.wait("track", |e| matches!(e, Event::TrackChanged { .. })) else { unreachable!() };
    assert_eq!((index, id.as_str()), (0, "d"));
    let q = h.handle.snapshot().queue;
    assert_eq!(q[0], "d");
    assert_eq!(sorted(q), ids5());
    h.drain();
    h.send(Command::SetShuffle(false));
    h.set_allowance(1024);
    let Event::QueueChanged(q) = h.wait("restored", |e| matches!(e, Event::QueueChanged(_))) else { unreachable!() };
    assert_eq!(q, ids5(), "al desactivar vuelve el orden de la carga");
}

#[test]
fn enqueue_while_shuffled_then_unshuffle_keeps_additions() {
    let mut h = five();
    h.set_allowance(5_000);
    h.send(Command::Load { queue: ids5(), start: 0 });
    h.wait_blocked();
    h.send(Command::SetShuffle(true));
    h.set_allowance(1024);
    h.wait("shuffled", |e| matches!(e, Event::Shuffle(true)));
    h.send(Command::Enqueue(vec!["f".into()]));
    h.set_allowance(1024);
    h.wait("enqueued", |e| matches!(e, Event::QueueChanged(q) if q.len() == 6));
    h.send(Command::SetShuffle(false));
    h.set_allowance(1024);
    h.wait("restored", |e| matches!(e, Event::Shuffle(false)));
    let q = h.handle.snapshot().queue;
    assert_eq!(q, ["a", "b", "c", "d", "e", "f"]);
}

fn track_ids_until(h: &mut H, n: usize) -> Vec<String> {
    let mut out = Vec::new();
    while out.len() < n {
        if let Event::TrackChanged { id, .. } = h.wait("TrackChanged", |e| matches!(e, Event::TrackChanged { .. })) {
            out.push(id);
        }
    }
    out
}

#[test]
fn repeat_one_repeats_gaplessly_until_turned_off() {
    let mut h = harness(vec![("a", TrackSpec::looped(1)), ("b", TrackSpec::looped(1))]);
    h.send(Command::SetRepeat(RepeatMode::One));
    h.send(Command::Load { queue: vec!["a".into(), "b".into()], start: 0 });
    let ids = track_ids_until(&mut h, 4);
    assert_eq!(ids, ["a", "a", "a", "a"]);
    h.send(Command::SetRepeat(RepeatMode::Off));
    h.wait_end();
    assert!(h.seen.iter().any(|e| matches!(e, Event::TrackChanged { id, .. } if id == "b")), "{:?}", h.seen);
}

#[test]
fn repeat_one_next_and_previous_skip_and_keep_mode() {
    let mut h = five();
    h.set_allowance(5_000);
    h.send(Command::SetRepeat(RepeatMode::One));
    h.send(Command::Load { queue: ids5(), start: 1 });
    h.wait_blocked();
    h.send(Command::Next);
    h.set_allowance(u64::MAX);
    h.wait_track(2);
    h.set_allowance(3_000);
    h.send(Command::Previous); // en los primeros segundos: salta a la anterior
    h.set_allowance(u64::MAX);
    h.wait_track(1);
    assert_eq!(h.handle.snapshot().repeat, RepeatMode::One);
    h.set_allowance(3_000);
    h.send(Command::Load { queue: vec!["a".into(), "b".into()], start: 1 });
    h.set_allowance(u64::MAX);
    h.wait_track(1);
    h.set_allowance(3_000);
    h.send(Command::Next); // al final con repetir activo: da la vuelta
    h.set_allowance(u64::MAX);
    h.wait_track(0);
}

#[test]
fn repeat_all_wraps_without_end_of_queue() {
    let mut h = harness(vec![("a", TrackSpec::looped(1)), ("b", TrackSpec::looped(1))]);
    h.send(Command::SetRepeat(RepeatMode::All));
    h.send(Command::Load { queue: vec!["a".into(), "b".into()], start: 0 });
    let ids = track_ids_until(&mut h, 5);
    assert_eq!(ids, ["a", "b", "a", "b", "a"]);
    assert!(!h.seen.iter().any(|e| matches!(e, Event::EndOfQueue)));
    h.send(Command::SetRepeat(RepeatMode::Off));
    h.wait_end();
}

#[test]
fn repeat_all_with_shuffle_reshuffles_each_cycle() {
    let t = || TrackSpec::looped(1);
    let mut h = harness(vec![("a", t()), ("b", t()), ("c", t()), ("d", t())]);
    h.send(Command::SetShuffle(true));
    h.send(Command::SetRepeat(RepeatMode::All));
    h.send(Command::Load { queue: vec!["a".into(), "b".into(), "c".into(), "d".into()], start: 0 });
    let ids = track_ids_until(&mut h, 12);
    assert_eq!(sorted(ids[..4].to_vec()), ["a", "b", "c", "d"], "primera vuelta: toda la cola: {ids:?}");
    // Tras dar la vuelta, la que acaba de sonar queda como actual y se mezcla el resto.
    for lap in ids[4..].chunks(3).filter(|l| l.len() == 3) {
        let mut l = lap.to_vec();
        l.dedup();
        l.sort();
        assert_eq!(l.len(), 3, "sin repetidas dentro de la vuelta: {ids:?}");
    }
    assert!(ids.windows(2).all(|w| w[0] != w[1]), "nunca dos seguidas iguales: {ids:?}");
    assert!(!h.seen.iter().any(|e| matches!(e, Event::EndOfQueue)));
}

#[test]
fn remove_current_at_end_wraps_with_repeat() {
    let mut h = harness(vec![("a", TrackSpec::looped(1)), ("b", TrackSpec::looped(1))]);
    h.set_allowance(5_000);
    h.send(Command::SetRepeat(RepeatMode::All));
    h.send(Command::Load { queue: vec!["a".into(), "b".into()], start: 1 });
    h.wait_blocked();
    h.send(Command::Remove(1));
    h.set_allowance(u64::MAX);
    h.wait_track(0);
    assert!(!h.seen.iter().any(|e| matches!(e, Event::EndOfQueue)));
}

#[test]
fn repeat_one_preloads_same_track_and_off_switches_back() {
    let spec = TrackSpec::looped(1);
    let mut h = harness(vec![("a", spec.clone()), ("b", spec.clone())]);
    h.probe.lock().unwrap().set_hold(true);
    h.send(Command::SetRepeat(RepeatMode::One));
    h.send(Command::Load { queue: vec!["a".into(), "b".into()], start: 0 });
    h.wait_track(0);
    wait_total(&h, 2 * spec.valid_frames());
    assert!(h.source.counts().0 >= 2, "a se precarga a sí misma");
    assert_eq!(h.source.attempts("b", 0), 0, "b no se toca con repetir-una");
    // Cambio de modo a mitad de ventana gapless: lo que suena después es b.
    h.send(Command::SetRepeat(RepeatMode::Off));
    h.wait("Repeat(Off)", |e| *e == Event::Repeat(RepeatMode::Off));
    let deadline = Instant::now() + TIMEOUT;
    while h.probe.lock().unwrap().flushed.is_empty() {
        assert!(Instant::now() < deadline, "no se rehízo la salida");
        std::thread::sleep(Duration::from_millis(1));
    }
    h.probe.lock().unwrap().set_hold(false);
    h.wait_end();
    assert_eq!(ids_of_track_changes(&h.seen), ["a", "b"], "{:?}", h.seen);
}

#[test]
fn switching_to_repeat_one_mid_track_does_not_restart_current() {
    let spec = TrackSpec::looped(2);
    let mut h = harness(vec![("a", spec.clone()), ("b", spec.clone())]);
    h.set_allowance(3_000);
    h.send(Command::Load { queue: vec!["a".into(), "b".into()], start: 0 });
    h.wait_track(0);
    h.wait_blocked();
    h.send(Command::SetRepeat(RepeatMode::One));
    h.set_allowance(1024);
    h.wait("Repeat(One)", |e| *e == Event::Repeat(RepeatMode::One));
    assert!(h.probe.lock().unwrap().flushed.is_empty(), "no se corta la pista");
    h.send(Command::SetShuffle(true));
    h.set_allowance(1024);
    h.wait("Shuffle", |e| *e == Event::Shuffle(true));
    assert!(h.probe.lock().unwrap().flushed.is_empty());
}
