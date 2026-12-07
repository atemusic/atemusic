//! Página «Buscar»: un único `ListView` virtualizado con cabeceras de sección.
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Instant;

use am_api::{Album, Artist, Artwork, Playlist, SearchResults, Song};
use relm4::adw::{self, prelude::*};
use relm4::gtk::{self, gio, glib};

use super::actions::{self, RowSpec};
use super::art;
use super::podcast_detail::{self, ShowRef};
use super::Ctx;
use crate::bridge::{forward_async, run_async, unblock};
use crate::tr::tr;
use crate::vm::actions::Target;
use crate::vm::follows::{FollowChange, SubscribeTarget};
use crate::vm::library::art_px;
use crate::vm::media::plain_art;
use crate::vm::net_error::{net_error_text, NetAction};
use crate::vm::radio::error_text as radio_error_text;
use podcasts::model::show_id;
use crate::vm::search::{QueryId, RowFlags, Section, SectionItems, SectionKind, SearchState, SearchVm, TopItem};

/// Lado lógico de la carátula de una fila.
const ART_SIZE: i32 = 48;

#[derive(Clone)]
enum Item {
    Header(String),
    /// Botón «Ver todas» / «Ver menos» al final de una sección.
    More(SectionKind, bool),
    Song(Song),
    Album(Album),
    Artist(Artist),
    Playlist(Playlist),
    Podcast(podcasts::SearchHit),
    Radio(radio::model::Station),
}

enum Msg {
    Results(QueryId, SearchResults),
    Podcasts(QueryId, Result<(Vec<podcasts::SearchHit>, Vec<bool>), String>),
    Radios(QueryId, Result<Vec<radio::model::Station>, String>),
    Failed(QueryId, String, bool),
    Toggle(SectionKind),
}

fn item_of(obj: &glib::Object) -> Option<Item> {
    obj.downcast_ref::<glib::BoxedAnyObject>().map(|b| b.borrow::<Item>().clone())
}

fn build_items(top: &[TopItem], sections: &[Section]) -> Vec<Item> {
    let mut v = Vec::new();
    if !top.is_empty() {
        v.push(Item::Header(tr("search-top-results")));
        v.extend(top.iter().cloned().map(|t| match t {
            TopItem::Artist(x) => Item::Artist(x),
            TopItem::Album(x) => Item::Album(x),
            TopItem::Song(x) => Item::Song(x),
            TopItem::Playlist(x) => Item::Playlist(x),
        }));
    }
    for s in sections {
        let title = match &s.items {
            SectionItems::Songs(_) => tr("library-songs"),
            SectionItems::Artists(_) => tr("library-artists"),
            SectionItems::Albums(_) => tr("library-albums"),
            SectionItems::Playlists(_) => tr("library-playlists"),
            SectionItems::Podcasts(_) => tr("sidebar-podcasts"),
            SectionItems::Radios(_) => tr("sidebar-radios"),
        };
        v.push(Item::Header(title));
        match &s.items {
            SectionItems::Songs(x) => v.extend(x.iter().cloned().map(Item::Song)),
            SectionItems::Artists(x) => v.extend(x.iter().cloned().map(Item::Artist)),
            SectionItems::Albums(x) => v.extend(x.iter().cloned().map(Item::Album)),
            SectionItems::Playlists(x) => v.extend(x.iter().cloned().map(Item::Playlist)),
            SectionItems::Podcasts(x) => v.extend(x.iter().cloned().map(Item::Podcast)),
            SectionItems::Radios(x) => v.extend(x.iter().cloned().map(Item::Radio)),
        }
        if s.has_more {
            v.push(Item::More(s.kind, s.expanded));
        }
    }
    v
}

struct RowParts {
    root: gtk::Box,
    header: gtk::Label,
    body: gtk::Box,
    more: gtk::Button,
    image: gtk::Image,
    title: gtk::Label,
    subtitle: gtk::Label,
    menu: gtk::MenuButton,
}

