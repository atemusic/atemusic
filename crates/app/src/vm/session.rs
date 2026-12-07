//! Sesión de reproducción: coordina emisora Apple, progreso de podcasts y resume.
//! Pura (sin GTK): cada entrada devuelve efectos como valores que `UiCtx` ejecuta.
use std::time::Instant;

use am_api::Song;
use player::engine::{Command, Event};

use super::progress::{ProgressTracker, ResumeGate, Save};
use super::station::{self, AppleStation, BatchRequest, PlayerSnapshot};

/// Efecto que el llamador (`UiCtx`) debe ejecutar.
#[derive(Debug, Clone, PartialEq)]
pub enum SessionEffect {
    /// Directo al motor (sin desactivar la emisora).
    Send(Command),
    Toast(String),
    FetchBatch(BatchRequest),
    RequestMeta(Vec<String>),
    /// Cambio de emisora activa (nombre) o fin de ella (`None`).
    PhaseChanged(Option<String>),
    SaveProgress(Save),
    /// Posicionar el episodio en su progreso guardado.
    ResumeSeek(String),
    PlayEpisode(String),
    RadioClicked(String),
    InvalidateRecent,
}

impl From<station::Effect> for SessionEffect {
    fn from(e: station::Effect) -> Self {
        match e {
            station::Effect::Send(c) => Self::Send(c),
            station::Effect::Toast(t) => Self::Toast(t),
            station::Effect::FetchBatch(r) => Self::FetchBatch(r),
            station::Effect::RequestMeta(v) => Self::RequestMeta(v),
            station::Effect::PhaseChanged(n) => Self::PhaseChanged(n),
        }
    }
}

fn conv(v: Vec<station::Effect>) -> Vec<SessionEffect> {
    v.into_iter().map(Into::into).collect()
}

/// Coordina emisora, progreso y resume. Posee el estado; `UiCtx` solo ejecuta efectos.
#[derive(Default)]
pub struct PlaybackSession {
    station: AppleStation,
    tracker: ProgressTracker,
    gate: ResumeGate,
}

impl PlaybackSession {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn station_name(&self) -> Option<&str> {
        self.station.name()
    }

    pub fn begin_station(&mut self, station_id: &str, name: &str) -> Vec<SessionEffect> {
        conv(self.station.begin(station_id, name))
    }

    pub fn on_batch(&mut self, req: BatchRequest, res: Result<Vec<Song>, String>, p: PlayerSnapshot) -> Vec<SessionEffect> {
        conv(self.station.on_batch(req, res, p))
    }

    /// Orden lanzada por el usuario: las cargas desactivan la emisora.
    pub fn on_user_command(&mut self, cmd: &Command) -> Vec<SessionEffect> {
        conv(self.station.on_user_command(cmd))
    }

    pub fn stop_station(&mut self) -> Vec<SessionEffect> {
        conv(self.station.stop())
    }

    /// Reproducir un episodio: detiene la emisora y anota que se carga ya posicionado.
    pub fn play_episode(&mut self, episode_id: &str) -> Vec<SessionEffect> {
        let mut fx = self.stop_station();
        self.gate.expect_positioned(episode_id);
        fx.push(SessionEffect::PlayEpisode(episode_id.to_owned()));
        fx
    }

    /// Reproducir una emisora de radio: detiene la emisora Apple y carga su pista.
    pub fn play_station(&mut self, station_id: &str) -> Vec<SessionEffect> {
        let mut fx = self.stop_station();
        fx.push(SessionEffect::Send(Command::Load { queue: vec![radio::model::track_id(station_id)], start: 0 }));
        fx.push(SessionEffect::RadioClicked(station_id.to_owned()));
        fx
    }

    /// Evento del motor ya aplicado al player (`p` es el estado posterior). Orden: emisora,
    /// guardados de progreso, resume del episodio y caducidad de «Recientes».
    pub fn on_engine_event(&mut self, ev: &Event, p: PlayerSnapshot, now: Instant) -> Vec<SessionEffect> {
        let mut fx = conv(self.station.on_engine_event(ev, p));
        fx.extend(self.tracker.on_event(ev, now).into_iter().map(SessionEffect::SaveProgress));
        if let Event::TrackChanged { id, .. } = ev {
            if let Some(ep) = self.gate.on_track_changed(id) {
                fx.push(SessionEffect::ResumeSeek(ep));
            }
            fx.push(SessionEffect::InvalidateRecent);
        }
        fx
    }

