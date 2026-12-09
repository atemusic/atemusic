//! Servidor D-Bus `org.mpris.MediaPlayer2.*` sobre zbus, conectado al motor.

use crate::map;
use crate::MetadataSource;
use player::engine::{Command, EngineHandle, Event};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};
use zbus::fdo::{RequestNameFlags, RequestNameReply};
use zbus::object_server::{InterfaceRef, SignalEmitter};
use zbus::zvariant::{ObjectPath, OwnedValue};
use zbus::{connection, interface, Connection};

const BASE_NAME: &str = "org.mpris.MediaPlayer2.atemusic";
const OBJECT_PATH: &str = "/org/mpris/MediaPlayer2";

#[derive(Debug, thiserror::Error)]
pub enum MprisError {
    #[error("D-Bus: {0}")]
    Bus(#[from] zbus::Error),
}

struct Root;

#[interface(name = "org.mpris.MediaPlayer2")]
impl Root {
    fn raise(&self) {}
    fn quit(&self) {}

    #[zbus(property)]
    fn can_quit(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn can_raise(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn has_track_list(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn identity(&self) -> String {
        "atemusic".into()
    }
    #[zbus(property)]
    fn desktop_entry(&self) -> String {
        "atemusic".into()
    }
    #[zbus(property)]
    fn supported_uri_schemes(&self) -> Vec<String> {
        Vec::new()
    }
    #[zbus(property)]
    fn supported_mime_types(&self) -> Vec<String> {
        Vec::new()
    }
}

struct Player {
    engine: EngineHandle,
    meta: Arc<dyn MetadataSource>,
    /// Título del stream en directo: `(id de la pista, título)`. Se reinicia en `TrackChanged`.
    stream_title: Arc<Mutex<Option<(String, String)>>>,
}

impl Player {
    fn has_queue(&self) -> bool {
        !self.engine.snapshot().queue.is_empty()
    }
}

#[interface(name = "org.mpris.MediaPlayer2.Player")]
impl Player {
    fn next(&self) {
        self.engine.send(Command::Next);
    }
    fn previous(&self) {
        self.engine.send(Command::Previous);
    }
    fn pause(&self) {
        self.engine.send(Command::Pause);
    }
    fn play_pause(&self) {
        self.engine.send(Command::TogglePause);
    }
    fn stop(&self) {
        self.engine.send(Command::Stop);
    }
    fn play(&self) {
        self.engine.send(Command::Play);
    }

    fn seek(&self, offset: i64) {
        let s = self.engine.snapshot();
        if s.live {
            return;
        }
        let target = map::seek_target(map::micros(s.position), offset, map::micros(s.duration));
        self.engine.send(Command::Seek(Duration::from_micros(target as u64)));
    }

    fn set_position(&self, track_id: ObjectPath<'_>, position: i64) {
        let s = self.engine.snapshot();
        if map::current_track_path(&s).as_deref() != Some(track_id.as_str()) {
            return;
        }
        // Según la spec, fuera de 0..=duración no se hace nada.
        if s.live || position < 0 || position > map::micros(s.duration) {
            return;
        }
        self.engine.send(Command::Seek(Duration::from_micros(position as u64)));
    }

    fn open_uri(&self, _uri: String) {}

    #[zbus(signal)]
    async fn seeked(emitter: &SignalEmitter<'_>, position: i64) -> zbus::Result<()>;

    #[zbus(property)]
    fn playback_status(&self) -> String {
        map::playback_status(self.engine.snapshot().state).into()
    }
    #[zbus(property)]
    fn loop_status(&self) -> String {
        map::loop_status(self.engine.snapshot().repeat).into()
    }
    /// Los valores desconocidos se ignoran.
    #[zbus(property)]
    fn set_loop_status(&self, v: String) {
        if let Some(m) = map::parse_loop_status(&v) {
            self.engine.send(Command::SetRepeat(m));
        }
    }
    #[zbus(property)]
    fn rate(&self) -> f64 {
        1.0
    }
    /// Solo se admite la velocidad normal; cualquier otro valor se ignora.
    #[zbus(property)]
    fn set_rate(&self, _rate: f64) {}
    #[zbus(property)]
    fn shuffle(&self) -> bool {
        self.engine.snapshot().shuffle
    }
    #[zbus(property)]
    fn set_shuffle(&self, v: bool) {
        self.engine.send(Command::SetShuffle(v));
    }
    #[zbus(property)]
    fn metadata(&self) -> HashMap<String, OwnedValue> {
        let s = self.engine.snapshot();
        let cur = s.index.and_then(|i| s.queue.get(i));
        let mut info = cur.and_then(|id| self.meta.meta(id));
        if let (Some(id), Some(i)) = (cur, info.take()) {
            let st = self.stream_title.lock().unwrap_or_else(|p| p.into_inner());
            info = Some(match st.as_ref() {
                Some((sid, t)) if sid == id => map::with_stream_title(i, t),
                _ => i,
            });
        }
        map::metadata(&s, info.as_ref()).into_iter().collect()
    }
    #[zbus(property)]
    fn volume(&self) -> f64 {
        f64::from(self.engine.snapshot().volume)
    }
    #[zbus(property)]
    fn set_volume(&self, v: f64) {
        self.engine.send(Command::SetVolume(v.clamp(0.0, 1.0) as f32));
    }
    #[zbus(property(emits_changed_signal = "false"))]
    fn position(&self) -> i64 {
        map::micros(self.engine.snapshot().position)
    }
    #[zbus(property)]
    fn minimum_rate(&self) -> f64 {
        1.0
    }
    #[zbus(property)]
    fn maximum_rate(&self) -> f64 {
        1.0
    }
    #[zbus(property)]
    fn can_go_next(&self) -> bool {
        let s = self.engine.snapshot();
        s.index.is_some_and(|i| i + 1 < s.queue.len())
    }
    #[zbus(property)]
    fn can_go_previous(&self) -> bool {
        self.engine.snapshot().index.is_some_and(|i| i > 0)
    }
    #[zbus(property)]
    fn can_play(&self) -> bool {
        self.has_queue()
    }
    #[zbus(property)]
    fn can_pause(&self) -> bool {
        self.has_queue()
    }
    #[zbus(property)]
    fn can_seek(&self) -> bool {
        map::can_seek(&self.engine.snapshot())
    }
    #[zbus(property(emits_changed_signal = "const"))]
    fn can_control(&self) -> bool {
        true
    }
}

enum Notice {
    /// Cambió el estado, la pista, la cola o los metadatos.
    State,
    Volume,
    Shuffle,
    LoopStatus,
    Seeked(i64),
}

pub struct MprisServer {
    conn: Connection,
    name: String,
    tx: UnboundedSender<Notice>,
    stream_title: Arc<Mutex<Option<(String, String)>>>,
    _task: tokio::task::JoinHandle<()>,
}

async fn notify(iface: &InterfaceRef<Player>, n: Notice) -> zbus::Result<()> {
    let em = iface.signal_emitter();
    match n {
        Notice::Seeked(p) => Player::seeked(em, p).await?,
        Notice::Volume => iface.get().await.volume_changed(em).await?,
        Notice::Shuffle => iface.get().await.shuffle_changed(em).await?,
        Notice::LoopStatus => iface.get().await.loop_status_changed(em).await?,
        Notice::State => {
            let p = iface.get().await;
            p.playback_status_changed(em).await?;
            p.metadata_changed(em).await?;
            p.can_go_next_changed(em).await?;
            p.can_go_previous_changed(em).await?;
            p.can_play_changed(em).await?;
            p.can_pause_changed(em).await?;
            p.can_seek_changed(em).await?;
        }
    }
    Ok(())
}

impl MprisServer {
    /// Publica el servidor en el bus de sesión (`DBUS_SESSION_BUS_ADDRESS`).
    pub async fn start(engine: EngineHandle, meta: Arc<dyn MetadataSource>) -> Result<MprisServer, MprisError> {
        Self::start_on(engine, meta, None).await
    }

    /// Como `start`, pero en el bus de la dirección dada (para tests con un bus privado).
    pub async fn start_on(
        engine: EngineHandle,
        meta: Arc<dyn MetadataSource>,
        address: Option<&str>,
    ) -> Result<MprisServer, MprisError> {
        let builder = match address {
            Some(a) => connection::Builder::address(a)?,
            None => connection::Builder::session()?,
        };
        let stream_title = Arc::new(Mutex::new(None));
        let conn = builder
            .serve_at(OBJECT_PATH, Root)?
            .serve_at(OBJECT_PATH, Player { engine, meta, stream_title: stream_title.clone() })?
            .build()
            .await?;
        let name = request_name(&conn).await?;
        let iface = conn.object_server().interface::<_, Player>(OBJECT_PATH).await?;
        let (tx, mut rx) = unbounded_channel::<Notice>();
        let task = tokio::spawn(async move {
            while let Some(n) = rx.recv().await {
                let _ = notify(&iface, n).await;
            }
        });
        Ok(MprisServer { conn, name, tx, stream_title, _task: task })
    }

    /// Nombre con el que quedó registrado en el bus.
    pub fn bus_name(&self) -> &str {
        &self.name
    }

    pub fn connection(&self) -> &Connection {
        &self.conn
    }

    /// El dueño reenvía cada evento del motor.
    pub fn on_event(&self, ev: &Event) {
        let mut st = self.stream_title.lock().unwrap_or_else(|p| p.into_inner());
        match ev {
            Event::TrackChanged { .. } => *st = None,
            Event::StreamTitle { id, title } => *st = Some((id.clone(), title.clone())),
            _ => {}
        }
        drop(st);
        let n = match ev {
            Event::Seeked(d) => Notice::Seeked(map::micros(*d)),
            Event::Volume(_) => Notice::Volume,
            Event::Shuffle(_) => Notice::Shuffle,
            Event::Repeat(_) => Notice::LoopStatus,
            Event::State(_)
            | Event::TrackChanged { .. }
            | Event::QueueChanged(_)
            | Event::EndOfQueue
            | Event::StreamTitle { .. } => Notice::State,
            Event::Position(_) | Event::Error(_) => return,
        };
        let _ = self.tx.send(n);
    }

    /// Llegaron metadatos nuevos de la pista actual.
    pub fn refresh_metadata(&self) {
        let _ = self.tx.send(Notice::State);
    }
}

impl Drop for MprisServer {
    fn drop(&mut self) {
        self._task.abort();
    }
}

async fn request_name(conn: &Connection) -> Result<String, MprisError> {
    let flags = RequestNameFlags::DoNotQueue.into();
    match conn.request_name_with_flags(BASE_NAME, flags).await {
        Ok(RequestNameReply::PrimaryOwner | RequestNameReply::AlreadyOwner) => return Ok(BASE_NAME.into()),
        Ok(_) | Err(zbus::Error::NameTaken) => {}
        Err(e) => return Err(e.into()),
    }
    let alt = format!("{BASE_NAME}.instance{}", std::process::id());
    conn.request_name(alt.as_str()).await?;
    Ok(alt)
}