fn build_row(ctx: &Ctx) -> RowParts {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let header = gtk::Label::builder().xalign(0.0).css_classes(["title-4"]).build();
    header.set_margin_top(12);
    header.set_margin_bottom(4);
    header.set_margin_start(12);
    let body = gtk::Box::builder().orientation(gtk::Orientation::Horizontal).spacing(12).build();
    body.set_margin_top(4);
    body.set_margin_bottom(4);
    body.set_margin_start(12);
    body.set_margin_end(12);
    let image = gtk::Image::builder().pixel_size(ART_SIZE).css_classes(["card"]).build();
    image.set_icon_name(Some("audio-x-generic-symbolic"));
    let texts = gtk::Box::builder().orientation(gtk::Orientation::Vertical).valign(gtk::Align::Center).hexpand(true).build();
    let title = gtk::Label::builder().xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).build();
    let subtitle =
        gtk::Label::builder().xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["dim-label", "caption"]).build();
    texts.append(&title);
    texts.append(&subtitle);
    let menu = actions::menu_button();
    actions::wire_row(ctx, &root, Some(&menu));

    body.append(&image);
    body.append(&texts);
    body.append(&menu);
    let more = gtk::Button::builder().css_classes(["flat"]).halign(gtk::Align::Start).margin_start(12).margin_bottom(4).build();
    root.append(&header);
    root.append(&body);
    root.append(&more);
    RowParts { root, header, body, more, image, title, subtitle, menu }
}

fn art_of(item: &Item) -> Option<Artwork> {
    match item {
        Item::Song(s) => s.artwork.clone(),
        Item::Album(a) => a.artwork.clone(),
        Item::Artist(a) => a.artwork.clone(),
        Item::Playlist(p) => p.artwork.clone(),
        Item::Podcast(h) => h.artwork_url.clone().map(plain_art),
        Item::Radio(st) => st.favicon_url.clone().map(plain_art),
        Item::Header(_) | Item::More(..) => None,
    }
}

