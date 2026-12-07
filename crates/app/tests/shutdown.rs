use std::sync::Arc;
use std::time::{Duration, Instant};

use am_api::AppleMusicClient;
use am_auth::{UserSession, WebTokenProvider};
use app::runtime::Services;
use app::shutdown::{shutdown, shutdown_shared};
use mpris::{IdOnly, MprisServer};
use std::io::{BufRead, BufReader};
use std::process::{Child, Command as Proc, Stdio};
use library::Library;
use player::engine::{Command, Engine};
use player::test_support::fakes::{FakeSink, FakeSource, TrackSpec};

fn services(with_engine: bool) -> (Services, tempfile::TempDir) {
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let http = am_api::http_client();
    let api = Arc::new(AppleMusicClient::new(
        http.clone(),
        Arc::new(WebTokenProvider::new(http)),
        UserSession { media_user_token: "x".into() },
    ));
    let dir = tempfile::tempdir().unwrap();
    let cache = Arc::new(cache::Cache::open(dir.path()).unwrap());
    let lib = Library::new(api.clone(), cache.clone(), "us".into(), rt.handle().clone());
    let engine = with_engine.then(|| {
        let source = FakeSource::with(vec![("a", TrackSpec::looped(50))]);
        let (sink, _probe) = FakeSink::new();
        Engine::spawn(source, sink, rt.handle().clone())
    });
    if let Some((h, _)) = &engine {
        h.send(Command::Load { queue: vec!["a".into()], start: 0 });
        for _ in 0..100 {
            if h.snapshot().duration > Duration::ZERO {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    let podcasts = std::sync::Arc::new(podcasts::Podcasts::new(
        std::sync::Arc::new(podcasts::store::Store::open_in_memory().unwrap()),
        reqwest::Client::new(),
    ));
    let radio = std::sync::Arc::new(radio::Radio::new(std::sync::Arc::new(radio::store::Store::open_in_memory().unwrap()), reqwest::Client::new()));
    (Services::from_parts(rt, api, lib, cache, engine, None, None, podcasts, None, radio, None), dir)
}

#[test]
fn shutdown_completes_under_2s() {
    let (s, _d) = services(true);
    let t = Instant::now();
    let r = shutdown(s, None, Duration::from_secs(2));
    assert!(r.engine_joined);
    assert!(t.elapsed() < Duration::from_secs(2), "{:?}", t.elapsed());
}

#[test]
fn shutdown_without_engine_is_fine() {
    let (s, _d) = services(false);
    let r = shutdown(s, None, Duration::from_secs(2));
    assert!(r.engine_joined);
}

/// `dbus-daemon` privado: nunca se toca el bus de sesión del usuario.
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

    fn name_owned(&self, name: &str) -> bool {
        let out = Proc::new("dbus-send")
            .args(["--print-reply", "--dest=org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus.NameHasOwner"])
            .arg(format!("string:{name}"))
            .env("DBUS_SESSION_BUS_ADDRESS", &self.addr)
            .output()
            .expect("dbus-send instalado");
        String::from_utf8_lossy(&out.stdout).contains("boolean true")
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn shutdown_shared_stops_engine_and_leaves_the_bus() {
    const NAME: &str = "org.mpris.MediaPlayer2.atemusic";
    let bus = Bus::start();
    let (s, _d) = services(true);
    let engine = s.engine.clone().expect("motor");
    let server = s.rt.block_on(MprisServer::start_on(engine, Arc::new(IdOnly), Some(&bus.addr))).expect("MPRIS en el bus privado");
    assert!(bus.name_owned(NAME), "MPRIS debe estar en el bus antes del apagado");

    let t = Instant::now();
    // Lo que usa la ventana: sin consumir `Services`.
    let r = shutdown_shared(&s, Some(server), Duration::from_secs(2));
    assert!(r.engine_joined);
    assert!(t.elapsed() < Duration::from_secs(2), "{:?}", t.elapsed());
    assert!(!bus.name_owned(NAME), "MPRIS debe haber salido del bus");
}
