#[path = "support/fakes.rs"]
mod fakes;

use fakes::*;
use player::decode::Codec;
use player::fmp4::InitInfo;
use player::sink::AudioSink;
use player::source::{PreparedTrack, SegmentData, SourceError, TrackId, TrackSource};
use player::test_support::silent_mp3;
use player::engine::{Command, Engine, EngineConfig, EngineHandle, ErrorKind, Event, PlaybackState};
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
    let cfg = EngineConfig { backoff: [Duration::from_millis(1); 3], stall_timeout: Duration::from_millis(300), ..EngineConfig::default() };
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

#[test]
fn plays_queue_gaplessly() {
    let spec = TrackSpec::looped(2);
    let mut h = harness(vec![("a", spec.clone()), ("b", spec.clone())]);
    h.send(Command::Load { queue: vec!["a".into(), "b".into()], start: 0 });
    h.wait_track(0);
    h.wait_track(1);
    h.wait_end();
    assert_eq!(h.total(), 2 * spec.valid_frames());
    let p = h.probe.lock().unwrap();
    // Único flush: el del final de la cola (nada se descartó entre pistas).
    assert_eq!(p.flushed.len(), 1);
    assert_eq!(p.configs, vec![(SR, CH)]);
    drop(p);
    let (pre, rel) = h.source.counts();
    assert_eq!(pre, 2);
    let _ = rel;
}

#[test]
fn pause_and_resume() {
    let spec = TrackSpec::looped(2);
    let mut h = harness(vec![("a", spec.clone())]);
    h.set_allowance(20_000);
    h.send(Command::Load { queue: vec!["a".into()], start: 0 });
    h.wait_blocked();
    h.send(Command::Pause);
    h.set_allowance(u64::MAX);
    h.wait("State(Paused)", |e| matches!(e, Event::State(PlaybackState::Paused)));
    let at_pause = h.total();
    assert!(at_pause > 0 && at_pause < spec.valid_frames());
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(h.total(), at_pause, "no debe llegar audio en pausa");
    assert!(h.probe.lock().unwrap().paused);
    h.send(Command::Play);
    h.wait_end();
    assert_eq!(h.total(), spec.valid_frames());
    assert!(!h.probe.lock().unwrap().paused);
}

#[test]
fn seek_lands_on_exact_frame() {
    let spec = TrackSpec::looped(3);
    let mut h = harness(vec![("a", spec.clone())]);
    h.set_allowance(10_000);
    h.send(Command::Load { queue: vec!["a".into()], start: 0 });
    h.wait_track(0);
    h.wait_blocked();
    h.send(Command::Seek(Duration::from_millis(1500)));
    h.set_allowance(u64::MAX);
    h.wait("Position(1.5s)", |e| *e == Event::Position(Duration::from_millis(1500)));
    h.wait_end();
    let p = h.probe.lock().unwrap();
    assert_eq!(p.flushed.len(), 2, "un flush por el seek y otro al terminar");
    let after_seek = &p.flushed[1];
    let reference = spec.reference_pcm();
    let target = 66_150 + PRIMING as usize;
    let ch = usize::from(CH);
    let exp = &reference[target * ch..];
    assert_eq!(after_seek.len() / ch, (spec.valid_frames() - 66_150) as usize);
    for i in 0..4096 {
        assert!((after_seek[i] - exp[i]).abs() < 1e-4, "muestra {i}: {} vs {}", after_seek[i], exp[i]);
    }
}

#[test]
fn seek_clamps() {
    let spec = TrackSpec::looped(2);
    let mut h = harness(vec![("a", spec.clone()), ("b", spec.clone())]);
    h.set_allowance(5_000);
    h.send(Command::Load { queue: vec!["a".into(), "b".into()], start: 0 });
    h.wait_track(0);
    h.wait_blocked();
    h.send(Command::Seek(Duration::from_secs(999)));
    h.set_allowance(u64::MAX);
    h.wait_track(1);
    h.wait_end();

    // En la última pista, pasarse del final termina la cola.
    h.set_allowance(5_000);
    h.send(Command::Load { queue: vec!["b".into()], start: 0 });
    h.wait_track(0);
    h.wait_blocked();
    h.send(Command::Seek(Duration::from_secs(999)));
    h.set_allowance(u64::MAX);
    h.wait_end();
}