pub fn register(ctx: &Ctx) {
    let vm = Rc::new(RefCell::new(SearchVm::default()));
    let subs = Rc::new(RowFlags::default());
    let favs = Rc::new(RowFlags::default());
    // Cualquier cambio (aquí o en otra página) fija la celda de las filas; `Weak` para no alargar su vida.
    {
        let (subs, favs) = (Rc::downgrade(&subs), Rc::downgrade(&favs));
        ctx.on_follow(move |ch| match ch {
            FollowChange::Show { id, subscribed } => {
                if let Some(s) = subs.upgrade() {
                    s.seed(id, *subscribed);
                }
            }
            FollowChange::Station { id, favorite } => {
                if let Some(f) = favs.upgrade() {
                    f.seed(id, *favorite);
                }
            }
        });
    }
    let store = gio::ListStore::new::<glib::BoxedAnyObject>();
    let (tx, rx) = async_channel::unbounded::<Msg>();

    // El campo es el de la barra lateral (compartido): esta página solo pinta resultados.
    let entry = ctx.shell.sidebar.search_entry().clone();

    let status = adw::StatusPage::builder().icon_name("system-search-symbolic").title(tr("sidebar-search")).build();
    let selection = gtk::NoSelection::new(Some(store.clone()));
    let factory = gtk::SignalListItemFactory::new();

    {
        let setup_ctx = ctx.clone();
        let setup_tx = tx.clone();
        factory.connect_setup(move |_, obj| {
            let Some(li) = obj.downcast_ref::<gtk::ListItem>() else { return };
            let parts = build_row(&setup_ctx);
            li.set_child(Some(&parts.root));
            let (root, tx) = (parts.root.clone(), setup_tx.clone());
            parts.more.connect_clicked(move |_| {
                // SAFETY: escrito en `connect_bind` con este mismo tipo.
                if let Some(k) = unsafe { root.data::<SectionKind>("kind").map(|k| *k.as_ref()) } {
                    let _ = tx.try_send(Msg::Toggle(k));
                }
            });
            // Guarda las piezas en el propio widget raíz para recuperarlas al enlazar.
            // SAFETY: solo se lee con el mismo tipo en este módulo.
            unsafe { parts.root.set_data("parts", Rc::new(parts.clone_parts())) };
        });
        let (ctx, subs, favs) = (ctx.clone(), subs.clone(), favs.clone());
        factory.connect_bind(move |_, obj| {
            let Some(li) = obj.downcast_ref::<gtk::ListItem>() else { return };
            let (Some(child), Some(item)) = (li.child(), li.item().as_ref().and_then(item_of)) else { return };
            // SAFETY: escrito en `connect_setup` con este mismo tipo.
            let Some(p) = (unsafe { child.data::<Rc<Parts>>("parts").map(|p| p.as_ref().clone()) }) else { return };
            li.set_activatable(false);
            li.set_selectable(false);
            let is_header = matches!(item, Item::Header(_));
            let more = matches!(item, Item::More(..));
            p.header.set_visible(is_header);
            p.body.set_visible(!is_header && !more);
            p.more.set_visible(more);
            p.menu.set_visible(has_menu(&item));
            actions::bind_row(&child, Some(row_spec(&ctx, &item, &subs, &favs)));
            match &item {
                Item::Header(t) => p.header.set_label(t),
                Item::More(kind, expanded) => {
                    p.more.set_label(&if *expanded { tr("common-show-less") } else { tr("common-show-all") });
                    // SAFETY: se lee con el mismo tipo en el manejador del botón.
                    unsafe { child.set_data("kind", *kind) };
                }
                Item::Song(s) => {
                    p.title.set_label(&s.name);
                    p.subtitle.set_label(&format!("{} · {}", s.artist_name, s.album_name));
                }
                Item::Album(a) => {
                    p.title.set_label(&a.name);
                    p.subtitle.set_label(&format!("{} · {}", tr("kind-album"), a.artist_name));
                }
                Item::Artist(a) => {
                    p.title.set_label(&a.name);
                    p.subtitle.set_label(&tr("kind-artist"));
                }
                Item::Podcast(h) => {
                    p.title.set_label(&h.title);
                    p.subtitle.set_label(&format!("{} · {}", tr("kind-podcast"), h.author));
                }
                Item::Radio(st) => {
                    p.title.set_label(&st.name);
                    p.subtitle.set_label(&format!("{} · {}", tr("kind-radio"), crate::vm::radio::card_subtitle(st)));
                }
                Item::Playlist(pl) => {
                    p.title.set_label(&pl.name);
                    p.subtitle.set_label(&format!("{} · {}", tr("kind-playlist"), pl.curator_name.clone().unwrap_or_default()));
                }
            }
            let art = art_of(&item);
            art::show_art(&ctx, &p.image, art.as_ref(), art_px(ART_SIZE, p.image.scale_factor()));
        });
    }

    factory.connect_unbind(|_, obj| {
        let Some(li) = obj.downcast_ref::<gtk::ListItem>() else { return };
        let Some(child) = li.child() else { return };
        actions::bind_row(&child, None);
        // SAFETY: escrito en `connect_setup` con este mismo tipo.
        if let Some(p) = unsafe { child.data::<Rc<Parts>>("parts").map(|p| p.as_ref().clone()) } {
            art::cancel_art(&p.image);
        }
    });
    let list = gtk::ListView::new(Some(selection), Some(factory));
    list.add_css_class("navigation-sidebar");
    let scroller = gtk::ScrolledWindow::builder().child(&list).vexpand(true).hscrollbar_policy(gtk::PolicyType::Never).build();
    let stack = gtk::Stack::new();
    stack.add_named(&status, Some("status"));
    stack.add_named(&scroller, Some("list"));
    stack.set_visible_child_name("status");

    let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    page.append(&stack);
    ctx.shell.pages.register("search", &tr("sidebar-search"), &page);

    // Pinta el estado del view-model.
    let render = {
        let (vm, store, stack, status) = (vm.clone(), store.clone(), stack.clone(), status.clone());
        Rc::new(move || {
            let mut fresh: Vec<glib::BoxedAnyObject> = Vec::new();
            // Podcasts y radios pueden llegar antes que Apple, o Apple fallar: se pintan igual.
            let extra = vm.borrow().has_extra() && !matches!(vm.borrow().state(), SearchState::Empty | SearchState::Results(_));
            if extra {
                let items = {
                    let v = vm.borrow();
                    build_items(&[], &v.sections())
                };
                fresh = items.into_iter().map(glib::BoxedAnyObject::new).collect();
                stack.set_visible_child_name("list");
            } else {
            match vm.borrow().state() {
                SearchState::Empty => {
                    status.set_icon_name(Some("system-search-symbolic"));
                    status.set_title(&tr("sidebar-search"));
                    status.set_description(None);
                    stack.set_visible_child_name("status");
                }
                SearchState::Loading => {
                    status.set_icon_name(Some("content-loading-symbolic"));
                    status.set_title(&tr("search-searching"));
                    status.set_description(None);
                    stack.set_visible_child_name("status");
                }
                SearchState::Error(m) => {
                    status.set_icon_name(Some("dialog-warning-symbolic"));
                    status.set_title(&tr("search-failed"));
                    status.set_description(Some(m));
                    stack.set_visible_child_name("status");
                }
                SearchState::Results(_) => {
                    let items = {
                        let v = vm.borrow();
                        build_items(&v.top(), &v.sections())
                    };
                    if items.is_empty() {
                        if !vm.borrow().no_results() {
                            // Faltan respuestas de podcasts o radios.
                            status.set_icon_name(Some("content-loading-symbolic"));
                            status.set_title(&tr("search-searching"));
                            status.set_description(None);
                            stack.set_visible_child_name("status");
                        } else {
                        status.set_icon_name(Some("system-search-symbolic"));
                        status.set_title(&tr("browse-no-results"));
                        status.set_description(None);
                        stack.set_visible_child_name("status");
                        }
                    } else {
                        fresh = items.into_iter().map(glib::BoxedAnyObject::new).collect();
                        stack.set_visible_child_name("list");
                    }
                }
            }
            }
            // Un único cambio de modelo (una sola señal `items-changed`).
            store.splice(0, store.n_items(), &fresh);
        })
    };

    // Respuestas de la red.
    {
        let (vm, render, ctx, subs, favs) = (vm.clone(), render.clone(), ctx.clone(), subs.clone(), favs.clone());
        forward_async(rx, move |m| match m {
            Msg::Results(q, r) => {
                vm.borrow_mut().on_results(q, r);
                render();
            }
            Msg::Podcasts(q, r) => {
                let r = r.map(|(hits, subscribed)| {
                    // El estado «suscrito» se leyó fuera del hilo de GTK.
                    for (h, s) in hits.iter().zip(subscribed) {
                        subs.seed(&show_id(&h.feed_url), s);
                    }
                    hits
                });
                vm.borrow_mut().on_podcasts(q, r);
                render();
            }
            Msg::Radios(q, r) => {
                if let Ok(stations) = &r {
                    for st in stations {
                        favs.seed(&st.id, st.favorite);
                    }
                }
                vm.borrow_mut().on_radios(q, r);
                render();
            }
            Msg::Toggle(kind) => {
                vm.borrow_mut().toggle_section(kind);
                render();
            }
            Msg::Failed(q, e, auth) => {
                let (toast, relogin) = {
                    let mut v = vm.borrow_mut();
                    (v.on_failed(q, e, auth), v.take_relogin())
                };
                // Con resultados en caché el fallo no cambia lo mostrado: no se repinta.
                if let Some(t) = toast {
                    ctx.shell.toast(&t);
                } else {
                    render();
                }
                if relogin {
                    (ctx.relogin)();
                }
            }
        });
    }

    // Debounce: cada cambio programa una comprobación; solo la última supera los 300 ms.
    {
        let (vm, render, ctx, tx) = (vm.clone(), render.clone(), ctx.clone(), tx.clone());
        entry.connect_search_changed(move |e| {
            let text = e.text().to_string();
            if vm.borrow_mut().on_input(&text, Instant::now()).is_none() && text.trim().is_empty() {
                render();
            }
            let (vm, render, ctx, tx, e) = (vm.clone(), render.clone(), ctx.clone(), tx.clone(), e.clone());
            glib::timeout_add_local_once(crate::vm::search::DEBOUNCE + std::time::Duration::from_millis(20), move || {
                let text = e.text().to_string();
                let q = vm.borrow_mut().on_input(&text, Instant::now());
                if let Some(q) = q {
                    let term = vm.borrow().term().to_owned();
                    render();
                    spawn_query(&ctx, term, q, tx);
                }
            });
        });
    }

    // Intro reintenta una búsqueda fallida con el mismo texto.
    {
        let (vm, ctx, tx) = (vm.clone(), ctx.clone(), tx.clone());
        let render = render.clone();
        entry.connect_activate(move |_| {
            let q = vm.borrow_mut().retry();
            if let Some(q) = q {
                let term = vm.borrow().term().to_owned();
                render();
                spawn_query(&ctx, term, q, tx.clone());
            }
        });
    }
}

