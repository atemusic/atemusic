//! Tests de integración sobre un bus D-Bus privado (nunca el de sesión del usuario).
#![allow(dead_code)]

use mpris::{IdOnly, MetadataSource, MprisServer, TrackInfo};
use player::engine::{Command, Engine, EngineHandle, Event, PlaybackState, RepeatMode};
use player::test_support::fakes::{FakeSink, FakeSource, Probe, TrackSpec};
use std::io::{BufRead, BufReader};
use std::process::{Child, Command as Proc, Stdio};
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::{Duration, Instant};
use zbus::zvariant::{ObjectPath, OwnedValue};
use zbus::{connection, Connection, Proxy};

const ROOT: &str = "org.mpris.MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const PATH: &str = "/org/mpris/MediaPlayer2";
const NAME: &str = "org.mpris.MediaPlayer2.atemusic";

struct Bus {
    child: Child,
    addr: String,
}

impl Bus {
    fn start() -> Bus {
        let mut child = Proc::new("dbus-daemon")
            .args(["--session", "--print-address", "--nofork"])
            .stdout(Stdio::piped())
            .spawn()
            .expect("dbus-daemon instalado");
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).unwrap();
        Bus { child, addr: line.trim().to_string() }
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct Fixture {
    bus: Bus,
    handle: EngineHandle,
    rx: Receiver<Event>,
    probe: Probe,
    server: MprisServer,
    client: Connection,
}

async fn fixture_with(meta: Arc<dyn MetadataSource>) -> Fixture {
    let bus = Bus::start();
    let source = FakeSource::with(vec![
        ("a", TrackSpec::looped(30)),
        ("b", TrackSpec::looped(30)),
        ("c", TrackSpec::looped(30)),
    ]);
    let (sink, probe) = FakeSink::new();
    // Limita lo que consume el sink para que la pista no termine sola.
    probe.lock().unwrap().allowance = 30_000;
    let (handle, rx) = Engine::spawn(source, sink, tokio::runtime::Handle::current());
    let server = MprisServer::start_on(handle.clone(), meta, Some(&bus.addr)).await.unwrap();
    let client = connection::Builder::address(bus.addr.as_str()).unwrap().build().await.unwrap();
    Fixture { bus, handle, rx, probe, server, client }
}

async fn fixture() -> Fixture {
    fixture_with(Arc::new(IdOnly)).await
}

impl Fixture {
    async fn proxy(&self, iface: &'static str) -> Proxy<'_> {
        // Sin caché de propiedades: el valor cacheado se actualiza con una señal asíncrona.
        zbus::proxy::Builder::new(&self.client)
            .destination(NAME)
            .unwrap()
            .path(PATH)
            .unwrap()
            .interface(iface)
            .unwrap()
            .cache_properties(zbus::proxy::CacheProperties::No)
            .build()
            .await
            .unwrap()
    }

    /// Reenvía eventos del motor al servidor hasta que se cumple `f`.
    fn pump(&self, what: &str, mut f: impl FnMut(&Event) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let ev = self.rx.recv_timeout(left).unwrap_or_else(|_| panic!("timeout esperando {what}"));
            self.server.on_event(&ev);
            if f(&ev) {
                return;
            }
        }
    }

