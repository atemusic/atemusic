//! Barra de reproducción inferior (Tarea 2) y arranque de MPRIS.
//!
//! La barra solo pinta el estado de `PlayerVm` y envía los `Command` que éste devuelve.
//! Las carátulas asíncronas viven en `views::art`.
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

use library::Artwork;
use mpris::MprisServer;
use player::engine::{Command, Event};
use player::RepeatMode;
use relm4::gtk::{self, glib, prelude::*};

use super::art::show_art;
use super::Ctx;
use crate::bridge;
use crate::mpris_meta::CompositeMeta;
use crate::tr::tr;
use crate::vm::library::art_px;
use crate::vm::player::{fmt_time, PlayerVm, SeekDebounce};

/// Trazas de diagnóstico del seek (`ATEMUSIC_DEBUG_SEEK=1`).
fn dbg_seek() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("ATEMUSIC_DEBUG_SEEK").is_some_and(|v| v == "1"))
}

pub const BAR_ART_PX: u32 = 64;
// (el icono de la barra mide BAR_ART_PX - 16 = 48 px lógicos)

// ---- barra ----

struct Bar {
    ctx: Ctx,
    /// El `PlayerVm` único de la app (`ctx.player`).
    vm: Rc<RefCell<PlayerVm>>,
    art: gtk::Image,
    title: gtk::Label,
    artist: gtk::Label,
    play: gtk::Button,
    prev: gtk::Button,
    next: gtk::Button,
    shuffle: gtk::Button,
    repeat: gtk::Button,
    progress: gtk::Scale,
    time: gtk::Label,
    volume: gtk::Scale,
    vol_label: gtk::Label,
    vol_down: gtk::Button,
    vol_up: gtk::Button,
    dragging: Cell<bool>,
    debounce: RefCell<SeekDebounce>,
    timer_on: Cell<bool>,
    clock: std::time::Instant,
}

impl Bar {
    fn send(&self, cmd: Command) {
        self.ctx.send(cmd);
    }

    fn render(self: &Rc<Self>) {
        let vm = self.vm.borrow();
        let has = vm.has_track();
        let title = vm.title();
        self.title.set_label(&if title.is_empty() && has { tr("common-loading") } else if has { title } else { tr("player-nothing-playing") });
        self.artist.set_label(&vm.artist());
        self.play.set_icon_name(if vm.is_playing() { "media-playback-pause-symbolic" } else { "media-playback-start-symbolic" });
        self.play.set_tooltip_text(Some(&if vm.is_playing() { tr("player-pause") } else { tr("player-play") }));
        set_accent(&self.shuffle, vm.shuffle);
        self.shuffle.set_tooltip_text(Some(&tr("player-shuffle")));
        let (icon, key) = repeat_look(vm.repeat);
        self.repeat.set_icon_name(icon);
        self.repeat.set_tooltip_text(Some(&tr(key)));
        set_accent(&self.repeat, vm.repeat != RepeatMode::Off);
        self.prev.set_sensitive(has);
        self.next.set_sensitive(has);
        self.progress.set_sensitive(has && vm.can_seek());
        if !self.dragging.get() {
            self.progress.set_value(vm.progress());
            self.time.set_label(&vm.time_text());
        }
        if (self.volume.value() as f32 - vm.volume).abs() > 0.005 {
            self.volume.set_value(f64::from(vm.volume));
        }
        self.vol_label.set_label(&format!("{}%", vm.volume_pct()));
        let art = vm.art();
        drop(vm);
        self.render_art(art);
    }

    fn render_art(self: &Rc<Self>, art: Option<Artwork>) {
        show_art(&self.ctx, &self.art, art.as_ref(), art_px(BAR_ART_PX as i32 - 16, self.art.scale_factor()));
    }

    fn on_event(self: &Rc<Self>, ev: &Event) {
        if dbg_seek() && !matches!(ev, Event::Position(_)) {
            eprintln!("[seek] event {ev:?}");
        }
        // `ctx.dispatch` ya aplicó el evento al `PlayerVm` compartido.
        let (relogin, error, wanted) = {
            let mut vm = self.vm.borrow_mut();
            (vm.take_relogin(), vm.take_error(), vm.current_and_next_ids())
        };
        if relogin {
            (self.ctx.relogin)();
        } else if let Some(e) = error {
            self.ctx.shell.toast(&e);
        }
        if matches!(ev, Event::TrackChanged { .. } | Event::QueueChanged(_)) {
            // Solo la pista actual y la siguiente: la cola pide las filas que se ven.
            self.ctx.request_meta(&wanted);
        }
        self.render();
    }