fn target_of(item: &Item) -> Option<Target> {
    match item {
        Item::Song(s) => Some(Target::Song(s.clone())),
        Item::Album(a) => Some(Target::album(a)),
        Item::Playlist(p) => Some(Target::Playlist { id: p.id.clone() }),
        Item::Artist(a) => Some(Target::Artist { id: a.id.clone() }),
        Item::Podcast(_) | Item::Radio(_) | Item::Header(_) | Item::More(..) => None,
    }
}

fn has_menu(item: &Item) -> bool {
    target_of(item).is_some() || matches!(item, Item::Podcast(_) | Item::Radio(_))
}

/// Clic simple: abre la ficha (álbum, artista, playlist) o nada (canción). Doble clic:
/// reproduce, sustituyendo la cola (una canción suelta, o todas las de un álbum o playlist).
fn row_spec(ctx: &Ctx, item: &Item, subs: &RowFlags, favs: &RowFlags) -> RowSpec {
    let open = |route: String| -> Option<Rc<dyn Fn()>> {
        let ctx = ctx.clone();
        Some(Rc::new(move || {
            if !ctx.shell.navigate_to(&route) {
                ctx.shell.toast(&tr("search-detail-unavailable"));
            }
        }))
    };
    let target = target_of(item);
    let double: Option<Rc<dyn Fn()>> = match item {
        Item::Song(s) => {
            let (ctx, s) = (ctx.clone(), s.clone());
            Some(Rc::new(move || actions::play_songs(&ctx, std::slice::from_ref(&s), 0)))
        }
        Item::Album(_) | Item::Playlist(_) => target.clone().map(|t| {
            let ctx = ctx.clone();
            Rc::new(move || actions::play_target(&ctx, t.clone())) as Rc<dyn Fn()>
        }),
        _ => None,
    };
    if let Item::Podcast(h) = item {
        return podcast_spec(ctx, h, subs.cell(&show_id(&h.feed_url)));
    }
    if let Item::Radio(st) = item {
        return radio_spec(ctx, st, favs.cell(&st.id));
    }
    let single = match item {
        Item::Album(a) => open(format!("album:{}", a.id)),
        Item::Artist(a) => open(format!("artist:{}", a.id)),
        Item::Playlist(p) => open(format!("playlist:{}", p.id)),
        _ => None,
    };
    RowSpec { target, single, double, custom_menu: None, hidden: &[] }
}