#[test]
fn previous_restarts_after_3s() {
    let spec = TrackSpec::looped(5);
    let mut h = harness(vec![("a", TrackSpec::looped(1)), ("b", spec)]);
    h.set_allowance(150_000); // ~3,4 s
    h.send(Command::Load { queue: vec!["a".into(), "b".into()], start: 1 });
    h.wait_track(1);
    h.wait_blocked();
    h.send(Command::Previous);
    h.set_allowance(10_000);
    h.wait("Position(0)", |e| *e == Event::Position(Duration::ZERO));
    h.wait_blocked();
    // Menos de 3 s: ahora sí va a la pista anterior.
    h.send(Command::Previous);
    h.set_allowance(u64::MAX);
    h.wait_track(0);
}

#[test]
fn queue_edit_commands() {
    let t = || TrackSpec::looped(1);
    let mut h = harness(vec![("a", t()), ("b", t()), ("c", t()), ("d", t()), ("e", t())]);
    h.set_allowance(5_000);
    h.send(Command::Load { queue: vec!["a".into(), "b".into(), "c".into()], start: 0 });
    h.wait_blocked();
    let ids = |v: &[&str]| Event::QueueChanged(v.iter().map(|s| s.to_string()).collect());
    // El motor atiende los comandos tras cada `write`: se libera un chunk por comando.
    h.send(Command::Enqueue(vec!["d".into()]));
    h.set_allowance(1024);
    h.wait("enqueue", |e| *e == ids(&["a", "b", "c", "d"]));
    h.send(Command::PlayNext("e".into()));
    h.set_allowance(1024);
    h.wait("play next", |e| *e == ids(&["a", "e", "b", "c", "d"]));
    h.send(Command::Remove(2));
    h.set_allowance(1024);
    h.wait("remove", |e| *e == ids(&["a", "e", "c", "d"]));
    h.send(Command::Move { from: 3, to: 0 });
    h.set_allowance(1024);
    h.wait("move", |e| *e == ids(&["d", "a", "e", "c"]));
    h.send(Command::Remove(99)); // fuera de rango: se ignora
    h.set_allowance(u64::MAX);
    h.wait_end();
}

#[test]
fn segment_failure_skips_to_next() {
    let mut h = harness(vec![
        ("a", TrackSpec::looped(2).failing_segment(1)),
        ("b", TrackSpec::looped(1)),
    ]);
    h.send(Command::Load { queue: vec!["a".into(), "b".into()], start: 0 });
    h.wait("Error de a", |e| matches!(e, Event::Error(er) if er.id.as_deref() == Some("a")));
    h.wait_track(1);
    h.wait_end();
    assert_eq!(h.source.attempts("a", 1), 4, "1 intento + 3 reintentos");
}

#[test]
fn stalled_sink_pauses() {
    let spec = TrackSpec::looped(1);
    let mut h = harness(vec![("a", spec.clone())]);
    h.probe.lock().unwrap().stall = true;
    h.send(Command::Load { queue: vec!["a".into()], start: 0 });
    h.wait("Error", |e| matches!(e, Event::Error(er) if er.kind == ErrorKind::Output));
    h.wait("State(Paused)", |e| matches!(e, Event::State(PlaybackState::Paused)));
    h.probe.lock().unwrap().stall = false;
    h.send(Command::Play);
    h.wait_end();
    assert_eq!(h.total(), spec.valid_frames(), "no se pierde el frame que falló");
}