    fn load_playing(&self) {
        self.handle.send(Command::Load { queue: vec!["a".into(), "b".into(), "c".into()], start: 0 });
        self.pump("Playing", |e| matches!(e, Event::State(PlaybackState::Playing)));
    }
}

async fn status(p: &Proxy<'_>) -> String {
    p.get_property("PlaybackStatus").await.unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn play_pause_via_dbus() {
    let f = fixture().await;
    f.load_playing();
    assert_eq!(status(&f.proxy(PLAYER).await).await, "Playing");
    f.proxy(PLAYER).await.call_method("PlayPause", &()).await.unwrap();
    f.pump("Paused", |e| matches!(e, Event::State(PlaybackState::Paused)));
    assert_eq!(f.handle.snapshot().state, PlaybackState::Paused);
    assert_eq!(status(&f.proxy(PLAYER).await).await, "Paused");
}

#[tokio::test(flavor = "multi_thread")]
async fn next_via_dbus() {
    let f = fixture().await;
    f.load_playing();
    let p = f.proxy(PLAYER).await;
    assert!(p.get_property::<bool>("CanGoNext").await.unwrap());
    assert!(!p.get_property::<bool>("CanGoPrevious").await.unwrap());
    p.call_method("Next", &()).await.unwrap();
    f.pump("TrackChanged 1", |e| matches!(e, Event::TrackChanged { index: 1, .. }));
    assert_eq!(f.handle.snapshot().index, Some(1));
    let m: std::collections::HashMap<String, OwnedValue> = p.get_property("Metadata").await.unwrap();
    let id: ObjectPath = m["mpris:trackid"].try_clone().unwrap().try_into().unwrap();
    let qid = f.handle.snapshot().current_qid.unwrap();
    assert_eq!(id.as_str(), format!("/org/atemusic/track/{qid}"));
}

async fn trackid(p: &Proxy<'_>) -> String {
    let m: std::collections::HashMap<String, OwnedValue> = p.get_property("Metadata").await.unwrap();
    let id: ObjectPath = m["mpris:trackid"].try_clone().unwrap().try_into().unwrap();
    id.to_string()
}

#[tokio::test(flavor = "multi_thread")]
async fn play_next_before_current_keeps_trackid() {
    let f = fixture().await;
    f.load_playing();
    let p = f.proxy(PLAYER).await;
    let before = trackid(&p).await;
    // Insertar tras la actual y mover la actual no cambia su qid.
    f.handle.send(Command::PlayNext("c".into()));
    f.pump("QueueChanged", |e| matches!(e, Event::QueueChanged(q) if q.len() == 4));
    f.handle.send(Command::Move { from: 0, to: 2 });
    f.pump("QueueChanged", |e| matches!(e, Event::QueueChanged(q) if q[2] == "a"));
    assert_eq!(trackid(&p).await, before);
}

#[tokio::test(flavor = "multi_thread")]
async fn rate_is_fixed_at_one() {
    let f = fixture().await;
    let p = f.proxy(PLAYER).await;
    assert_eq!(p.get_property::<f64>("Rate").await.unwrap(), 1.0);
    assert_eq!(p.get_property::<f64>("MinimumRate").await.unwrap(), 1.0);
    assert_eq!(p.get_property::<f64>("MaximumRate").await.unwrap(), 1.0);
    let _ = p.set_property("Rate", 2.0f64).await;
    assert_eq!(p.get_property::<f64>("Rate").await.unwrap(), 1.0);
}

#[tokio::test(flavor = "multi_thread")]
async fn set_position_ignores_stale_trackid() {
    let f = fixture().await;
    f.load_playing();
    let p = f.proxy(PLAYER).await;
    let stale = ObjectPath::try_from("/org/atemusic/track/999999").unwrap();
    p.call_method("SetPosition", &(stale, 5_000_000i64)).await.unwrap();
    let cur = ObjectPath::try_from(trackid(&p).await).unwrap();
    // Negativa o mayor que la duración: no hace nada.
    p.call_method("SetPosition", &(cur.clone(), -1i64)).await.unwrap();
    p.call_method("SetPosition", &(cur.clone(), i64::MAX)).await.unwrap();
    p.call_method("SetPosition", &(cur, 1_000_000i64)).await.unwrap();
    // Solo la llamada con el trackid actual produce un Seeked.
    let mut seeks = Vec::new();
    f.pump("Seeked", |e| {
        if let Event::Seeked(d) = e {
            seeks.push(*d);
            true
        } else {
            false
        }
    });
    assert_eq!(seeks, vec![Duration::from_secs(1)]);
}

#[tokio::test(flavor = "multi_thread")]
async fn seeked_signal_on_seek() {
    use futures_util_free::next_signal;
    let f = fixture().await;
    f.load_playing();
    let p = f.proxy(PLAYER).await;
    let mut stream = p.receive_signal("Seeked").await.unwrap();
    p.call_method("Seek", &(2_000_000i64,)).await.unwrap();
    f.pump("Seeked", |e| matches!(e, Event::Seeked(_)));
    let pos: i64 = next_signal(&mut stream).await.body().deserialize().unwrap();
    assert!(pos >= 2_000_000, "pos {pos}");
}

#[tokio::test(flavor = "multi_thread")]
async fn seek_beyond_end() {
    let f = fixture().await;
    f.load_playing();
    let p = f.proxy(PLAYER).await;
    let before = trackid(&p).await;
    p.call_method("Seek", &(i64::MAX / 2,)).await.unwrap();
    f.pump("TrackChanged 1", |e| matches!(e, Event::TrackChanged { index: 1, .. }));
    assert_ne!(trackid(&p).await, before, "debe pasar a la siguiente pista");
    p.call_method("Seek", &(i64::MIN / 2,)).await.unwrap();
    // El servidor sigue respondiendo.
    let _ = status(&p).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn metadata_updates_when_available() {
    struct Late(std::sync::atomic::AtomicBool);
    impl MetadataSource for Late {
        fn meta(&self, _id: &str) -> Option<TrackInfo> {
            self.0.load(std::sync::atomic::Ordering::SeqCst).then(|| TrackInfo {
                title: "Titulo".into(),
                artist: "Artista".into(),
                album: "Album".into(),
                art_url: None,
            })
        }
    }
    let late = Arc::new(Late(Default::default()));
    let f = fixture_with(late.clone()).await;
    f.load_playing();
    let p = f.proxy(PLAYER).await;
    let m: std::collections::HashMap<String, OwnedValue> = p.get_property("Metadata").await.unwrap();
    assert!(m.contains_key("mpris:trackid") && m.contains_key("mpris:length"));
    assert!(!m.contains_key("xesam:title"));
    late.0.store(true, std::sync::atomic::Ordering::SeqCst);
    f.server.refresh_metadata();
    // La señal PropertiesChanged es asíncrona: se espera a que llegue.
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let m: std::collections::HashMap<String, OwnedValue> = p.get_property("Metadata").await.unwrap();
        if m.contains_key("xesam:title") {
            break;
        }
        assert!(Instant::now() < deadline, "los metadatos no se actualizaron");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn root_interface_identity() {
    let f = fixture().await;
    let r = f.proxy(ROOT).await;
    assert_eq!(r.get_property::<String>("Identity").await.unwrap(), "atemusic");
    assert_eq!(r.get_property::<String>("DesktopEntry").await.unwrap(), "atemusic");
}

#[tokio::test(flavor = "multi_thread")]
async fn second_instance_uses_suffix() {
    let f = fixture().await;
    let second = MprisServer::start_on(f.handle.clone(), Arc::new(IdOnly), Some(&f.bus.addr)).await.unwrap();
    let expected = format!("{NAME}.instance{}", std::process::id());
    assert_eq!(second.bus_name(), expected);
    assert_eq!(f.server.bus_name(), NAME);
    let p = Proxy::new(&f.client, expected.as_str(), PATH, ROOT).await.unwrap();
    assert_eq!(p.get_property::<String>("Identity").await.unwrap(), "atemusic");
}

#[tokio::test(flavor = "multi_thread")]
async fn no_session_bus_is_non_fatal() {
    // Toca el entorno del proceso: serializado y restaurado al terminar.
    static ENV: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _g = ENV.lock().await;
    let source = FakeSource::with(vec![]);
    let (sink, _probe) = FakeSink::new();
    let (handle, _rx) = Engine::spawn(source, sink, tokio::runtime::Handle::current());
    let old = std::env::var_os("DBUS_SESSION_BUS_ADDRESS");
    std::env::set_var("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent/atemusic-bus");
    let r = MprisServer::start(handle.clone(), Arc::new(IdOnly)).await;
    match old {
        Some(v) => std::env::set_var("DBUS_SESSION_BUS_ADDRESS", v),
        None => std::env::remove_var("DBUS_SESSION_BUS_ADDRESS"),
    }
    assert!(r.is_err(), "sin bus, start debe devolver Err sin entrar en pánico");
    // El motor sigue funcionando.
    handle.send(Command::Stop);
    let _ = handle.snapshot();
}

/// Utilidad mínima para leer una señal sin depender de `futures-util`.
mod futures_util_free {
    use std::future::poll_fn;
    use std::pin::Pin;
    use std::task::Poll;
    use zbus::proxy::SignalStream;

    pub async fn next_signal<'a>(s: &mut SignalStream<'a>) -> zbus::Message {
        tokio::time::timeout(
            std::time::Duration::from_secs(10),
            poll_fn(|cx| {
                use zbus::export::futures_core::Stream;
                match Pin::new(&mut *s).poll_next(cx) {
                    Poll::Ready(m) => Poll::Ready(m.expect("señal")),
                    Poll::Pending => Poll::Pending,
                }
            }),
        )
        .await
        .expect("timeout esperando señal")
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn loop_status_and_shuffle_follow_snapshot() {
    let f = fixture().await;
    let p = f.proxy(PLAYER).await;
    assert_eq!(p.get_property::<String>("LoopStatus").await.unwrap(), "None");
    assert!(!p.get_property::<bool>("Shuffle").await.unwrap());
    f.handle.send(Command::SetRepeat(RepeatMode::All));
    f.handle.send(Command::SetShuffle(true));
    f.pump("Shuffle", |e| matches!(e, Event::Shuffle(true)));
    assert_eq!(p.get_property::<String>("LoopStatus").await.unwrap(), "Playlist");
    assert!(p.get_property::<bool>("Shuffle").await.unwrap());
}

#[tokio::test(flavor = "multi_thread")]
async fn set_loop_status_and_shuffle_via_dbus() {
    let f = fixture().await;
    let p = f.proxy(PLAYER).await;
    p.set_property("LoopStatus", "Track").await.unwrap();
    f.pump("Repeat One", |e| matches!(e, Event::Repeat(RepeatMode::One)));
    assert_eq!(f.handle.snapshot().repeat, RepeatMode::One);
    p.set_property("Shuffle", true).await.unwrap();
    f.pump("Shuffle", |e| matches!(e, Event::Shuffle(true)));
    assert!(f.handle.snapshot().shuffle);
    // Un valor desconocido se ignora.
    let _ = p.set_property("LoopStatus", "Bogus").await;
    assert_eq!(f.handle.snapshot().repeat, RepeatMode::One);
}

#[tokio::test(flavor = "multi_thread")]
async fn properties_changed_for_shuffle_and_loop_status() {
    use futures_util_free::next_signal;
    type Changed = (String, std::collections::HashMap<String, OwnedValue>, Vec<String>);
    let f = fixture().await;
    let props = f.proxy("org.freedesktop.DBus.Properties").await;
    let mut stream = props.receive_signal("PropertiesChanged").await.unwrap();
    f.handle.send(Command::SetShuffle(true));
    f.pump("Shuffle", |e| matches!(e, Event::Shuffle(true)));
    // Cada propiedad llega en su propia señal, sin refrescar el estado completo.
    loop {
        let m = next_signal(&mut stream).await;
        let (_, changed, _): Changed = m.body().deserialize().unwrap();
        if changed.contains_key("Shuffle") {
            assert_eq!(changed.len(), 1, "{:?}", changed.keys().collect::<Vec<_>>());
            break;
        }
    }
    f.handle.send(Command::SetRepeat(RepeatMode::One));
    f.pump("Repeat", |e| matches!(e, Event::Repeat(RepeatMode::One)));
    loop {
        let m = next_signal(&mut stream).await;
        let (_, changed, _): Changed = m.body().deserialize().unwrap();
        if changed.contains_key("LoopStatus") {
            assert_eq!(changed.len(), 1, "{:?}", changed.keys().collect::<Vec<_>>());
            break;
        }
    }
}