    fn on_meta(self: &Rc<Self>, arrived: &[String]) {
        let current = self.vm.borrow().current_id().map(str::to_owned);
        self.render();
        if current.is_some_and(|c| arrived.contains(&c)) {
            if let Some(s) = self.ctx.mpris.borrow().as_ref() {
                s.refresh_metadata();
            }
        }
    }
}

/// Icono y clave i18n del botón de repetir según el modo.
pub fn repeat_look(m: RepeatMode) -> (&'static str, &'static str) {
    match m {
        RepeatMode::Off => ("media-playlist-repeat-symbolic", "player-repeat-off"),
        RepeatMode::All => ("media-playlist-repeat-symbolic", "player-repeat-all"),
        RepeatMode::One => ("media-playlist-repeat-song-symbolic", "player-repeat-one"),
    }
}

/// Acento suave (color de acento del tema) cuando el modo está activo.
fn set_accent(b: &gtk::Button, on: bool) {
    if on {
        b.add_css_class("accent");
    } else {
        b.remove_css_class("accent");
    }
    b.update_state(&[gtk::accessible::State::Pressed(if on { gtk::AccessibleTristate::True } else { gtk::AccessibleTristate::False })]);
}

fn icon_button(icon: &str, tip: &str) -> gtk::Button {
    let b = gtk::Button::from_icon_name(icon);
    b.set_tooltip_text(Some(tip));
    b.add_css_class("flat");
    b.set_valign(gtk::Align::Center);
    b
}