    /// Guardado del episodio en curso al cerrar, si lo hay.
    pub fn on_shutdown(&self) -> Option<Save> {
        self.tracker.on_shutdown()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use am_api::Song;
    use std::time::Duration;
    use player::engine::Event;

    fn song(id: &str) -> Song {
        Song {
            id: id.into(),
            name: id.into(),
            artist_name: "a".into(),
            album_name: "b".into(),
            duration_ms: 1000,
            track_number: None,
            artwork: None,
            playable: true,
            catalog_id: None,
            artist_id: None,
            album_id: None,
        }
    }
    fn snap(queue: &[String]) -> PlayerSnapshot<'_> {
        PlayerSnapshot { queue, current: None, stopped_at_end: false }
    }
    fn req(id: &str, first: bool) -> BatchRequest {
        BatchRequest { station_id: id.into(), first }
    }
    fn conv(v: Vec<station::Effect>) -> Vec<SessionEffect> {
        v.into_iter().map(Into::into).collect()
    }
    fn track_changed(id: &str, secs: u64) -> Event {
        Event::TrackChanged { index: 0, id: id.into(), duration: Duration::from_secs(secs), live: false }
    }
    fn with_station() -> PlaybackSession {
        let mut s = PlaybackSession::new();
        s.begin_station("s1", "Mi emisora");
        s
    }

    #[test]
    fn session_begin_station_delegates() {
        let mut s = PlaybackSession::new();
        let expected = conv(AppleStation::new().begin("s1", "Mi emisora"));
        assert_eq!(s.begin_station("s1", "Mi emisora"), expected);
        assert_eq!(s.station_name(), Some("Mi emisora"));
    }

    #[test]
    fn session_on_batch_delegates_first_batch() {
        let mut s = with_station();
        let mut st = AppleStation::new();
        st.begin("s1", "Mi emisora");
        let songs = vec![song("a"), song("b")];
        let expected = conv(st.on_batch(req("s1", true), Ok(songs.clone()), snap(&[])));
        let fx = s.on_batch(req("s1", true), Ok(songs), snap(&[]));
        assert_eq!(fx, expected);
        assert!(matches!(fx[0], SessionEffect::Send(Command::Load { .. })));
        assert!(fx.iter().any(|e| matches!(e, SessionEffect::RequestMeta(_))));
        assert!(fx.iter().any(|e| matches!(e, SessionEffect::Toast(_))));
    }

    #[test]
    fn session_play_episode_stops_active_station_and_expects_positioned() {
        let mut s = with_station();
        assert_eq!(
            s.play_episode("e1"),
            vec![SessionEffect::PhaseChanged(None), SessionEffect::PlayEpisode("e1".into())]
        );
        assert_eq!(s.station_name(), None);
        assert_eq!(s.play_episode("e2"), vec![SessionEffect::PlayEpisode("e2".into())]);
        // El gate espera el último episodio.
        assert_eq!(s.gate.on_track_changed(&podcasts::model::track_id("e2")), None);
    }

    #[test]
    fn session_play_station_orders_effects() {
        let load = SessionEffect::Send(Command::Load { queue: vec![radio::model::track_id("r1")], start: 0 });
        let click = SessionEffect::RadioClicked("r1".into());
        let mut s = with_station();
        assert_eq!(s.play_station("r1"), vec![SessionEffect::PhaseChanged(None), load.clone(), click.clone()]);
        assert_eq!(s.play_station("r1"), vec![load, click]);
    }

    #[test]
    fn session_user_load_deactivates_station() {
        let mut s = with_station();
        assert!(s.on_user_command(&Command::Enqueue(vec!["x".into()])).is_empty());
        assert_eq!(s.station_name(), Some("Mi emisora"));
        let fx = s.on_user_command(&Command::Load { queue: vec!["x".into()], start: 0 });
        assert_eq!(fx, vec![SessionEffect::PhaseChanged(None)]);
        assert_eq!(s.station_name(), None);
    }

    #[test]
    fn session_stop_station_emits_phase_none_once() {
        let mut s = with_station();
        assert_eq!(s.stop_station(), vec![SessionEffect::PhaseChanged(None)]);
        assert!(s.stop_station().is_empty());
    }

    #[test]
    fn session_on_shutdown_none_without_episode() {
        let mut s = PlaybackSession::new();
        assert_eq!(s.on_shutdown(), None);
        let id = podcasts::model::track_id("e1");
        let now = Instant::now();
        s.on_engine_event(&track_changed(&id, 100), snap(&[]), now);
        s.on_engine_event(&Event::Position(Duration::from_secs(5)), snap(&[]), now);
        let save = s.on_shutdown().unwrap();
        assert_eq!(save.episode_id, "e1");
        assert_eq!(save.position, Duration::from_secs(5));
    }

    fn save(ep: &str, secs: u64) -> Save {
        Save { episode_id: ep.into(), position: Duration::from_secs(secs), duration: Some(Duration::from_secs(100)) }
    }

