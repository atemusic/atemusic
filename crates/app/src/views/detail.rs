//! Páginas de detalle (álbum, playlist, artista), apiladas sobre el contenido.
//!
//! Se abren con `ctx.shell.navigate_to("album:<id>" | "playlist:<id>" | "artist:<id>")` o con
//! [`open`]. Las playlists `p.…` (propias) usan `library_playlist`; el resto, `playlist`.
use std::cell::RefCell;
use std::future::Future;
use std::rc::Rc;

use library::{Query, Update};
use relm4::adw::{self, prelude::*};
use relm4::gtk::{self, gio, glib};

use super::art;
use super::icon_button::{action_button, library_look, set_look, ActionStyle};
use crate::vm::library::{art_px, shuffle_all};
use super::library::{art_picture, card_grid, fill_store, song_list, watch, StatePages};
use super::actions as act;
use super::{playlist_picker, Ctx};
use crate::tr::tr;
use crate::vm::actions::{Action, Target};
use crate::vm::detail::{is_library_playlist, DetailBody, DetailData, DetailRef, DetailVm};

pub fn register(ctx: &Ctx) {
    let c = ctx.clone();
    ctx.shell.connect_navigate(move |id| match DetailRef::parse(id) {
        Some(r) => {
            open(&c, r);
            true
        }
        None => false,
    });
}

struct DetailPage {
    vm: RefCell<DetailVm>,
    body: gtk::Box,
    states: StatePages,
    page: adw::NavigationPage,
    /// Acciones que no se ofrecen en sus canciones: dentro de un álbum, «Ir al álbum».
    hidden: &'static [Action],
}

/// Abre el detalle y lo apila en la ventana.
pub fn open(ctx: &Ctx, r: DetailRef) {
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let states = StatePages::new(&body, &tr("detail-empty"), "folder-symbolic");
    let view = adw::ToolbarView::new();
    view.add_top_bar(&adw::HeaderBar::new());
    view.set_content(Some(&states.root));
    let page = adw::NavigationPage::builder().title(tr("common-loading")).child(&view).build();
    let hidden: &'static [Action] = if matches!(r, DetailRef::Album(_)) { &[Action::GoToAlbum] } else { &[] };
    let d = Rc::new(DetailPage { vm: RefCell::new(DetailVm::from_query(None)), body, states, page: page.clone(), hidden });
    ctx.shell.push_detail(&page);
    let lib = ctx.services.library.clone();
    match r {
        DetailRef::Album(id) => run(ctx, &d, async move { lib.album(&id).await }),
        DetailRef::Playlist(id) if is_library_playlist(&id) => run(ctx, &d, async move { lib.library_playlist(&id).await }),
        DetailRef::Playlist(id) => run(ctx, &d, async move { lib.playlist(&id).await }),
        DetailRef::Artist(id) => run(ctx, &d, async move { lib.artist(&id).await }),
    }
}

fn run<T: Into<DetailData> + 'static>(ctx: &Ctx, d: &Rc<DetailPage>, fut: impl Future<Output = Query<T>> + 'static) {
    let (d1, d2, ctx1, ctx2) = (d.clone(), d.clone(), ctx.clone(), ctx.clone());
    watch(
        fut,
        move |cached| {
            if cached.is_some() {
                *d1.vm.borrow_mut() = DetailVm::from_query(cached.map(Into::into));
                render(&ctx1, &d1);
            }
        },
        move |u| {
            let u = match u {
                Update::Fresh(t) => {
                    ctx2.online();
                    Update::Fresh(t.into())
                }
                Update::Failed { message, auth } => Update::Failed { message, auth },
            };
            let (toast, relogin) = {
                let mut vm = d2.vm.borrow_mut();
                (vm.on_update(u), vm.take_relogin())
            };
            render(&ctx2, &d2);
            if relogin {
                (ctx2.relogin)();
            } else if let Some(t) = toast {
                ctx2.toast_offline(&t);
            }
        },
    );
}