/// Punto de registro: se llama una vez cuando la sesión y los servicios están listos.
pub fn register(ctx: &Ctx) {
    let art = gtk::Image::builder().pixel_size(BAR_ART_PX as i32 - 16).icon_name("audio-x-generic-symbolic").build();
    art.add_css_class("card");
    let title = gtk::Label::builder().xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).label(tr("player-nothing-playing")).build();
    title.add_css_class("heading");
    let artist = gtk::Label::builder().xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).build();
    artist.add_css_class("dim-label");
    artist.add_css_class("caption");
    let info = gtk::Box::new(gtk::Orientation::Vertical, 2);
    info.set_valign(gtk::Align::Center);
    info.append(&title);
    info.append(&artist);
    let left = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    left.set_hexpand(true);
    left.set_size_request(120, -1);
    left.append(&art);
    left.append(&info);

    let prev = icon_button("media-skip-backward-symbolic", &tr("player-previous"));
    let play = icon_button("media-playback-start-symbolic", &tr("player-play"));
    play.add_css_class("circular");
    play.add_css_class("suggested-action");
    play.remove_css_class("flat");
    let next = icon_button("media-skip-forward-symbolic", &tr("player-next"));
    let shuffle = icon_button("media-playlist-shuffle-symbolic", &tr("player-shuffle"));
    let repeat = icon_button("media-playlist-repeat-symbolic", &tr("player-repeat-off"));
    let controls = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    controls.append(&shuffle);
    controls.append(&prev);
    controls.append(&play);
    controls.append(&next);
    controls.append(&repeat);

    let time = gtk::Label::new(Some("0:00 / 0:00"));
    time.add_css_class("caption");
    time.add_css_class("numeric");
    time.add_css_class("dim-label");
    // La hora nunca se parte en dos líneas al estrechar la barra.
    time.set_wrap(false);
    time.set_single_line_mode(true);
    let volume = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 1.0, 0.01);
    volume.set_draw_value(false);
    volume.set_size_request(120, -1);
    volume.set_value(1.0);
    volume.set_valign(gtk::Align::Center);
    volume.set_tooltip_text(Some(&tr("player-volume")));
    let vol_icon = gtk::Image::from_icon_name("audio-volume-high-symbolic");
    // Afinado del volumen: % visible encima y botones −/+ de 1 % a los lados de la barra.
    let vol_label = gtk::Label::new(Some("100%"));
    vol_label.add_css_class("caption");
    vol_label.add_css_class("dim-label");
    vol_label.add_css_class("numeric");
    vol_label.set_halign(gtk::Align::End);
    let vol_down = icon_button("list-remove-symbolic", &tr("player-volume-down"));
    vol_down.add_css_class("circular");
    let vol_up = icon_button("list-add-symbolic", &tr("player-volume-up"));
    vol_up.add_css_class("circular");
    let vol_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    vol_row.append(&vol_down);
    vol_row.append(&volume);
    vol_row.append(&vol_up);
    let vol_group = gtk::Box::new(gtk::Orientation::Vertical, 2);
    vol_group.set_valign(gtk::Align::Center);
    vol_group.append(&vol_label);
    vol_group.append(&vol_row);
    // Espaciador del mismo alto que el %, para que la fila quede centrada en la vertical.
    let vol_spacer = gtk::Box::new(gtk::Orientation::Vertical, 0);
    vol_group.append(&vol_spacer);
    let vol_sizes = gtk::SizeGroup::new(gtk::SizeGroupMode::Vertical);
    vol_sizes.add_widget(&vol_label);
    vol_sizes.add_widget(&vol_spacer);
    let queue_btn = gtk::ToggleButton::new();
    queue_btn.set_icon_name("view-list-symbolic");
    queue_btn.set_tooltip_text(Some(&tr("player-queue")));
    queue_btn.add_css_class("flat");
    queue_btn.set_valign(gtk::Align::Center);
    ctx.shell.queue_split.bind_property("show-sidebar", &queue_btn, "active").bidirectional().sync_create().build();
    let right = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    right.set_halign(gtk::Align::End);
    right.set_hexpand(true);
    right.append(&time);
    right.append(&vol_icon);
    right.append(&vol_group);
    right.append(&queue_btn);

    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    row.set_margin_start(12);
    row.set_margin_end(12);
    row.set_margin_bottom(8);
    row.append(&left);
    row.append(&controls);
    row.append(&right);

    let progress = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 1.0, 0.001);
    progress.set_draw_value(false);
    progress.set_sensitive(false);
    progress.set_margin_start(12);
    progress.set_margin_end(12);
    progress.set_tooltip_text(Some(&tr("player-position")));

    let root = gtk::Box::new(gtk::Orientation::Vertical, 4);
    root.add_css_class("toolbar");
    root.append(&progress);
    root.append(&row);
    ctx.shell.player_slot.append(&root);

    let bar = Rc::new(Bar {
        ctx: ctx.clone(),
        vm: ctx.player.clone(),
        art,
        title,
        artist,
        play,
        prev,
        next,
        shuffle,
        repeat,
        progress,
        time,
        volume,
        vol_label,
        vol_down,
        vol_up,
        dragging: Cell::new(false),
        debounce: RefCell::new(SeekDebounce::new(std::time::Duration::from_millis(200))),
        timer_on: Cell::new(false),
        clock: std::time::Instant::now(),
    });

    // Intenciones.
    let b = bar.clone();
    bar.play.connect_clicked(move |_| {
        let cmd = b.vm.borrow().intent_toggle();
        b.send(cmd);
    });
    let b = bar.clone();
    bar.prev.connect_clicked(move |_| {
        let cmd = b.vm.borrow().prev();
        b.send(cmd);
    });
    let b = bar.clone();
    bar.next.connect_clicked(move |_| {
        let cmd = b.vm.borrow().next();
        b.send(cmd);
    });
    let b = bar.clone();
    bar.shuffle.connect_clicked(move |_| {
        let cmd = b.vm.borrow().intent_toggle_shuffle();
        b.send(cmd);
    });
    let b = bar.clone();
    bar.repeat.connect_clicked(move |_| {
        let cmd = b.vm.borrow().intent_cycle_repeat();
        b.send(cmd);
    });
    let b = bar.clone();
    bar.volume.connect_value_changed(move |s| {
        let cmd = b.vm.borrow().volume(s.value() as f32);
        // El % se actualiza al instante, sin esperar al eco.
        b.vol_label.set_label(&format!("{}%", (s.value() * 100.0).round() as u32));
        // Solo cuando lo mueve el usuario: el eco del motor no debe reenviarse.
        if (b.vm.borrow().volume - s.value() as f32).abs() > 0.005 {
            b.send(cmd);
        }
    });
    let b = bar.clone();
    bar.vol_down.connect_clicked(move |_| {
        let cmd = b.vm.borrow().volume_step(-1);
        b.send(cmd);
    });
    let b = bar.clone();
    bar.vol_up.connect_clicked(move |_| {
        let cmd = b.vm.borrow().volume_step(1);
        b.send(cmd);
    });

    // Progreso: `change-value` solo lo emite el usuario. El `Scale` se queda con el puntero y un
    // `GestureClick` externo nunca recibe el `released`, así que se envía `Seek` con debounce
    // tras el último cambio; `dragging` (que congela `Position`) dura lo mismo.
    let b = bar.clone();
    bar.progress.connect_change_value(move |_, _, v| {
        let v = v.clamp(0.0, 1.0);
        if dbg_seek() {
            eprintln!("[seek] change-value v={v:.4} duration={:?}", b.vm.borrow().duration);
        }
        if !b.vm.borrow().can_seek() {
            return glib::Propagation::Stop;
        }
        let d = b.vm.borrow().duration;
        b.time.set_label(&format!("{} / {}", fmt_time(d.mul_f64(v)), fmt_time(d)));
        b.dragging.set(true);
        b.debounce.borrow_mut().change(v, b.clock.elapsed());
        if !b.timer_on.replace(true) {
            let b2 = b.clone();
            glib::timeout_add_local(std::time::Duration::from_millis(40), move || {
                let due = b2.debounce.borrow_mut().poll(b2.clock.elapsed());
                if let Some(f) = due {
                    b2.dragging.set(false);
                    b2.timer_on.set(false);
                    let cmd = b2.vm.borrow().seek(f);
                    if dbg_seek() {
                        eprintln!("[seek] send {cmd:?}");
                    }
                    if let Some(cmd) = cmd {
                        b2.send(cmd);
                    }
                    glib::ControlFlow::Break
                } else {
                    glib::ControlFlow::Continue
                }
            });
        }
        glib::Propagation::Proceed
    });

    // Eventos del motor y estado inicial.
    if ctx.services.engine.is_some() {
        let wanted = bar.vm.borrow().current_and_next_ids();
        ctx.request_meta(&wanted);
    }
    bar.render();
    let b = bar.clone();
    ctx.on_engine_event(move |ev| b.on_event(ev));
    let b = bar.clone();
    ctx.on_meta(move |ids| b.on_meta(ids));

    start_mpris(ctx);
}