    #[test]
    fn session_episode_track_changed_orders_effects() {
        let mut s = PlaybackSession::new();
        let now = Instant::now();
        let e1 = podcasts::model::track_id("e1");
        let e2 = podcasts::model::track_id("e2");
        // Primer episodio sin `play_episode`: hay que posicionarlo.
        assert_eq!(
            s.on_engine_event(&track_changed(&e1, 100), snap(&[]), now),
            vec![SessionEffect::ResumeSeek("e1".into()), SessionEffect::InvalidateRecent]
        );
        s.on_engine_event(&Event::Position(Duration::from_secs(5)), snap(&[]), now);
        // Al pasar al siguiente: guardado del anterior, resume del nuevo, recientes.
        assert_eq!(
            s.on_engine_event(&track_changed(&e2, 100), snap(&[]), now),
            vec![
                SessionEffect::SaveProgress(save("e1", 5)),
                SessionEffect::ResumeSeek("e2".into()),
                SessionEffect::InvalidateRecent,
            ]
        );
    }

    #[test]
    fn session_positioned_episode_skips_resume_seek() {
        let mut s = PlaybackSession::new();
        s.play_episode("e1");
        let e1 = podcasts::model::track_id("e1");
        assert_eq!(
            s.on_engine_event(&track_changed(&e1, 100), snap(&[]), Instant::now()),
            vec![SessionEffect::InvalidateRecent]
        );
    }

    #[test]
    fn session_apple_track_changed_only_invalidates_recent() {
        let mut s = PlaybackSession::new();
        assert_eq!(
            s.on_engine_event(&track_changed("apple-1", 200), snap(&[]), Instant::now()),
            vec![SessionEffect::InvalidateRecent]
        );
    }

    #[test]
    fn session_progress_events_emit_save_progress() {
        let mut s = PlaybackSession::new();
        let t0 = Instant::now();
        let e1 = podcasts::model::track_id("e1");
        s.on_engine_event(&track_changed(&e1, 100), snap(&[]), t0);
        // Seeked no guarda, pero fija la posición.
        assert!(s.on_engine_event(&Event::Seeked(Duration::from_secs(3)), snap(&[]), t0).is_empty());
        // Position antes de 10 s: nada.
        let t1 = t0 + Duration::from_secs(5);
        assert!(s.on_engine_event(&Event::Position(Duration::from_secs(8)), snap(&[]), t1).is_empty());
        // Position pasados 10 s: guardado periódico.
        let t2 = t0 + Duration::from_secs(11);
        assert_eq!(
            s.on_engine_event(&Event::Position(Duration::from_secs(20)), snap(&[]), t2),
            vec![SessionEffect::SaveProgress(save("e1", 20))]
        );
        // Pausa: guardado inmediato.
        assert_eq!(
            s.on_engine_event(&Event::State(player::engine::PlaybackState::Paused), snap(&[]), t2),
            vec![SessionEffect::SaveProgress(save("e1", 20))]
        );
    }

    /// Emisora activa con canciones `a`, `b` en cola.
    fn active_station() -> (PlaybackSession, Vec<String>) {
        let mut s = with_station();
        let queue: Vec<String> = vec!["a".into(), "b".into()];
        s.on_batch(req("s1", true), Ok(vec![song("a"), song("b")]), snap(&[]));
        s.on_engine_event(&Event::QueueChanged(queue.clone()), snap(&queue), Instant::now());
        (s, queue)
    }

    #[test]
    fn session_station_refill_comes_before_progress_effects() {
        let (mut s, queue) = active_station();
        let p = PlayerSnapshot { queue: &queue, current: Some(0), stopped_at_end: false };
        assert_eq!(
            s.on_engine_event(&track_changed("a", 200), p, Instant::now()),
            vec![
                SessionEffect::FetchBatch(BatchRequest { station_id: "s1".into(), first: false }),
                SessionEffect::InvalidateRecent,
            ]
        );
    }

    #[test]
    fn session_end_to_end_episode_then_station() {
        let (mut s, queue) = active_station();
        let now = Instant::now();
        assert_eq!(
            s.play_episode("e1"),
            vec![SessionEffect::PhaseChanged(None), SessionEffect::PlayEpisode("e1".into())]
        );
        let e1 = podcasts::model::track_id("e1");
        let eq = vec![e1.clone()];
        let pe = PlayerSnapshot { queue: &eq, current: Some(0), stopped_at_end: false };
        // El motor carga el episodio ya posicionado: ni seek ni refill de la emisora parada.
        assert!(s.on_engine_event(&Event::QueueChanged(eq.clone()), pe, now).is_empty());
        assert_eq!(s.on_engine_event(&track_changed(&e1, 100), pe, now), vec![SessionEffect::InvalidateRecent]);
        s.on_engine_event(&Event::Position(Duration::from_secs(7)), pe, now);
        // Vuelve una pista de Apple: se guarda el episodio y no hay refill.
        let p = PlayerSnapshot { queue: &queue, current: Some(0), stopped_at_end: false };
        assert_eq!(
            s.on_engine_event(&track_changed("a", 200), p, now),
            vec![SessionEffect::SaveProgress(save("e1", 7)), SessionEffect::InvalidateRecent]
        );
    }
}
