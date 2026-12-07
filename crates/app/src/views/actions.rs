//! Acciones de reproducción de todas las listas: doble clic, menú contextual (clic derecho,
//! pulsación larga y botón «…») y resolución asíncrona de las canciones de un álbum o una
//! playlist. La lógica de decisión vive en `vm::actions`; aquí solo hay GTK.
//!
//! Uso desde una lista virtualizada: en `setup` se llama a [`wire_row`] con el widget de la
//! fila (y su `MenuButton`, si lo hay) y en `bind` a [`bind_row`] con lo que representa la fila.
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use am_api::{ApiError, LibraryAdd, Song};
use library::{Query, Update};
use relm4::gtk::{self, gdk, gio, glib, prelude::*};

use super::{playlist_picker, Ctx};
use crate::bridge::run_async;
use crate::tr::tr;
use crate::vm::actions::{self as vm, Action, Target};
use crate::vm::detail::{add_to_library_message, is_library_playlist};

type Cb = Rc<dyn Fn()>;

/// Qué representa una fila enlazada.
#[derive(Clone, Default)]
pub struct RowSpec {
    /// Destino del menú contextual; `None` si la fila no tiene menú (artistas, cabeceras).
    pub target: Option<Target>,
    /// Clic simple (se retrasa el tiempo de doble clic para no pisar al doble).
    pub single: Option<Cb>,
    /// Doble clic.
    pub double: Option<Cb>,
    /// Menú propio (podcasts, radios) que sustituye al de `target`. Se evalúa al abrir el menú,
    /// así las etiquetas reflejan el estado de ese momento.
    pub custom_menu: Option<Rc<dyn Fn() -> Vec<(String, Cb)>>>,
    /// Entradas del menú de `target` que no se ofrecen (p. ej. «Ir al álbum» dentro de ese álbum).
    pub hidden: &'static [Action],
}

type Slot = Rc<RefCell<Option<RowSpec>>>;

const SLOT_KEY: &str = "atemusic-row-spec";

fn slot_of(w: &impl IsA<gtk::Widget>) -> Option<Slot> {
    // SAFETY: solo se escribe en `wire_row` con este mismo tipo.
    unsafe { w.data::<Slot>(SLOT_KEY).map(|p| p.as_ref().clone()) }
}

/// Enlaza la fila `row` (en `setup`): gestos y botón «…». Los datos llegan con [`bind_row`].
pub fn wire_row(ctx: &Ctx, row: &impl IsA<gtk::Widget>, button: Option<&gtk::MenuButton>) {
    let slot: Slot = Rc::default();
    // SAFETY: se lee con el mismo tipo en `slot_of`.
    unsafe { row.set_data(SLOT_KEY, slot.clone()) };

    // Clic simple / doble clic con el botón principal.
    let click = gtk::GestureClick::builder().button(gdk::BUTTON_PRIMARY).build();
    let pending: Rc<RefCell<Option<glib::SourceId>>> = Rc::default();
    {
        let slot = slot.clone();
        // Sin referencias fuertes a `row` (fila → controlador → closure → fila sería un ciclo):
        // la fila se obtiene del gesto y el botón es débil.
        let button = button.map(|b| b.downgrade());
        click.connect_pressed(move |g, n, x, y| {
            let Some(row) = g.widget() else { return };
            // Un clic sobre el botón «…» abre su menú: no es un clic sobre la fila.
            if let (Some(b), Some(hit)) = (button.as_ref().and_then(|b| b.upgrade()), row.pick(x, y, gtk::PickFlags::DEFAULT)) {
                if &hit == b.upcast_ref::<gtk::Widget>() || hit.is_ancestor(&b) {
                    return;
                }
            }
            if let Some(id) = pending.borrow_mut().take() {
                id.remove();
            }
            let Some(spec) = slot.borrow().clone() else { return };
            match n {
                1 => {
                    if let Some(single) = spec.single {
                        let delay = gtk::Settings::default().map_or(400, |s| s.gtk_double_click_time()).max(0) as u64;
                        let p = pending.clone();
                        let id = glib::timeout_add_local_once(Duration::from_millis(delay), move || {
                            p.borrow_mut().take();
                            single();
                        });
                        *pending.borrow_mut() = Some(id);
                    }
                }
                2 => {
                    if let Some(double) = spec.double {
                        double();
                    }
                }
                _ => {}
            }
        });
    }
    row.add_controller(click);

    // Clic derecho y pulsación larga: menú contextual en el punto pulsado.
    let secondary = gtk::GestureClick::builder().button(gdk::BUTTON_SECONDARY).build();
    {
        let (ctx, slot) = (ctx.clone(), slot.clone());
        secondary.connect_pressed(move |g, _, x, y| {
            g.set_state(gtk::EventSequenceState::Claimed);
            if let Some(row) = g.widget() {
                show_menu(&ctx, &row, &slot, x, y);
            }
        });
    }
    row.add_controller(secondary);
    let long = gtk::GestureLongPress::builder().touch_only(true).build();
    {
        let (ctx, slot) = (ctx.clone(), slot.clone());
        long.connect_pressed(move |g, x, y| {
            g.set_state(gtk::EventSequenceState::Claimed);
            if let Some(row) = g.widget() {
                show_menu(&ctx, &row, &slot, x, y);
            }
        });
    }
    row.add_controller(long);

    if let Some(btn) = button {
        let (ctx, slot) = (ctx.clone(), slot);
        btn.set_create_popup_func(move |b| {
            let Some(spec) = slot.borrow().clone() else { return };
            let Some((model, group)) = menu_of(&ctx, &spec) else { return };
            b.set_menu_model(Some(&model));
            b.insert_action_group("act", Some(&group));
        });
    }
}

