use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use mpris::MprisServer;
use player::engine::{Command, EngineHandle, Event, PlaybackState};

use super::Shell;
use crate::bridge::{run_async, run_blocking, unblock};
use crate::listeners::Listeners;
use crate::runtime::Services;
use crate::vm::follows::{self, FollowChange, SubscribeTarget};
use crate::vm::actions::{self as actions, StationSource, Target};
use crate::vm::player::PlayerVm;
use crate::vm::session::{PlaybackSession, SessionEffect};
use crate::vm::station::{BatchRequest, PlayerSnapshot};
use crate::vm::podcast_detail::play_episode_command;
use crate::vm::media::{kind_of, LocalMeta, MediaKind};
use crate::vm::progress::{seek_target, Save};

/// Contexto compartido por las vistas (solo en el hilo de GTK).
pub struct UiCtx {
    pub services: Arc<Services>,
    pub shell: Shell,
    /// El servidor MPRIS (Tarea 2) se guarda aquí para que el apagado lo retire del bus.
    pub mpris: RefCell<Option<MprisServer>>,
    listeners: Listeners<Event>,
    meta_listeners: Listeners<[String]>,
    /// En `Rc` porque `apply_save` lo mueve a su `done`.
    progress_listeners: Rc<Listeners<str>>,
    /// Oyentes de cambios de suscripción/favorita (cada página fija su estado desde el aviso).
    follow_listeners: Listeners<FollowChange>,
    /// Emisora Apple, progreso de podcasts y resume: decide, `UiCtx` ejecuta los efectos.
    session: RefCell<PlaybackSession>,
    /// Único estado de reproducción de la app: lo leen la barra y la cola.
    pub player: Rc<RefCell<PlayerVm>>,
    /// Ya se avisó de «Sin conexión» (un único toast hasta que vuelva a haber respuesta).
    offline_toasted: Cell<bool>,
    /// Avisa con el nombre de la emisora activa o `None` en cada cambio de fase.
    station_listeners: Listeners<Option<String>>,
    /// Pide el diálogo «Vuelve a iniciar sesión».
    pub relogin: Rc<dyn Fn()>,
    /// Icono de la bandeja del sistema (`None` si no hay watcher SNI).
    pub tray: RefCell<Option<crate::tray::service::TrayHandle>>,
    /// Versión nueva disponible, conservada entre refrescos del menú de la bandeja.
    tray_update: RefCell<Option<String>>,
    /// Último estado enviado: los eventos del motor son frecuentes y solo se refresca si cambia.
    tray_last: RefCell<Option<crate::tray::model::TrayState>>,
}

pub type Ctx = Rc<UiCtx>;

impl UiCtx {
    pub fn new(services: Arc<Services>, shell: Shell, relogin: Rc<dyn Fn()>) -> Ctx {
        let player = Rc::new(RefCell::new(PlayerVm::default()));
        if let Some(e) = &services.engine {
            player.borrow_mut().apply_snapshot(&e.snapshot());
        }
        Rc::new(UiCtx {
            services,
            shell,
            mpris: RefCell::new(None),
            listeners: Listeners::default(),
            meta_listeners: Listeners::default(),
            progress_listeners: Rc::new(Listeners::default()),
            follow_listeners: Listeners::default(),
            session: RefCell::new(PlaybackSession::new()),
            player,
            offline_toasted: Cell::new(false),
            station_listeners: Listeners::default(),
            relogin,
            tray: RefCell::new(None),
            tray_update: RefCell::new(None),
            tray_last: RefCell::new(None),
        })
    }

    /// Envía a la bandeja la pista actual y la versión nueva (si la hay). No hace nada sin bandeja.
    pub fn refresh_tray(&self) {
        let tray = self.tray.borrow();
        let Some(tray) = tray.as_ref() else { return };
        let p = self.player.borrow();
        let has = p.has_track();
        let state = crate::tray::model::TrayState {
            title: has.then(|| p.title()),
            artist: has.then(|| p.artist()).filter(|a| !a.is_empty()),
            playing: p.is_playing(),
            update_tag: self.tray_update.borrow().clone(),
        };
        if self.tray_last.borrow().as_ref() != Some(&state) {
            *self.tray_last.borrow_mut() = Some(state.clone());
            tray.set_state(state);
        }
    }

    /// Guarda la versión nueva (o `None`) y refresca el menú de la bandeja.
    pub fn set_tray_update(&self, tag: Option<&str>) {
        *self.tray_update.borrow_mut() = tag.map(String::from);
        self.refresh_tray();
    }

    /// Suscribe a los cambios de emisora activa (nombre, o `None` si no hay).
    pub fn on_station_change(&self, f: impl Fn(&Option<String>) + 'static) {
        self.station_listeners.add(f);
    }