/// Arranca MPRIS en el runtime (necesita el bus de sesión; si falla, la app sigue sin él) y
/// reenvía todos los eventos del motor.
fn start_mpris(ctx: &Ctx) {
    let Some(engine) = ctx.services.engine.clone() else { return };
    let s = &ctx.services;
    let meta = Arc::new(CompositeMeta::new(
        (*s.library).clone(),
        s.cache.clone(),
        s.rt.handle().clone(),
        s.podcasts.store().clone(),
        s.radio.store().clone(),
    ));
    let (tx, rx) = async_channel::bounded::<MprisServer>(1);
    s.rt.spawn(async move {
        match MprisServer::start(engine, meta).await {
            Ok(server) => {
                let _ = tx.send(server).await;
            }
            Err(e) => eprintln!("aviso: MPRIS no disponible: {e}"),
        }
    });
    let c = ctx.clone();
    bridge::forward_async(rx, move |server| {
        // Si la ventana ya se cerró no hay a quién avisar; el servidor se suelta aquí.
        *c.mpris.borrow_mut() = Some(server);
    });
    let c = ctx.clone();
    ctx.on_engine_event(move |ev| {
        if let Some(s) = c.mpris.borrow().as_ref() {
            s.on_event(ev);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeat_look_por_modo() {
        assert_eq!(repeat_look(RepeatMode::Off).0, "media-playlist-repeat-symbolic");
        assert_eq!(repeat_look(RepeatMode::All), ("media-playlist-repeat-symbolic", "player-repeat-all"));
        assert_eq!(repeat_look(RepeatMode::One), ("media-playlist-repeat-song-symbolic", "player-repeat-one"));
    }
}