/// Qué representa ahora la fila (en `bind`); `None` la deja inerte (en `unbind`).
pub fn bind_row(row: &impl IsA<gtk::Widget>, spec: Option<RowSpec>) {
    if let Some(slot) = slot_of(row) {
        *slot.borrow_mut() = spec;
    }
}

/// Menú y acciones de una fila: el propio (`custom_menu`) o el de su `target`.
fn menu_of(ctx: &Ctx, spec: &RowSpec) -> Option<(gio::Menu, gio::SimpleActionGroup)> {
    if let Some(custom) = &spec.custom_menu {
        let (menu, group) = (gio::Menu::new(), gio::SimpleActionGroup::new());
        for (i, (label, cb)) in custom().into_iter().enumerate() {
            let name = format!("c{i}");
            menu.append(Some(&label), Some(&format!("act.{name}")));
            let act = gio::SimpleAction::new(&name, None);
            act.connect_activate(move |_, _| cb());
            group.add_action(&act);
        }
        return Some((menu, group));
    }
    let target = spec.target.as_ref()?;
    Some((menu_model(target, spec.hidden), action_group(ctx, target)))
}

fn menu_model(t: &Target, hidden: &[Action]) -> gio::Menu {
    let m = gio::Menu::new();
    for a in vm::menu_items_except(t, hidden) {
        m.append(Some(&a.label()), Some(&format!("act.{}", a.name())));
    }
    m
}

fn action_group(ctx: &Ctx, t: &Target) -> gio::SimpleActionGroup {
    let g = gio::SimpleActionGroup::new();
    for a in Action::ALL {
        let act = gio::SimpleAction::new(a.name(), None);
        let (ctx, t) = (ctx.clone(), t.clone());
        act.connect_activate(move |_, _| run(&ctx, a, t.clone()));
        g.add_action(&act);
    }
    g
}

fn show_menu(ctx: &Ctx, row: &gtk::Widget, slot: &Slot, x: f64, y: f64) {
    let Some(spec) = slot.borrow().clone() else { return };
    let Some((model, group)) = menu_of(ctx, &spec) else { return };
    let pop = gtk::PopoverMenu::from_model(Some(&model));
    pop.set_has_arrow(false);
    pop.set_halign(gtk::Align::Start);
    pop.set_parent(row);
    pop.insert_action_group("act", Some(&group));
    pop.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
    pop.connect_closed(|p| {
        let p = p.clone();
        glib::idle_add_local_once(move || p.unparent());
    });
    pop.popup();
}