    /// Detiene el relleno de la emisora sin tocar la cola ni lo que suena.
    pub fn stop_station(self: &Rc<Self>) {
        let fx = self.session.borrow_mut().stop_station();
        self.run_effects(fx);
    }

    /// Ejecuta los efectos que pide `PlaybackSession`. No debe haber borrows de `session` ni de
    /// `player` activos: los efectos pueden volver a tomarlos.
    fn run_effects(self: &Rc<Self>, effects: Vec<SessionEffect>) {
        for fx in effects {
            match fx {
                // Directo al motor: la carga de la propia emisora no debe desactivarla.
                SessionEffect::Send(cmd) => {
                    if let Some(engine) = self.engine_or_toast() {
                        engine.send(cmd);
                    }
                }
                SessionEffect::Toast(t) => self.shell.toast(&t),
                SessionEffect::FetchBatch(req) => self.request_batch(req),
                SessionEffect::RequestMeta(ids) => self.request_meta(&ids),
                SessionEffect::PhaseChanged(name) => self.station_listeners.notify(&name),
                SessionEffect::SaveProgress(save) => self.apply_save(save),
                // Un episodio que arranca sin `LoadAt` empieza en 0: si tiene posición guardada
                // se salta a ella antes de que el tracker guarde nada.
                SessionEffect::ResumeSeek(ep) => {
                    let Some(engine) = self.services.engine.clone() else { continue };
                    let store = self.services.podcasts.store().clone();
                    self.services.rt.spawn_blocking(move || {
                        if let Some(pos) = store.progress(&ep).ok().as_ref().and_then(seek_target) {
                            engine.send(Command::Seek(pos));
                        }
                    });
                }
                SessionEffect::PlayEpisode(id) => {
                    let Some(engine) = self.services.engine.clone() else { continue };
                    let store = self.services.podcasts.store().clone();
                    self.services.rt.spawn_blocking(move || {
                        let progress = store.progress(&id).unwrap_or_default();
                        engine.send(play_episode_command(&id, &progress));
                    });
                }
                SessionEffect::RadioClicked(id) => {
                    let radio = self.services.radio.clone();
                    self.services.rt.spawn(async move { radio.clicked(&id) });
                }
                SessionEffect::InvalidateRecent => self.services.library.invalidate_recent_played(),
            }
        }
    }

    /// Suscribe a la llegada de metadatos de pistas (ids recibidos, ya en `player`).
    pub fn on_meta(&self, f: impl Fn(&[String]) + 'static) {
        self.meta_listeners.add(f);
    }

    /// Pide metadatos de `ids` a través de `Library::track_meta_batch` (que deduplica y espera
    /// tras un fallo). Solo se piden los que `PlayerVm` no tiene ni está pidiendo ya.
    pub fn request_meta(self: &Rc<Self>, ids: &[String]) {
        let asked = self.player.borrow_mut().take_unknown(ids);
        if asked.is_empty() {
            return;
        }
        let lib = self.services.library.clone();
        let local = LocalMeta::new(self.services.podcasts.store().clone(), self.services.radio.store().clone());
        // Apple va a la biblioteca; episodios y emisoras, a SQLite.
        let (apple, locales): (Vec<String>, Vec<String>) =
            asked.iter().cloned().partition(|id| matches!(kind_of(id), MediaKind::Apple(_)));
        let ctx = self.clone();
        run_async(self.services.rt.handle(), async move {
            let mut got = if apple.is_empty() { Default::default() } else { lib.track_meta_batch(&apple).await };
            if !locales.is_empty() {
                // SQLite es bloqueante: fuera de los hilos async y del hilo de GTK.
                let locales_meta = unblock(move || local.meta_batch(&locales)).await.unwrap_or_default();
                got.extend(locales_meta);
            }
            got
        }, move |got| {
            let got = got.unwrap_or_default();
            let arrived = ctx.player.borrow_mut().apply_meta(&asked, got);
            if !arrived.is_empty() {
                ctx.meta_listeners.notify(&arrived);
            }
        });
    }

    /// Suscribe a «se guardó el progreso de un episodio» (id del episodio; hilo de GTK).
    /// Admite varios suscriptores.
    pub fn on_progress(&self, f: impl Fn(&str) + 'static) {
        self.progress_listeners.add(f);
    }