fn podcast_spec(ctx: &Ctx, hit: &podcasts::SearchHit, subscribed: Rc<Cell<bool>>) -> RowSpec {
    let go: Rc<dyn Fn()> = {
        let (ctx, hit) = (ctx.clone(), hit.clone());
        Rc::new(move || podcast_detail::open(&ctx, ShowRef::Hit(hit.clone())))
    };
    let menu: Rc<dyn Fn() -> Vec<(String, Rc<dyn Fn()>)>> = {
        let (ctx, hit, go) = (ctx.clone(), hit.clone(), go.clone());
        Rc::new(move || {
            let is_subscribed = subscribed.get();
            let toggle: Rc<dyn Fn()> = {
                let (ctx, hit, cell) = (ctx.clone(), hit.clone(), subscribed.clone());
                Rc::new(move || toggle_subscription(&ctx, hit.clone(), !cell.get()))
            };
            let latest: Rc<dyn Fn()> = {
                let (ctx, hit) = (ctx.clone(), hit.clone());
                Rc::new(move || play_latest(&ctx, hit.clone()))
            };
            vec![
                (if is_subscribed { tr("podcast-unsubscribe") } else { tr("podcast-subscribe") }, toggle),
                (tr("search-go-to-podcast"), go.clone()),
                (tr("podcast-play-latest"), latest),
            ]
        })
    };
    RowSpec { target: None, single: Some(go), double: None, custom_menu: Some(menu), hidden: &[] }
}