// ---- acciones ----

/// Ejecuta una entrada del menú sobre `target`, con toasts de confirmación y de error.
pub fn run(ctx: &Ctx, action: Action, target: Target) {
    if action == Action::CreateStation {
        ctx.create_station(&target);
        return;
    }
    if action == Action::PlayStation {
        if let Target::Station { id, name } = target {
            ctx.start_station(id, name);
        }
        return;
    }
    if action == Action::AddToLibrary {
        if let Some(add) = vm::library_add(&target) {
            add_to_library(ctx, add, |_| {});
        }
        return;
    }
    if action == Action::GoToAlbum {
        go_to_album(ctx, &target);
        return;
    }
    if action == Action::GoToArtist {
        go_to_artist(ctx, &target);
        return;
    }
    let c = ctx.clone();
    resolve_songs(ctx, &target, move |res| match res {
        Err(e) => c.shell.toast(&vm::load_failed_message(&e)),
        Ok(songs) if action == Action::AddToPlaylist => {
            let ids = vm::playable_ids(&songs);
            if ids.is_empty() {
                c.shell.toast(&vm::no_playable_message());
            } else {
                playlist_picker::present(&c, ids);
            }
        }
        Ok(songs) => {
            let empty = c.player.borrow().queue_ids().is_empty();
            match vm::queue_command(action, &songs, empty) {
                Some(cmd) => {
                    c.send(cmd);
                    if c.services.engine.is_some() {
                        c.shell.toast(&vm::queued_message(action, vm::playable_ids(&songs).len()));
                    }
                }
                None => c.shell.toast(&vm::no_playable_message()),
            }
        }
    });
}

/// «Ir al álbum»: id directo o búsqueda por nombre en el catálogo; toast si no aparece.
fn go_to_album(ctx: &Ctx, target: &Target) {
    let (album, artist) = match vm::album_lookup(target) {
        Some(vm::AlbumLookup::Id(id)) => {
            ctx.shell.navigate_to(&format!("album:{id}"));
            return;
        }
        Some(vm::AlbumLookup::Name { album, artist }) => (album, artist),
        None => return ctx.shell.toast(&vm::album_not_found_message()),
    };
    let lib = ctx.services.library.clone();
    let task = ctx.services.rt.spawn(async move { lib.album_by_name(&album, &artist).await });
    let c = ctx.clone();
    glib::spawn_future_local(async move {
        match task.await {
            Ok(Ok(Some(a))) => {
                c.shell.navigate_to(&format!("album:{}", a.id));
            }
            Ok(Ok(None)) => c.shell.toast(&vm::album_not_found_message()),
            Ok(Err(e)) => c.shell.toast(&vm::load_failed_message(&crate::user_error::api(&e))),
            Err(_) => c.shell.toast(&tr("error-no-response")),
        }
    });
}

/// «Ir al artista»: id directo o búsqueda por nombre en el catálogo; toast si no aparece.
fn go_to_artist(ctx: &Ctx, target: &Target) {
    let id = match vm::artist_lookup(target) {
        Some(vm::ArtistLookup::Id(id)) => {
            ctx.shell.navigate_to(&format!("artist:{id}"));
            return;
        }
        Some(vm::ArtistLookup::Name(name)) => name,
        None => return ctx.shell.toast(&vm::artist_not_found_message()),
    };
    let lib = ctx.services.library.clone();
    let task = ctx.services.rt.spawn(async move { lib.artist_by_name(&id).await });
    let c = ctx.clone();
    glib::spawn_future_local(async move {
        match task.await {
            Ok(Ok(Some(a))) => {
                c.shell.navigate_to(&format!("artist:{}", a.id));
            }
            Ok(Ok(None)) => c.shell.toast(&vm::artist_not_found_message()),
            Ok(Err(e)) => c.shell.toast(&vm::load_failed_message(&crate::user_error::api(&e))),
            Err(_) => c.shell.toast(&tr("error-no-response")),
        }
    });
}