    /// Como `on_progress`, ligado a `owner`: si el dueño muere el oyente se poda solo.
    pub fn on_progress_weak<P: 'static>(&self, owner: &Rc<P>, f: impl Fn(&Rc<P>, &str) + 'static) {
        self.progress_listeners.add_weak(owner, f);
    }

    /// Suscribe a los cambios de suscripción/favorita (hilo de GTK). Admite varios oyentes.
    pub fn on_follow(&self, f: impl Fn(&FollowChange) + 'static) {
        self.follow_listeners.add(f);
    }

    /// Como `on_follow`, ligado a `owner`: si el dueño muere el oyente se poda solo.
    pub fn on_follow_weak<P: 'static>(&self, owner: &Rc<P>, f: impl Fn(&Rc<P>, &FollowChange) + 'static) {
        self.follow_listeners.add_weak(owner, f);
    }

    /// Suscribe (`want`) o desuscribe. Si va bien avisa a los oyentes y DESPUÉS llama a `done`;
    /// si falla no avisa a nadie.
    pub fn set_subscribed(
        self: &Rc<Self>,
        target: SubscribeTarget,
        want: bool,
        done: impl FnOnce(Option<Result<FollowChange, podcasts::NetError>>) + 'static,
    ) {
        let svc = self.services.podcasts.clone();
        let ctx = self.clone();
        run_async(self.services.rt.handle(), async move {
            follows::set_subscribed(&svc, target, want).await
        }, move |res| {
            if let Some(Ok(ch)) = &res {
                ctx.follow_listeners.notify(ch);
            }
            done(res);
        });
    }

    /// Marca o desmarca una emisora como favorita; mismo reparto de avisos que `set_subscribed`.
    pub fn set_favorite(
        self: &Rc<Self>,
        st: radio::model::Station,
        want: bool,
        done: impl FnOnce(Option<Result<FollowChange, radio::RadioError>>) + 'static,
    ) {
        let svc = self.services.radio.clone();
        let ctx = self.clone();
        run_blocking(self.services.rt.handle(), move || follows::set_favorite(&svc, &st, want), move |res| {
            if let Some(Ok(ch)) = &res {
                ctx.follow_listeners.notify(ch);
            }
            done(res);
        });
    }

    /// Aplica un `Save` con `store.save_position` en `rt` y avisa a los suscriptores en GTK.
    fn apply_save(&self, save: Save) {
        let store = self.services.podcasts.store().clone();
        let listeners = self.progress_listeners.clone();
        run_blocking(self.services.rt.handle(), move || {
            let ok = store.save_position(&save.episode_id, save.position, save.duration).is_ok();
            (ok, save.episode_id)
        }, move |r| {
            if let Some((true, id)) = r {
                listeners.notify(&id);
            }
        });
    }

    /// Guarda la posición actual del episodio en curso, de forma síncrona (solo al cerrar).
    pub fn save_progress_blocking(&self) {
        let Some(save) = self.session.borrow().on_shutdown() else { return };
        let store = self.services.podcasts.store().clone();
        let _ = self.services.rt.block_on(async move {
            tokio::task::spawn_blocking(move || store.save_position(&save.episode_id, save.position, save.duration)).await
        });
    }

    /// Reproduce un episodio (la cola es solo él), retomando donde se quedó. La consulta al
    /// almacén va en `rt`.
    pub fn play_episode(self: &Rc<Self>, episode_id: &str) {
        if self.engine_or_toast().is_none() {
            return;
        }
        let fx = self.session.borrow_mut().play_episode(episode_id);
        self.run_effects(fx);
    }

    /// Reproduce una emisora que puede no estar en el almacén (un resultado de búsqueda): el motor
    /// la resuelve por id desde ahí, así que primero se guarda (SQLite es bloqueante: va en `rt`).
    pub fn play_station_entry(self: &Rc<Self>, st: &radio::model::Station) {
        let store = self.services.radio.store().clone();
        let s = st.clone();
        let (ctx, id) = (self.clone(), st.id.clone());
        run_blocking(self.services.rt.handle(), move || store.upsert(&s).is_ok(), move |ok| {
            if ok == Some(true) {
                ctx.play_station(&id);
            } else {
                ctx.shell.toast(&crate::tr::tr("radio-save-failed"));
            }
        });
    }

    /// Reproduce una emisora (cola de una sola pista) y anota el clic en radio-browser.
    pub fn play_station(self: &Rc<Self>, station_id: &str) {
        if self.engine_or_toast().is_none() {
            return;
        }
        let fx = self.session.borrow_mut().play_station(station_id);
        self.run_effects(fx);
    }

    /// Toast de «Sin conexión» una sola vez hasta que se restablezca (`online`).
    pub fn toast_offline(&self, msg: &str) {
        if !self.offline_toasted.replace(true) {
            self.shell.toast(msg);
        }
    }

    pub fn online(&self) {
        self.offline_toasted.set(false);
    }

    /// Suscribe a los eventos del motor (llegan en el hilo de GTK).
    pub fn on_engine_event(&self, f: impl Fn(&Event) + 'static) {
        self.listeners.add(f);
    }

    pub(crate) fn dispatch(self: &Rc<Self>, ev: &Event) {
        self.player.borrow_mut().apply(ev);
        let fx = {
            let player = self.player.borrow();
            self.session.borrow_mut().on_engine_event(ev, station_snapshot(&player), Instant::now())
        };
        self.run_effects(fx);
        self.listeners.notify(ev);
    }

    /// «Crear emisora» sobre `target`: busca su station (red fuera del hilo de GTK) y la inicia.
    /// Un álbum usa su primera canción reproducible.
    pub fn create_station(self: &Rc<Self>, target: &Target) {
        if self.engine_or_toast().is_none() {
            return;
        }
        let src = match actions::station_source(target) {
            Some(src) => src,
            None => {
                // Álbum: primera canción reproducible.
                let ctx = self.clone();
                super::actions::resolve_songs(self, target, move |res| match res {
                    Err(e) => ctx.shell.toast(&actions::load_failed_message(&e)),
                    Ok(songs) => match songs.iter().find(|s| s.playable) {
                        Some(s) => ctx.create_station(&Target::Song(s.clone())),
                        None => ctx.shell.toast(&actions::no_playable_message()),
                    },
                });
                return;
            }
        };
        let lib = self.services.library.clone();
        let ctx = self.clone();
        run_async(self.services.rt.handle(), async move {
            match src {
                StationSource::Song(id) => lib.station_of_song(&id).await,
                StationSource::Artist(id) => lib.station_of_artist(&id).await,
            }
        }, move |res| match res {
            Some(Ok(Some(st))) => ctx.start_station(st.id, st.name),
            Some(Ok(None)) => ctx.shell.toast(&actions::no_station_message()),
            Some(Err(e)) => ctx.shell.toast(&actions::load_failed_message(&crate::user_error::api(&e))),
            None => ctx.shell.toast(&crate::tr::tr("error-no-response")),
        });
    }

    /// Inicia la emisora `station_id`: pide el primer lote; solo si llega con canciones se
    /// sustituye la cola (un fallo no toca la cola actual).
    pub fn start_station(self: &Rc<Self>, station_id: String, name: String) {
        if self.engine_or_toast().is_none() {
            return;
        }
        let fx = self.session.borrow_mut().begin_station(&station_id, &name);
        self.run_effects(fx);
    }

    /// Pide un lote de `next-tracks` fuera del hilo de GTK y aplica el resultado.
    fn request_batch(self: &Rc<Self>, req: BatchRequest) {
        let lib = self.services.library.clone();
        let ctx = self.clone();
        let id = req.station_id.clone();
        run_async(self.services.rt.handle(), async move {
            lib.next_tracks(&id).await.map_err(|e| crate::user_error::api(&e))
        }, move |res| {
            let res = res.unwrap_or_else(|| Err(crate::tr::tr("error-no-response")));
            let fx = {
                let player = ctx.player.borrow();
                ctx.session.borrow_mut().on_batch(req, res, station_snapshot(&player))
            };
            ctx.run_effects(fx);
        });
    }

    /// El motor, o un toast que explica por qué no hay (sin CDM o sin salida de audio) y `None`.
    pub fn engine_or_toast(&self) -> Option<EngineHandle> {
        if let Some(e) = &self.services.engine {
            return Some(e.clone());
        }
        self.shell.toast(&self.playback_unavailable().unwrap_or_else(|| crate::tr::tr("player-unavailable")));
        None
    }

    /// Envía un comando del usuario al motor; sin motor avisa con un toast. Una carga desactiva
    /// la emisora en curso.
    pub fn send(self: &Rc<Self>, cmd: Command) {
        if let Some(e) = self.engine_or_toast() {
            let fx = self.session.borrow_mut().on_user_command(&cmd);
            self.run_effects(fx);
            e.send(cmd);
        }
    }

    /// Mensaje para «Reproducir» cuando no hay motor (sin CDM o sin salida de audio).
    pub fn playback_unavailable(&self) -> Option<String> {
        if self.services.engine.is_some() {
            None
        } else {
            self.services.cdm_error.clone().or_else(|| self.services.audio_error.clone())
        }
    }
}

/// Estado del player que `PlaybackSession` necesita para decidir.
fn station_snapshot(p: &PlayerVm) -> PlayerSnapshot<'_> {
    PlayerSnapshot {
        queue: p.queue_ids(),
        current: p.current_index(),
        stopped_at_end: p.state == PlaybackState::Stopped && p.remaining_after_current() == 0,
    }
}