fn render(ctx: &Ctx, d: &Rc<DetailPage>) {
    let vm = d.vm.borrow();
    d.states.show(vm.state(), |_| false);
    if let Some(data) = vm.items() {
        d.page.set_title(&data.title);
        while let Some(c) = d.body.first_child() {
            d.body.remove(&c);
        }
        d.body.append(&header(ctx, data));
        d.body.append(&body(ctx, data, d.hidden));
    }
}

fn header(ctx: &Ctx, data: &DetailData) -> gtk::Box {
    let row = gtk::Box::builder().orientation(gtk::Orientation::Horizontal).spacing(16).margin_top(12).margin_bottom(12).margin_start(16).margin_end(16).build();
    let pic = art_picture(128);
    art::show_art(ctx, &pic, data.artwork.as_ref(), art_px(128, pic.scale_factor()));
    row.append(&pic);
    let info = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(4).valign(gtk::Align::Center).hexpand(true).build();
    info.append(&gtk::Label::builder().label(&data.title).xalign(0.0).wrap(true).css_classes(["title-2"]).build());
    info.append(&gtk::Label::builder().label(&data.subtitle).xalign(0.0).wrap(true).css_classes(["dim-label"]).build());
    let actions = gtk::FlowBox::builder().selection_mode(gtk::SelectionMode::None).homogeneous(false).max_children_per_line(4).column_spacing(12).row_spacing(8).build();

    if matches!(data.body, DetailBody::Songs(_)) {
        let (col, play) = action_button("media-playback-start-symbolic", &tr("player-play"), ActionStyle::Primary);
        play.set_sensitive(data.can_play());
        let (c, cmd) = (ctx.clone(), data.play_command());
        play.connect_clicked(move |_| {
            if let Some(cmd) = cmd.clone() {
                c.send(cmd);
            }
        });
        actions.append(&col);
        let (col, shuffle) = action_button("media-playlist-shuffle-symbolic", &tr("detail-shuffle"), ActionStyle::Secondary);
        shuffle.set_sensitive(data.can_play());
        let (c, songs) = (ctx.clone(), data.songs().to_vec());
        shuffle.connect_clicked(move |_| {
            // Pista de inicio al azar entre las reproducibles (RandomState trae semilla del sistema).
            use std::hash::{BuildHasher, Hasher};
            let pick = std::collections::hash_map::RandomState::new().build_hasher().finish() as usize;
            for cmd in shuffle_all(&songs, pick).unwrap_or_default() {
                c.send(cmd);
            }
        });
        actions.append(&col);
    }
    if let Some(add) = data.library_add.clone() {
        let (icon, key) = library_look(false);
        let (col, b) = action_button(icon, &tr(key), ActionStyle::Secondary);
        let c = ctx.clone();
        b.connect_clicked(move |btn| {
            btn.set_sensitive(false);
            let btn = btn.clone();
            act::add_to_library(&c, add.clone(), move |ok| {
                btn.set_sensitive(!ok);
                let (icon, key) = library_look(ok);
                set_look(&btn, icon, &tr(key));
            });
        });
        actions.append(&col);
    }
    let ids = data.song_ids();
    if !ids.is_empty() {
        let (col, b) = action_button("atemusic-playlist-add-symbolic", &tr("action-add-to-playlist"), ActionStyle::Secondary);
        let c = ctx.clone();
        b.connect_clicked(move |_| playlist_picker::present(&c, ids.clone()));
        actions.append(&col);
    }
    info.append(&actions);
    row.append(&info);
    row
}

fn body(ctx: &Ctx, data: &DetailData, hidden: &'static [Action]) -> gtk::ScrolledWindow {
    let store = gio::ListStore::new::<glib::BoxedAnyObject>();
    let child: gtk::Widget = match &data.body {
        DetailBody::Songs(songs) => {
            fill_store(&store, songs.iter().cloned());
            song_list(ctx, &store, hidden).upcast()
        }
        DetailBody::Albums(albums) => {
            fill_store(&store, albums.iter().cloned());
            let c = ctx.clone();
            card_grid::<am_api::Album>(
                ctx,
                &store,
                |a| (a.name.clone(), a.artist_name.clone(), a.artwork.clone()),
                Target::album,
                move |a| open(&c, DetailRef::Album(a.id.clone())),
            )
            .upcast()
        }
    };
    gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).child(&child).build()
}