/// Doble clic en un álbum o una playlist: sustituye la cola por sus canciones.
pub fn play_target(ctx: &Ctx, target: Target) {
    if let Target::Station { id, name } = target {
        return ctx.start_station(id, name);
    }
    let c = ctx.clone();
    resolve_songs(ctx, &target, move |res| match res {
        Err(e) => c.shell.toast(&vm::load_failed_message(&e)),
        Ok(songs) => match vm::double_click_container(&songs) {
            Some(cmd) => c.send(cmd),
            None => c.shell.toast(&vm::no_playable_message()),
        },
    });
}

/// Doble clic en la canción `index` de `songs`: sustituye la cola por la lista.
pub fn play_songs(ctx: &Ctx, songs: &[Song], index: usize) {
    match vm::double_click_song(songs, index) {
        Some(cmd) => ctx.send(cmd),
        None => ctx.shell.toast(&tr("action-song-unplayable")),
    }
}

/// «Añadir a la biblioteca» con toast, nuevo login si la sesión caducó y refresco de listas.
pub fn add_to_library(ctx: &Ctx, add: LibraryAdd, done: impl FnOnce(bool) + 'static) {
    let lib = ctx.services.library.clone();
    let later = add.clone();
    let task = ctx.services.rt.spawn(async move { lib.add_to_library(add).await });
    let c = ctx.clone();
    glib::spawn_future_local(async move {
        let Ok(r) = task.await else { return };
        if matches!(r, Err(ApiError::UserTokenInvalid)) {
            (c.relogin)();
        }
        c.shell.toast(&add_to_library_message(&r));
        if r.is_ok() {
            super::library::refresh_library();
            // Apple tarda en reflejar el alta: la relectura inmediata puede venir sin ella.
            let lib = c.services.library.clone();
            glib::timeout_add_local_once(std::time::Duration::from_secs(3), move || {
                lib.invalidate_added(&later);
                super::library::refresh_library();
            });
        }
        done(r.is_ok());
    });
}

/// Canciones de `target` (un álbum o una playlist se piden a `Library`, fuera del hilo de GTK);
/// `done` se llama en el hilo de GTK. Se usa la caché si la hay.
pub fn resolve_songs(ctx: &Ctx, target: &Target, done: impl FnOnce(Result<Vec<Song>, String>) + 'static) {
    let (id, album) = match target {
        Target::Song(s) => return done(Ok(vec![s.clone()])),
        Target::Album { id, .. } => (id.clone(), true),
        Target::Playlist { id } => (id.clone(), false),
        Target::Artist { .. } | Target::Station { .. } => return done(Ok(Vec::new())),
    };
    let lib = ctx.services.library.clone();
    run_async(ctx.services.rt.handle(), async move {
        let r = if album {
            first(lib.album(&id).await).await.map(|(_, s)| s)
        } else if is_library_playlist(&id) {
            first(lib.library_playlist(&id).await).await.map(|(_, s)| s)
        } else {
            first(lib.playlist(&id).await).await.map(|(_, s)| s)
        };
        r
    }, move |r| done(r.unwrap_or_else(|| Err(tr("error-no-response")))));
}

/// Primer valor útil de una `Query`: la caché o la primera actualización.
async fn first<T>(mut q: Query<T>) -> Result<T, String> {
    if let Some(c) = q.cached.take() {
        return Ok(c);
    }
    match q.updates.recv().await {
        Some(Update::Fresh(t)) => Ok(t),
        Some(Update::Failed { message, .. }) => Err(crate::user_error::with_detail("error-generic", &message)),
        None => Err(tr("error-no-response")),
    }
}

/// Botón «…» de una fila; lo enlaza [`wire_row`].
pub fn menu_button() -> gtk::MenuButton {
    gtk::MenuButton::builder()
        .icon_name("view-more-symbolic")
        .valign(gtk::Align::Center)
        .css_classes(["flat", "circular"])
        .tooltip_text(tr("action-more"))
        .build()
}