fn toggle_subscription(ctx: &Ctx, hit: podcasts::SearchHit, subscribe: bool) {
    let c = ctx.clone();
    // La celda de la fila la fija el oyente de `register`, no este `done`.
    ctx.set_subscribed(SubscribeTarget::Hit(hit), subscribe, move |res| match res {
        Some(Ok(_)) => c.shell.toast(&if subscribe { tr("podcast-subscribed") } else { tr("podcast-unsubscribed") }),
        Some(Err(e)) => c.shell.toast(&net_error_text(&e, NetAction::Search)),
        None => c.shell.toast(&tr("error-no-response")),
    });
}

/// «Reproducir el último episodio»: refresca el feed si el programa no está guardado o no tiene
/// episodios y toma el más reciente.
fn play_latest(ctx: &Ctx, hit: podcasts::SearchHit) {
    let svc = ctx.services.podcasts.clone();
    let (c, title) = (ctx.clone(), hit.title.clone());
    run_async(ctx.services.rt.handle(), async move {
        let id = show_id(&hit.feed_url);
        let store = svc.store().clone();
        let first = |store: std::sync::Arc<podcasts::store::Store>, id: String| async move {
            unblock(move || store.episodes(&id).ok().and_then(|e| e.into_iter().next()))
                .await
                .flatten()
        };
        if let Some(ep) = first(store.clone(), id.clone()).await {
            return Ok(Some(ep.id));
        }
        svc.refresh(&hit.feed_url).await?;
        Ok::<_, podcasts::NetError>(first(store, id).await.map(|e| e.id))
    }, move |res| {
        match res {
            Some(Ok(Some(id))) => c.play_episode(&id),
            Some(Ok(None)) => c.shell.toast(&tr("podcast-no-episodes")),
            Some(Err(e)) => c.shell.toast(&net_error_text(&e, NetAction::Refresh(&title))),
            None => c.shell.toast(&tr("error-no-response")),
        }
    });
}