#[test]
fn next_spam_releases_every_track() {
    let ids: Vec<String> = (0..12).map(|i| format!("t{i}")).collect();
    let mut h = harness(ids.iter().map(|i| (i.as_str(), TrackSpec::looped(1))).collect());
    h.set_allowance(5_000);
    h.send(Command::Load { queue: ids.clone(), start: 0 });
    h.wait_track(0);
    h.wait_blocked();
    for _ in 0..10 {
        h.send(Command::Next);
    }
    h.set_allowance(u64::MAX);
    h.wait_track(10);
    h.wait_end();
    h.send(Command::Shutdown);
    let deadline = Instant::now() + TIMEOUT;
    loop {
        let (p, r) = h.source.counts();
        if p == r {
            assert!(p >= 2);
            break;
        }
        assert!(Instant::now() < deadline, "prepares={p} releases={r}");
        std::thread::sleep(Duration::from_millis(5));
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

#[test]
fn play_next_during_gapless_window_is_honored() {
    let spec = TrackSpec::looped(1);
    let mut h = harness(vec![("a", spec.clone()), ("b", spec.clone()), ("x", spec.clone())]);
    // Consumo detenido: a y b quedan escritas en el sink (b en la ventana gapless).
    h.probe.lock().unwrap().set_hold(true);
    h.send(Command::Load { queue: vec!["a".into(), "b".into()], start: 0 });
    h.wait_track(0);
    wait_total(&h, 2 * spec.valid_frames());
    h.send(Command::PlayNext("x".into()));
    h.wait("QueueChanged", |e| matches!(e, Event::QueueChanged(q) if q.len() == 3));
    // Tras el flush y el reinicio, el sink vuelve a consumir.
    let deadline = Instant::now() + TIMEOUT;
    while h.probe.lock().unwrap().flushed.is_empty() {
        assert!(Instant::now() < deadline, "no se hizo flush");
        std::thread::sleep(Duration::from_millis(1));
    }
    h.probe.lock().unwrap().set_hold(false);
    h.wait_end();
    assert_eq!(ids_of_track_changes(&h.seen), ["a", "x", "b"], "x suena antes que b: {:?}", h.seen);
}

#[test]
fn next_in_gapless_window_does_not_reprepare() {
    let spec = TrackSpec::looped(1);
    let mut h = harness(vec![("a", spec.clone()), ("b", spec.clone())]);
    h.probe.lock().unwrap().set_hold(true);
    h.send(Command::Load { queue: vec!["a".into(), "b".into()], start: 0 });
    h.wait_track(0);
    wait_total(&h, 2 * spec.valid_frames());
    h.send(Command::Next);
    let deadline = Instant::now() + TIMEOUT;
    while h.probe.lock().unwrap().flushed.is_empty() {
        assert!(Instant::now() < deadline, "no se hizo flush");
        std::thread::sleep(Duration::from_millis(1));
    }
    h.probe.lock().unwrap().set_hold(false);
    h.wait_track(1);
    h.wait_end();
    assert_eq!(h.source.counts().0, 2, "b no se vuelve a preparar");
}

#[test]
fn drain_stall_pauses_with_error() {
    let spec = TrackSpec::looped(1);
    let mut h = harness(vec![("a", spec.clone())]);
    h.probe.lock().unwrap().set_hold(true); // la salida deja de consumir
    h.send(Command::Load { queue: vec!["a".into()], start: 0 });
    h.wait("Error de salida", |e| matches!(e, Event::Error(er) if er.kind == ErrorKind::Output));
    h.wait("State(Paused)", |e| matches!(e, Event::State(PlaybackState::Paused)));
    assert!(!h.seen.contains(&Event::EndOfQueue));
    // Al reanudar y consumir, la cola termina.
    h.probe.lock().unwrap().set_hold(false);
    h.send(Command::Play);
    h.wait_end();
}

#[test]
fn partial_write_stall_does_not_duplicate_frames() {
    let spec = TrackSpec::looped(1);
    let mut h = harness(vec![("a", spec.clone())]);
    h.probe.lock().unwrap().stall_after = Some(300);
    h.send(Command::Load { queue: vec!["a".into()], start: 0 });
    h.wait("Error", |e| matches!(e, Event::Error(_)));
    h.wait("State(Paused)", |e| matches!(e, Event::State(PlaybackState::Paused)));
    h.send(Command::Play);
    h.wait_end();
    assert_eq!(h.total(), spec.valid_frames(), "ni se pierden ni se repiten frames");
}

#[test]
fn seek_uses_tfdt_when_extinf_is_rounded() {
    // Cada EXTINF declara 1500 frames de más: acumulados, el segmento elegido y el
    // descarte saldrían desplazados; el `tfdt` real lo corrige.
    let spec = TrackSpec::looped(3).with_extinf_skew(1500);
    let mut h = harness(vec![("a", spec.clone())]);
    h.set_allowance(10_000);
    h.send(Command::Load { queue: vec!["a".into()], start: 0 });
    h.wait_track(0);
    h.wait_blocked();
    h.send(Command::Seek(Duration::from_millis(1500)));
    h.set_allowance(u64::MAX);
    h.wait("Seeked", |e| *e == Event::Seeked(Duration::from_millis(1500)));
    h.wait_end();
    let p = h.probe.lock().unwrap();
    let after_seek = &p.flushed[1];
    let reference = spec.reference_pcm();
    let target = 66_150 + PRIMING as usize;
    let ch = usize::from(CH);
    let exp = &reference[target * ch..];
    assert_eq!(after_seek.len() / ch, (spec.valid_frames() - 66_150) as usize);
    for i in 0..4096 {
        assert!((after_seek[i] - exp[i]).abs() < 1e-4, "muestra {i}: {} vs {}", after_seek[i], exp[i]);
    }
}

#[test]
fn volume_event_and_snapshot() {
    let mut h = harness(vec![("a", TrackSpec::looped(2)), ("b", TrackSpec::looped(1))]);
    assert_eq!(h.handle.snapshot().state, PlaybackState::Stopped);
    h.send(Command::SetVolume(5.0));
    h.wait("Volume(1.0)", |e| *e == Event::Volume(1.0));
    h.send(Command::SetVolume(0.25));
    h.wait("Volume(0.25)", |e| *e == Event::Volume(0.25));
    h.set_allowance(5_000);
    h.send(Command::Load { queue: vec!["a".into(), "b".into()], start: 0 });
    h.wait_track(0);
    h.wait_blocked();
    let s = h.handle.snapshot();
    assert_eq!(s.queue, ["a", "b"]);
    assert_eq!(s.index, Some(0));
    assert_eq!(s.volume, 0.25);
    assert!(s.duration > Duration::ZERO);
    assert!(matches!(s.state, PlaybackState::Playing | PlaybackState::Buffering));
    h.set_allowance(u64::MAX);
    h.wait_end();
    let s = h.handle.snapshot();
    assert_eq!(s.state, PlaybackState::Stopped);
    assert_eq!(s.index, None);
}

#[test]
fn shutdown_and_join_waits_for_releases() {
    let ids: Vec<String> = (0..3).map(|i| format!("t{i}")).collect();
    let mut h = harness(ids.iter().map(|i| (i.as_str(), TrackSpec::looped(1))).collect());
    *h.source.release_delay.lock().unwrap() = Duration::from_millis(150);
    h.set_allowance(5_000);
    h.send(Command::Load { queue: ids, start: 0 });
    h.wait_track(0);
    h.wait_blocked();
    h.set_allowance(u64::MAX);
    let H { handle, source, _rt, .. } = h;
    handle.shutdown_and_join();
    let (p, r) = source.counts();
    assert_eq!(p, r, "prepares={p} releases={r}: shutdown_and_join debe esperar a los release");
    assert!(p >= 1);
}

#[test]
fn snapshot_exposes_stable_qids() {
    let mut h = harness(vec![("a", TrackSpec::looped(1)), ("b", TrackSpec::looped(1)), ("c", TrackSpec::looped(1))]);
    h.set_allowance(5_000);
    h.send(Command::Load { queue: vec!["a".into(), "b".into()], start: 0 });
    h.wait_track(0);
    let s = h.handle.snapshot();
    assert_eq!(s.queue_qids.len(), 2);
    assert_eq!(s.current_qid, Some(s.queue_qids[0]));
    let qa = s.queue_qids[0];
    h.send(Command::PlayNext("c".into()));
    // El motor atiende el comando al salir del `write` bloqueado: sin holgura puede quedar
    // bloqueado antes de leerlo (carrera con los 5 000 frames iniciales).
    h.set_allowance(u64::MAX);
    h.wait("QueueChanged", |e| matches!(e, Event::QueueChanged(q) if q.len() == 3));
    let s = h.handle.snapshot();
    assert_eq!(s.queue, ["a", "c", "b"]);
    assert_eq!(s.queue_qids.len(), 3);
    assert_eq!(s.current_qid, Some(qa), "insertar tras la actual no cambia su qid");
    assert_eq!(s.queue_qids[0], qa);
}

#[test]
fn snapshot_position_is_computed_on_read() {
    let mut h = harness(vec![("a", TrackSpec::looped(3))]);
    h.set_allowance(20_000);
    h.send(Command::Load { queue: vec!["a".into()], start: 0 });
    h.wait("State(Playing)", |e| matches!(e, Event::State(PlaybackState::Playing)));
    let a = h.handle.snapshot().position;
    std::thread::sleep(Duration::from_millis(100));
    let b = h.handle.snapshot().position;
    let d = b - a;
    assert!(d >= Duration::from_millis(90) && d < Duration::from_millis(250), "diferencia {d:?}");
    // En pausa la posición no avanza.
    h.send(Command::Pause);
    // El motor atiende la pausa al salir del `write` bloqueado.
    h.set_allowance(u64::MAX);
    h.wait("State(Paused)", |e| matches!(e, Event::State(PlaybackState::Paused)));
    let a = h.handle.snapshot().position;
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(h.handle.snapshot().position, a);
}

#[test]
fn shutdown_and_join_after_runtime_shutdown_does_not_wait() {
    let mut h = harness(vec![("a", TrackSpec::looped(1)), ("b", TrackSpec::looped(1))]);
    h.set_allowance(u64::MAX);
    h.send(Command::Load { queue: vec!["a".into(), "b".into()], start: 0 });
    h.wait_track(0);
    let H { handle, _rt, .. } = h;
    drop(_rt);
    let t = Instant::now();
    handle.shutdown_and_join();
    assert!(t.elapsed() < Duration::from_secs(2), "esperó {:?}", t.elapsed());
}

#[test]
fn shutdown_and_join_in_current_thread_runtime_does_not_wait() {
    let rt = tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
    let source = FakeSource::with(vec![("a", TrackSpec::looped(1))]);
    let (sink, _probe) = FakeSink::new();
    let (handle, _rx) = Engine::spawn(source, sink, rt.handle().clone());
    let elapsed = rt.block_on(async {
        handle.send(Command::Load { queue: vec!["a".into()], start: 0 });
        for _ in 0..200 {
            if handle.snapshot().index.is_some() && handle.snapshot().duration > Duration::ZERO {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let t = Instant::now();
        handle.shutdown_and_join();
        t.elapsed()
    });
    assert!(elapsed < Duration::from_secs(2), "esperó {elapsed:?}");
}

#[test]
fn shutdown_interrupts_blocked_write() {
    let h = harness(vec![("a", TrackSpec::looped(1))]);
    h.set_allowance(0);
    h.send(Command::Load { queue: vec!["a".into()], start: 0 });
    h.wait_blocked();
    let t = Instant::now();
    h.handle.clone().shutdown_and_join_until(Instant::now() + Duration::from_secs(5));
    assert!(t.elapsed() < Duration::from_millis(200), "esperó {:?}", t.elapsed());
    // Interrumpir no es un fallo de la salida.
    while let Ok(e) = h.rx.try_recv() {
        assert!(!matches!(e, Event::Error(_)), "evento inesperado: {e:?}");
    }
}

#[test]
fn shutdown_and_join_until_respects_deadline() {
    // Un sink que ignora el flag (el de por defecto) y bloquea en write: el plazo manda.
    struct Deaf(Box<dyn AudioSink>);
    impl AudioSink for Deaf {
        fn configure(&mut self, r: u32, c: u16) -> Result<(), player::output::OutputError> { self.0.configure(r, c) }
        fn write(&mut self, p: &[f32]) -> Result<(), player::sink::WriteError> { self.0.write(p) }
        fn flush(&mut self) { self.0.flush() }
        fn pause(&mut self) { self.0.pause() }
        fn resume(&mut self) { self.0.resume() }
        fn set_volume(&mut self, v: f32) { self.0.set_volume(v) }
        fn played_frames(&self) -> u64 { self.0.played_frames() }
    }
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_time().build().unwrap();
    let source = FakeSource::with(vec![("a", TrackSpec::looped(1))]);
    let (sink, probe) = FakeSink::new();
    probe.lock().unwrap().allowance = 0;
    let (handle, _rx) = Engine::spawn(source, Box::new(Deaf(sink)), rt.handle().clone());
    handle.send(Command::Load { queue: vec!["a".into()], start: 0 });
    let t0 = Instant::now();
    while !probe.lock().unwrap().blocked {
        assert!(t0.elapsed() < TIMEOUT, "no se bloqueó");
        std::thread::sleep(Duration::from_millis(1));
    }
    let t = Instant::now();
    let ok = handle.shutdown_and_join_until(Instant::now() + Duration::from_millis(150));
    assert!(!ok);
    assert!(t.elapsed() < Duration::from_millis(600), "esperó {:?}", t.elapsed());
    // Liberar el hilo bloqueado para que el runtime pueda cerrar.
    probe.lock().unwrap().allowance = u64::MAX;
}

#[test]
fn play_next_many_inserts_in_order_with_one_event() {
    let t = || TrackSpec::looped(1);
    let mut h = harness(vec![("a", t()), ("b", t()), ("c", t()), ("x", t()), ("y", t()), ("z", t())]);
    h.set_allowance(5_000);
    h.send(Command::Load { queue: vec!["a".into(), "b".into(), "c".into()], start: 0 });
    h.wait_blocked();
    h.send(Command::PlayNextMany(vec!["x".into(), "y".into(), "z".into()]));
    h.set_allowance(1024);
    h.wait("play next many", |e| matches!(e, Event::QueueChanged(q) if q.len() == 6));
    let changes: Vec<_> = h.seen.iter().filter(|e| matches!(e, Event::QueueChanged(_))).collect();
    let last = changes.last().unwrap();
    assert_eq!(**last, Event::QueueChanged(["a", "x", "y", "z", "b", "c"].iter().map(|s| s.to_string()).collect()));
    assert!(changes.iter().all(|e| !matches!(e, Event::QueueChanged(q) if q.len() > 3 && q.len() < 6)), "un solo QueueChanged: {changes:?}");
    h.set_allowance(u64::MAX);
    h.wait_end();
    assert_eq!(ids_of_track_changes(&h.seen), ["a", "x", "y", "z", "b", "c"]);
}

#[test]
fn play_next_many_with_nothing_playing_loads_and_plays() {
    let t = || TrackSpec::looped(1);
    let mut h = harness(vec![("x", t()), ("y", t())]);
    h.send(Command::PlayNextMany(vec!["x".into(), "y".into()]));
    h.wait_end();
    assert_eq!(ids_of_track_changes(&h.seen), ["x", "y"]);
}

#[test]
fn play_next_many_during_gapless_window_is_honored() {
    let spec = TrackSpec::looped(1);
    let mut h = harness(vec![("a", spec.clone()), ("b", spec.clone()), ("x", spec.clone()), ("y", spec.clone())]);
    h.probe.lock().unwrap().set_hold(true);
    h.send(Command::Load { queue: vec!["a".into(), "b".into()], start: 0 });
    h.wait_track(0);
    wait_total(&h, 2 * spec.valid_frames());
    h.send(Command::PlayNextMany(vec!["x".into(), "y".into()]));
    h.wait("QueueChanged", |e| matches!(e, Event::QueueChanged(q) if q.len() == 4));
    let deadline = Instant::now() + TIMEOUT;
    while h.probe.lock().unwrap().flushed.is_empty() {
        assert!(Instant::now() < deadline, "no se hizo flush");
        std::thread::sleep(Duration::from_millis(1));
    }
    h.probe.lock().unwrap().set_hold(false);
    h.wait_end();
    assert_eq!(ids_of_track_changes(&h.seen), ["a", "x", "y", "b"], "{:?}", h.seen);
}

/// Fuente de una sola pista MP3 silenciosa: 3 segmentos de 10 frames.
struct Mp3Source;

#[async_trait::async_trait]
impl TrackSource for Mp3Source {
    async fn prepare(&self, id: &TrackId) -> Result<PreparedTrack, SourceError> {
        let seg = Duration::from_nanos(10 * 1152 * 1_000_000_000 / 44100);
        Ok(PreparedTrack {
            id: id.clone(),
            duration: seg * 3,
            init: InitInfo::plain(Codec::Mp3, vec![], 44100, 2),
            segment_durations: vec![seg; 3],
            live: false,
            handle: Box::new(()),
        })
    }

    async fn segment(&self, _t: &PreparedTrack, _i: usize) -> Result<Vec<Vec<u8>>, SourceError> {
        Ok(silent_mp3(10).chunks(417).map(|c| c.to_vec()).collect())
    }

    async fn segment_timed(&self, t: &PreparedTrack, i: usize) -> Result<SegmentData, SourceError> {
        Ok(SegmentData { frames: self.segment(t, i).await?, start_time: None, title: None })
    }

    async fn release(&self, _t: PreparedTrack) {}
}

#[test]
fn plays_mp3_track() {
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_time().build().unwrap();
    let (sink, probe) = FakeSink::new();
    let cfg = EngineConfig { backoff: [Duration::from_millis(1); 3], ..EngineConfig::default() };
    let (handle, rx) = Engine::spawn_with_config(Arc::new(Mp3Source), sink, rt.handle().clone(), cfg);
    handle.send(Command::Load { queue: vec!["m".into()], start: 0 });
    let mut seen = Vec::new();
    let (mut changed, mut ended) = (false, false);
    let deadline = Instant::now() + TIMEOUT;
    while !ended {
        let left = deadline.saturating_duration_since(Instant::now());
        let e = rx.recv_timeout(left).unwrap_or_else(|_| panic!("timeout; eventos: {seen:?}"));
        seen.push(e.clone());
        match e {
            Event::TrackChanged { .. } => changed = true,
            Event::EndOfQueue => {
                assert!(changed, "EndOfQueue sin TrackChanged: {seen:?}");
                ended = true;
            }
            Event::Error { .. } => panic!("error de reproducción: {seen:?}"),
            _ => {}
        }
    }
    let total = probe.lock().unwrap().total_frames;
    assert!(total >= 25 * 1152, "total = {total}");
}

#[test]
fn load_at_starts_at_position() {
    // Pista de ~30 s: el fixture repetido hasta pasar de 30 s.
    let one = TrackSpec::looped(1).valid_frames();
    let loops = (30 * u64::from(SR)).div_ceil(one) as usize;
    let spec = TrackSpec::looped(loops);
    assert!(spec.valid_frames() >= 30 * u64::from(SR));
    let mut h = harness(vec![("a", spec)]);
    h.set_allowance(10_000);
    h.send(Command::LoadAt { queue: vec!["a".into()], start: 0, position: Duration::from_secs(12) });
    h.wait_track(0);
    h.wait_blocked();
    // Con el sink lleno el motor no emite `Position`; la instantánea la calcula al leer.
    let p = h.handle.snapshot().position;
    assert!(p >= Duration::from_secs(12) && p < Duration::from_secs(13), "posición inicial {p:?}");
    while let Ok(e) = h.rx.try_recv() {
        h.seen.push(e);
    }
    assert!(!h.seen.iter().any(|e| matches!(e, Event::Seeked(_))), "no debe emitir Seeked: {:?}", h.seen);
}

// ---------------------------------------------------------------- en directo

fn live_harness(spec: TrackSpec) -> H {
    harness(vec![("r", spec.live())])
}

#[test]
fn live_track_plays_beyond_segment_durations() {
    let mut h = live_harness(TrackSpec::looped(1));
    h.send(Command::Load { queue: vec!["r".into()], start: 0 });
    h.wait_track(0);
    // Con un solo valor en `segment_durations`, deben consumirse muchos más segmentos.
    let want = 5 * SEG_FRAMES as u64 * 1024;
    let deadline = Instant::now() + TIMEOUT;
    while h.total() < want {
        assert!(Instant::now() < deadline, "solo sonaron {} frames", h.total());
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(h.source.attempts("r", 5) >= 1, "no se pidió el segmento 5");
    assert!(!h.seen.iter().any(|e| matches!(e, Event::EndOfQueue | Event::Error(_))), "{:?}", h.seen);
}

#[test]
fn live_seek_is_ignored() {
    let mut h = live_harness(TrackSpec::looped(1));
    h.set_allowance(50_000);
    h.send(Command::Load { queue: vec!["r".into()], start: 0 });
    h.wait_track(0);
    h.wait_blocked();
    h.send(Command::Seek(Duration::from_secs(30)));
    std::thread::sleep(Duration::from_millis(300));
    while let Ok(e) = h.rx.try_recv() {
        h.seen.push(e);
    }
    assert!(!h.seen.iter().any(|e| matches!(e, Event::Seeked(_))), "{:?}", h.seen);
    assert!(h.handle.snapshot().position < Duration::from_secs(5));
    assert!(h.probe.lock().unwrap().flushed.is_empty(), "el seek no debe vaciar la salida");
}

#[test]
fn live_resume_reprepares() {
    let mut h = live_harness(TrackSpec::looped(1));
    h.set_allowance(20_000);
    h.send(Command::Load { queue: vec!["r".into()], start: 0 });
    h.wait_blocked();
    h.send(Command::Pause);
    h.set_allowance(u64::MAX);
    h.wait("Paused", |e| matches!(e, Event::State(PlaybackState::Paused)));
    assert_eq!(h.source.counts().0, 1);
    h.send(Command::Play);
    h.wait("Playing", |e| matches!(e, Event::State(PlaybackState::Playing)));
    let (pre, _) = h.source.counts();
    assert_eq!(pre, 2, "debe volver a preparar la pista");
    assert!(h.source.attempts("r", 0) >= 2, "el segmento 0 debe pedirse otra vez");
    let deadline = Instant::now() + TIMEOUT;
    while h.source.counts().1 < 1 {
        assert!(Instant::now() < deadline, "la pista anterior no se liberó");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn stream_title_event_emitted() {
    let mut h = live_harness(TrackSpec::looped(1).with_title_at(1, "A - B"));
    h.send(Command::Load { queue: vec!["r".into()], start: 0 });
    let e = h.wait("StreamTitle", |e| matches!(e, Event::StreamTitle { .. }));
    assert_eq!(e, Event::StreamTitle { id: "r".into(), title: "A - B".into() });
}

#[test]
fn stream_title_in_first_segment_follows_track_changed() {
    let mut h = live_harness(TrackSpec::looped(1).with_title_at(0, "A - B"));
    h.send(Command::Load { queue: vec!["r".into()], start: 0 });
    h.wait("StreamTitle", |e| matches!(e, Event::StreamTitle { .. }));
    let tc = h.seen.iter().position(|e| matches!(e, Event::TrackChanged { .. }));
    let st = h.seen.iter().position(|e| matches!(e, Event::StreamTitle { .. }));
    assert!(tc.is_some() && tc < st, "el título debe ir después de TrackChanged: {:?}", h.seen);

    // Tras pausar y reanudar (re-prepare) ocurre lo mismo.
    h.send(Command::Pause);
    h.wait("Paused", |e| matches!(e, Event::State(PlaybackState::Paused)));
    h.seen.clear();
    h.send(Command::Play);
    h.wait("StreamTitle", |e| matches!(e, Event::StreamTitle { .. }));
    let tc = h.seen.iter().position(|e| matches!(e, Event::TrackChanged { .. }));
    let st = h.seen.iter().position(|e| matches!(e, Event::StreamTitle { .. }));
    assert!(tc.is_some() && tc < st, "tras reanudar: {:?}", h.seen);
}

#[test]
fn live_segment_failure_is_not_retried_by_engine() {
    let mut h = live_harness(TrackSpec::looped(1).failing_segment(0));
    h.send(Command::Load { queue: vec!["r".into()], start: 0 });
    h.wait("Error", |e| matches!(e, Event::Error { .. }));
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(h.source.attempts("r", 0), 1, "la fuente en directo ya gestiona sus reconexiones");
}

#[test]
fn live_decode_error_skips_frame() {
    let mut spec = TrackSpec::looped(1).live();
    spec.frames[3] = vec![0xFF; 3];
    let mut h = live_harness(spec);
    h.send(Command::Load { queue: vec!["r".into()], start: 0 });
    h.wait_track(0);
    let want = 3 * SEG_FRAMES as u64 * 1024;
    let deadline = Instant::now() + TIMEOUT;
    while h.total() < want {
        assert!(Instant::now() < deadline, "solo sonaron {} frames", h.total());
        std::thread::sleep(Duration::from_millis(5));
    }
    while let Ok(e) = h.rx.try_recv() {
        h.seen.push(e);
    }
    assert!(!h.seen.iter().any(|e| matches!(e, Event::Error { .. })), "{:?}", h.seen);
}

#[test]
fn track_changed_reports_live() {
    let mut h = harness(vec![("r", TrackSpec::looped(1).live()), ("a", TrackSpec::looped(1))]);
    h.send(Command::Load { queue: vec!["r".into()], start: 0 });
    let e = h.wait("TrackChanged", |e| matches!(e, Event::TrackChanged { .. }));
    assert!(matches!(e, Event::TrackChanged { live: true, duration, .. } if duration.is_zero()), "{e:?}");
    assert!(h.handle.snapshot().live);
    h.send(Command::Load { queue: vec!["a".into()], start: 0 });
    let e = h.wait("TrackChanged", |e| matches!(e, Event::TrackChanged { .. }));
    assert!(matches!(e, Event::TrackChanged { live: false, .. }), "{e:?}");
}