fn radio_spec(ctx: &Ctx, st: &radio::model::Station, fav_cell: Rc<Cell<bool>>) -> RowSpec {
    let play: Rc<dyn Fn()> = {
        let (ctx, st) = (ctx.clone(), st.clone());
        Rc::new(move || ctx.play_station_entry(&st))
    };
    let menu: Rc<dyn Fn() -> Vec<(String, Rc<dyn Fn()>)>> = {
        let (ctx, st, play) = (ctx.clone(), st.clone(), play.clone());
        Rc::new(move || {
            let fav: Rc<dyn Fn()> = {
                let (ctx, st, cell) = (ctx.clone(), st.clone(), fav_cell.clone());
                Rc::new(move || set_favorite(&ctx, st.clone(), cell.clone()))
            };
            vec![
                (tr("player-play"), play.clone()),
                (if fav_cell.get() { tr("radio-remove-favorite") } else { tr("radio-add-favorite") }, fav),
            ]
        })
    };
    RowSpec { target: None, single: None, double: Some(play), custom_menu: Some(menu), hidden: &[] }
}

fn set_favorite(ctx: &Ctx, st: radio::model::Station, cell: Rc<Cell<bool>>) {
    let want = !cell.get();
    let c = ctx.clone();
    // La celda de la fila la fija el oyente de `register`, no este `done`.
    ctx.set_favorite(st, want, move |res| {
        if let Some(Ok(_)) = res {
            c.shell.toast(&if want { tr("radio-added-favorite") } else { tr("radio-removed-favorite") });
        } else {
            c.shell.toast(&tr("radio-save-failed"));
        }
    });
}

fn spawn_query(ctx: &Ctx, term: String, q: QueryId, tx: async_channel::Sender<Msg>) {
    let lib = ctx.services.library.clone();
    {
        let (tx2, term2) = (tx.clone(), term.clone());
        let (svc, tx, term, country) = (ctx.services.podcasts.clone(), tx.clone(), term.clone(), lib.storefront().to_owned());
        ctx.services.rt.spawn(async move {
            let r = match svc.search(&term, &country).await {
                Ok(hits) => {
                    // El estado «suscrito» se consulta aquí, fuera del hilo de GTK.
                    let store = svc.store().clone();
                    let hs = hits.clone();
                    let subscribed = unblock(move || {
                        hs.iter()
                            .map(|h| store.show(&show_id(&h.feed_url)).ok().flatten().is_some_and(|s| s.subscribed))
                            .collect::<Vec<_>>()
                    })
                    .await
                    .unwrap_or_else(|| vec![false; hits.len()]);
                    Ok((hits, subscribed))
                }
                Err(e) => Err(net_error_text(&e, NetAction::Search)),
            };
            let _ = tx.send(Msg::Podcasts(q, r)).await;
        });
        let (svc, tx, term) = (ctx.services.radio.clone(), tx2, term2);
        ctx.services.rt.spawn(async move {
            let r = svc.search(&term).await.map_err(|e| radio_error_text(&e));
            let _ = tx.send(Msg::Radios(q, r)).await;
        });
    }
    ctx.services.rt.spawn(async move {
        let mut query = lib.search(&term).await;
        if let Some(c) = query.cached.take() {
            let _ = tx.send(Msg::Results(q, c)).await;
        }
        while let Some(u) = query.updates.recv().await {
            let m = match u {
                library::Update::Fresh(r) => Msg::Results(q, r),
                library::Update::Failed { message, auth } => Msg::Failed(q, message, auth),
            };
            let _ = tx.send(m).await;
        }
    });
}

#[derive(Clone)]
struct Parts {
    header: gtk::Label,
    body: gtk::Box,
    more: gtk::Button,
    image: gtk::Image,
    title: gtk::Label,
    subtitle: gtk::Label,
    menu: gtk::MenuButton,
}

impl RowParts {
    fn clone_parts(&self) -> Parts {
        Parts {
            header: self.header.clone(),
            body: self.body.clone(),
            more: self.more.clone(),
            image: self.image.clone(),
            title: self.title.clone(),
            subtitle: self.subtitle.clone(),
            menu: self.menu.clone(),
        }
    }
}
