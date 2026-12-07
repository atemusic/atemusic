//! Páginas de la biblioteca (Playlists, Álbumes, Canciones) y utilidades compartidas por las
//! vistas de la Tarea 4: carátulas asíncronas con caché LRU, listas de canciones y tarjetas
//! virtualizadas (`ListView`/`GridView`).
use std::cell::{Cell, RefCell};
use std::marker::PhantomData;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::Arc;

use am_api::{Album, Artwork, LibraryPlaylist, Song};
use library::{Library, Query, Update};
use relm4::adw::{self, prelude::*};
use relm4::gtk::{self, gio, glib};

use super::actions::{self, RowSpec};
use super::art;
use super::sidebar::{ID_LIB_ALBUMS, ID_LIB_PLAYLISTS, ID_LIB_SONGS, PLAYLIST_ART_PX};
use super::Ctx;
use crate::tr::tr;
use crate::vm::detail::DetailRef;
use crate::vm::actions::{Action, Target};
use crate::vm::library::{art_px, split_update, LoadState, LoadVm};

thread_local! {
    /// Vuelve a consultar las tres listas de la biblioteca (tras escrituras o con «Actualizar»).
    static REFRESH: RefCell<Vec<Rc<dyn Fn()>>> = const { RefCell::new(Vec::new()) };
}

/// Pide refrescar las listas de la biblioteca (las que estén al día no hacen nada).
pub fn refresh_library() {
    let fs = REFRESH.with(|r| r.borrow().clone());
    for f in fs {
        f();
    }
}

/// Registra una página (Home, Recientes…) en el mecanismo de refresco global.
pub(crate) fn register_refresh(f: Rc<dyn Fn()>) {
    REFRESH.with(|r| r.borrow_mut().push(f));
}

/// Espera una `Query` en el hilo de GTK: `on_cached` una vez y `on_update` por cada
/// actualización. Si no había caché y el canal se cierra sin respuesta, llama a `on_update`
/// con un fallo (nunca se queda cargando).
pub(crate) fn watch<T: 'static>(
    fut: impl Future<Output = Query<T>> + 'static,
    on_cached: impl FnOnce(Option<T>) + 'static,
    on_update: impl Fn(Update<T>) + 'static,
) {
    glib::spawn_future_local(async move {
        let mut q = fut.await;
        let cached = q.cached.take();
        let had_cache = cached.is_some();
        on_cached(cached);
        let mut got = false;
        while let Some(u) = q.updates.recv().await {
            got = true;
            on_update(u);
        }
        if !had_cache && !got {
            on_update(Update::Failed { message: "no response".into(), auth: false });
        }
    });
}

pub(crate) fn card_label(text: &str, css: &[&str]) -> gtk::Label {
    gtk::Label::builder().label(text).xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(css.iter().map(|s| s.to_string()).collect::<Vec<_>>()).build()
}

pub(crate) fn art_picture(size: i32) -> gtk::Picture {
    let p = gtk::Picture::builder()
        .content_fit(gtk::ContentFit::Cover)
        .can_shrink(true)
        .width_request(size)
        .height_request(size)
        .css_classes(["card"])
        .build();
    p.set_overflow(gtk::Overflow::Hidden);
    p
}

fn fmt_duration(ms: u64) -> String {
    let s = ms / 1000;
    format!("{}:{:02}", s / 60, s % 60)
}

pub(crate) fn songs_in(store: &gio::ListStore) -> Vec<Song> {
    (0..store.n_items())
        .filter_map(|i| store.item(i).and_downcast::<glib::BoxedAnyObject>())
        .map(|o| o.borrow::<Song>().clone())
        .collect()
}

pub(crate) fn fill_store<T: 'static>(store: &gio::ListStore, items: impl IntoIterator<Item = T>) {
    let objs: Vec<glib::BoxedAnyObject> = items.into_iter().map(glib::BoxedAnyObject::new).collect();
    store.splice(0, store.n_items(), &objs);
}

/// Lista virtualizada de canciones. Doble clic: sustituye la cola por la lista y empieza ahí;
/// clic derecho, pulsación larga y «…» abren el menú de acciones (`views::actions`).
pub(crate) fn song_list(ctx: &Ctx, store: &gio::ListStore, hidden: &'static [Action]) -> gtk::ListView {
    let factory = gtk::SignalListItemFactory::new();
    let c = ctx.clone();
    factory.connect_setup(move |_, obj| {
        let Some(item) = obj.downcast_ref::<gtk::ListItem>() else { return };
        let row = gtk::Box::builder().orientation(gtk::Orientation::Horizontal).spacing(12).margin_top(6).margin_bottom(6).margin_start(12).margin_end(6).build();
        row.append(&art_picture(40));
        let text = gtk::Box::builder().orientation(gtk::Orientation::Vertical).hexpand(true).valign(gtk::Align::Center).build();
        text.append(&card_label("", &[]));
        text.append(&card_label("", &["dim-label", "caption"]));
        row.append(&text);
        row.append(&gtk::Label::builder().css_classes(["dim-label", "numeric"]).build());

        let mb = actions::menu_button();
        row.append(&mb);
        actions::wire_row(&c, &row, Some(&mb));
        item.set_child(Some(&row));
    });
    let (c, bind_store) = (ctx.clone(), store.clone());
    factory.connect_bind(move |_, obj| {
        let Some(item) = obj.downcast_ref::<gtk::ListItem>() else { return };
        let Some(o) = item.item().and_downcast::<glib::BoxedAnyObject>() else { return };
        let Some(row) = item.child().and_downcast::<gtk::Box>() else { return };
        let song = o.borrow::<Song>();
        item.set_activatable(false);
        {
            let (c, st, it) = (c.clone(), bind_store.clone(), item.clone());
            actions::bind_row(
                &row,
                Some(RowSpec {
                    target: Some(Target::Song(song.clone())),
                    single: None,
                    double: Some(Rc::new(move || actions::play_songs(&c, &songs_in(&st), it.position() as usize))),
                    hidden,
                    ..Default::default()
                }),
            );
        }
        let pic = row.first_child().and_downcast::<gtk::Picture>();
        let text = pic.as_ref().and_then(|p| p.next_sibling()).and_downcast::<gtk::Box>();
        if let Some(text) = text {
            if let Some(l) = text.first_child().and_downcast::<gtk::Label>() {
                l.set_label(&song.name);
                l.set_sensitive(song.playable);
                if let Some(l2) = l.next_sibling().and_downcast::<gtk::Label>() {
                    l2.set_label(&format!("{} — {}", song.artist_name, song.album_name));
                }
            }
            if let Some(dur) = text.next_sibling().and_downcast::<gtk::Label>() {
                dur.set_label(&fmt_duration(song.duration_ms));
            }
        }
        if let Some(pic) = pic {
            art::show_art(&c, &pic, song.artwork.as_ref(), art_px(40, pic.scale_factor()));
        }
    });
    factory.connect_unbind(move |_, obj| {
        let Some(item) = obj.downcast_ref::<gtk::ListItem>() else { return };
        if let Some(row) = item.child() {
            actions::bind_row(&row, None);
        }
        if let Some(pic) = item.child().and_then(|r| r.first_child()).and_downcast::<gtk::Picture>() {
            art::cancel_art(&pic);
        }
    });
    // Un clic solo selecciona (sin reproducir); el doble clic lo atiende `actions`.
    let selection = gtk::SingleSelection::builder().model(store).autoselect(false).can_unselect(true).build();
    let view = gtk::ListView::new(Some(selection), Some(factory));
    view.add_css_class("rich-list");
    view
}

/// Datos de una tarjeta: (título, subtítulo, carátula).
pub(crate) type CardInfo = (String, String, Option<Artwork>);

/// Lado de la carátula de una tarjeta (px lógicos).
pub(crate) const CARD_ART_PX: i32 = 150;

/// Fábrica de tarjetas compartida por la rejilla y las secciones de la Home. Clic simple:
/// `on_open`; doble clic: reproduce `target`; clic derecho, pulsación larga y «…»: menú. La
/// carátula se muestra con `art::show_art` y se cancela con `art::cancel_art` en `unbind`.
pub(crate) fn card_factory<T: Clone + 'static>(
    ctx: &Ctx,
    info: impl Fn(&T) -> CardInfo + 'static,
    target: impl Fn(&T) -> Target + 'static,
    on_open: impl Fn(&T) + 'static,
) -> gtk::SignalListItemFactory {
    let factory = gtk::SignalListItemFactory::new();
    let c = ctx.clone();
    factory.connect_setup(move |_, obj| {
        let Some(item) = obj.downcast_ref::<gtk::ListItem>() else { return };
        let card = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(4).margin_top(8).margin_bottom(8).margin_start(8).margin_end(8).build();
        let pic = art_picture(CARD_ART_PX);
        card.append(&pic);
        let line = gtk::Box::builder().orientation(gtk::Orientation::Horizontal).spacing(4).width_request(CARD_ART_PX).build();
        let texts = gtk::Box::builder().orientation(gtk::Orientation::Vertical).hexpand(true).valign(gtk::Align::Center).build();
        texts.append(&card_label("", &["heading"]));
        texts.append(&card_label("", &["dim-label", "caption"]));
        line.append(&texts);
        let mb = actions::menu_button();
        line.append(&mb);
        card.append(&line);
        actions::wire_row(&c, &card, Some(&mb));
        item.set_activatable(false);
        item.set_child(Some(&card));
    });
    let (c, info, target, on_open) = (ctx.clone(), info, Rc::new(target), Rc::new(on_open));
    factory.connect_bind(move |_, obj| {
        let Some(item) = obj.downcast_ref::<gtk::ListItem>() else { return };
        let Some(o) = item.item().and_downcast::<glib::BoxedAnyObject>() else { return };
        let Some(card) = item.child() else { return };
        let data = o.borrow::<T>().clone();
        let (title, sub, art) = info(&data);
        let pic = card.first_child().and_downcast::<gtk::Picture>();
        let texts = pic.as_ref().and_then(|p| p.next_sibling()).and_then(|l| l.first_child());
        let l1 = texts.and_then(|t| t.first_child()).and_downcast::<gtk::Label>();
        if let Some(l1) = &l1 {
            l1.set_label(&title);
            if let Some(l2) = l1.next_sibling().and_downcast::<gtk::Label>() {
                l2.set_label(&sub);
            }
        }
        if let Some(pic) = pic {
            art::show_art(&c, &pic, art.as_ref(), art_px(CARD_ART_PX, pic.scale_factor()));
        }
        let t = target(&data);
        let (c2, t2, open, d2) = (c.clone(), t.clone(), on_open.clone(), data.clone());
        actions::bind_row(
            &card,
            Some(RowSpec {
                target: Some(t),
                single: Some(Rc::new(move || open(&d2))),
                double: Some(Rc::new(move || actions::play_target(&c2, t2.clone()))),
                ..Default::default()
            }),
        );
    });
    factory.connect_unbind(|_, obj| {
        let Some(item) = obj.downcast_ref::<gtk::ListItem>() else { return };
        if let Some(card) = item.child() {
            actions::bind_row(&card, None);
        }
        if let Some(pic) = item.child().and_then(|r| r.first_child()).and_downcast::<gtk::Picture>() {
            art::cancel_art(&pic);
        }
    });
    factory
}

/// Rejilla de tarjetas virtualizada sobre `store` (ver [`card_factory`]).
pub(crate) fn card_grid<T: Clone + 'static>(
    ctx: &Ctx,
    store: &gio::ListStore,
    info: impl Fn(&T) -> CardInfo + 'static,
    target: impl Fn(&T) -> Target + 'static,
    on_open: impl Fn(&T) + 'static,
) -> gtk::GridView {
    let factory = card_factory(ctx, info, target, on_open);
    let grid = gtk::GridView::new(Some(gtk::NoSelection::new(Some(store.clone()))), Some(factory));
    grid.set_max_columns(8);
    grid.set_min_columns(1);
    grid
}

/// Pila con «cargando», contenido, «vacío» y «error», para los estados de un `LoadVm`.
pub(crate) struct StatePages {
    pub root: gtk::Stack,
    error: adw::StatusPage,
}

impl StatePages {
    pub fn new(content: &impl IsA<gtk::Widget>, empty_title: &str, empty_icon: &str) -> StatePages {
        let root = gtk::Stack::new();
        let spinner = gtk::Spinner::builder().spinning(true).halign(gtk::Align::Center).valign(gtk::Align::Center).width_request(32).height_request(32).build();
        root.add_named(&spinner, Some("loading"));
        root.add_named(content, Some("content"));
        root.add_named(&adw::StatusPage::builder().icon_name(empty_icon).title(empty_title).build(), Some("empty"));
        let error = adw::StatusPage::builder().icon_name("network-offline-symbolic").title(tr("error-offline")).build();
        root.add_named(&error, Some("error"));
        root.set_visible_child_name("loading");
        StatePages { root, error }
    }

    pub fn show<T>(&self, state: &LoadState<T>, is_empty: impl Fn(&T) -> bool) {
        match state {
            LoadState::Loading => self.root.set_visible_child_name("loading"),
            LoadState::Shown { items, .. } => {
                self.root.set_visible_child_name(if is_empty(items) { "empty" } else { "content" })
            }
            LoadState::Error(msg) => {
                self.error.set_description(Some(msg));
                self.root.set_visible_child_name("error");
            }
        }
    }
}

pub(crate) type Fetch<T> = Rc<dyn Fn(Arc<Library>) -> Pin<Box<dyn Future<Output = Query<Vec<T>>>>>>;
type AfterRender = Box<dyn Fn(&gio::ListStore)>;

/// Una página de lista: view-model (solo estado y recuento) + almacén + estados.
/// Los datos viven una sola vez, en el `ListStore`.
pub(crate) struct ListPage<T: 'static> {
    vm: RefCell<LoadVm<usize>>,
    store: gio::ListStore,
    pub(crate) states: StatePages,
    after: AfterRender,
    /// Ya se ha pedido al menos una vez (carga perezosa).
    loaded: Cell<bool>,
    _t: PhantomData<T>,
}

impl<T: 'static> ListPage<T> {
    fn render(&self) {
        self.states.show(self.vm.borrow().state(), |n| *n == 0);
    }

    fn fill(&self, items: Vec<T>) {
        fill_store(&self.store, items);
        (self.after)(&self.store);
    }

    /// Primera visita: carga; las siguientes no repiten (ya está al día o se refresca a mano).
    pub(crate) fn ensure(self: &Rc<Self>, ctx: &Ctx, fetch: &Fetch<T>) {
        if !self.loaded.replace(true) {
            self.load(ctx, fetch);
        }
    }

    /// Refresca solo si ya se había cargado alguna vez.
    pub(crate) fn reload(self: &Rc<Self>, ctx: &Ctx, fetch: &Fetch<T>) {
        if self.loaded.get() {
            self.load(ctx, fetch);
        }
    }

    /// (Re)consulta; las que ya están al día no vuelven a la red.
    pub(crate) fn load(self: &Rc<Self>, ctx: &Ctx, fetch: &Fetch<T>) {
        self.loaded.set(true);
        self.vm.borrow_mut().begin_refresh();
        self.render();
        let (page, page2, ctx1, ctx2) = (self.clone(), self.clone(), ctx.clone(), ctx.clone());
        watch(
            fetch(ctx.services.library.clone()),
            move |cached| {
                if let Some(items) = cached {
                    *page.vm.borrow_mut() = LoadVm::from_query(Some(items.len()));
                    page.fill(items);
                    page.render();
                }
            },
            move |u| {
                let (u, items) = split_update(u);
                if matches!(u, Update::Fresh(_)) {
                    ctx1.online();
                }
                let (toast, relogin) = {
                    let mut vm = page2.vm.borrow_mut();
                    (vm.on_update(u), vm.take_relogin())
                };
                if let Some(items) = items {
                    page2.fill(items);
                }
                page2.render();
                if relogin {
                    (ctx2.relogin)();
                } else if let Some(t) = toast {
                    // Un único «Sin conexión», no uno por lista.
                    ctx2.toast_offline(&t);
                }
            },
        );
    }
}

pub(crate) fn new_page<T: 'static>(
    content: &impl IsA<gtk::Widget>,
    store: gio::ListStore,
    empty: &str,
    icon: &str,
    after: impl Fn(&gio::ListStore) + 'static,
) -> Rc<ListPage<T>> {
    Rc::new(ListPage {
        vm: RefCell::new(LoadVm::from_query(None)),
        store,
        states: StatePages::new(content, &tr(empty), icon),
        after: Box::new(after),
        loaded: Cell::new(false),
        _t: PhantomData,
    })
}

pub(crate) fn scrolled(child: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).child(child).build()
}

pub fn register(ctx: &Ctx) {
    let pages = &ctx.shell.pages;

    // Playlists: tarjetas; además alimentan «Mis playlists» de la barra lateral.
    let pl_store = gio::ListStore::new::<glib::BoxedAnyObject>();
    let c = ctx.clone();
    let grid = card_grid::<LibraryPlaylist>(
        ctx,
        &pl_store,
        |p| (p.name.clone(), if p.can_edit { String::new() } else { tr("library-read-only") }, p.artwork.clone()),
        |p| Target::Playlist { id: p.id.clone() },
        move |p| super::detail::open(&c, DetailRef::Playlist(p.id.clone())),
    );
    let sidebar = ctx.shell.sidebar.clone();
    let sb_ctx = ctx.clone();
    let playlists = new_page::<LibraryPlaylist>(&scrolled(&grid), pl_store, "library-empty-playlists", "media-playlist-symbolic", move |store| {
        let v: Vec<(String, String, Option<Artwork>)> = (0..store.n_items())
            .filter_map(|i| store.item(i).and_downcast::<glib::BoxedAnyObject>())
            .map(|o| {
                let p = o.borrow::<LibraryPlaylist>();
                (p.id.clone(), p.name.clone(), p.artwork.clone())
            })
            .collect();
        // Doble clic en «Mis playlists» reproduce; clic derecho y pulsación larga abren el menú.
        for ((id, row, pic), (_, _, art)) in sidebar.set_my_playlists(&v).into_iter().zip(v.iter()) {
            art::show_art(&sb_ctx, &pic, art.as_ref(), art_px(PLAYLIST_ART_PX, pic.scale_factor()));
            let target = Target::Playlist { id: id.clone() };
            actions::wire_row(&sb_ctx, &row, None);
            let c = sb_ctx.clone();
            actions::bind_row(&row, Some(RowSpec { target: Some(target.clone()), single: None, double: Some(Rc::new(move || actions::play_target(&c, target.clone()))), ..Default::default() }));
        }
    });
    pages.register(ID_LIB_PLAYLISTS, &tr("library-playlists"), &playlists.states.root);

    // Álbumes: tarjetas.
    let al_store = gio::ListStore::new::<glib::BoxedAnyObject>();
    let c = ctx.clone();
    let grid = card_grid::<Album>(
        ctx,
        &al_store,
        |a| (a.name.clone(), a.artist_name.clone(), a.artwork.clone()),
        Target::album,
        move |a| super::detail::open(&c, DetailRef::Album(a.id.clone())),
    );
    let albums = new_page::<Album>(&scrolled(&grid), al_store, "library-empty-albums", "media-optical-symbolic", |_| {});
    pages.register(ID_LIB_ALBUMS, &tr("library-albums"), &albums.states.root);

    // Canciones: lista virtualizada.
    let so_store = gio::ListStore::new::<glib::BoxedAnyObject>();
    let list = song_list(ctx, &so_store, &[]);
    let songs = new_page::<Song>(&scrolled(&list), so_store, "library-empty-songs", "audio-x-generic-symbolic", |_| {});
    pages.register(ID_LIB_SONGS, &tr("library-songs"), &songs.states.root);

    let f_pl: Fetch<LibraryPlaylist> = Rc::new(|l| Box::pin(async move { l.library_playlists().await }));
    let f_al: Fetch<Album> = Rc::new(|l| Box::pin(async move { l.library_albums().await }));
    let f_so: Fetch<Song> = Rc::new(|l| Box::pin(async move { l.library_songs().await }));
    // Playlists se carga al arrancar (alimenta «Mis playlists» de la barra lateral); álbumes y
    // canciones, la primera vez que se muestran. Refrescar solo toca lo ya cargado.
    {
        let (c, p, f) = (ctx.clone(), albums.clone(), f_al.clone());
        pages.on_first_show(ID_LIB_ALBUMS, move || p.ensure(&c, &f));
        let (c, p, f) = (ctx.clone(), songs.clone(), f_so.clone());
        pages.on_first_show(ID_LIB_SONGS, move || p.ensure(&c, &f));
    }
    let reload: Rc<dyn Fn()> = {
        let ctx = ctx.clone();
        let pl = playlists.clone();
        Rc::new(move || {
            pl.load(&ctx, &f_pl);
            albums.reload(&ctx, &f_al);
            songs.reload(&ctx, &f_so);
        })
    };
    register_refresh(reload.clone());

    let btn = gtk::Button::builder().icon_name("view-refresh-symbolic").tooltip_text(tr("library-refresh")).build();
    btn.connect_clicked(|_| refresh_library());
    ctx.shell.header.pack_end(&btn);
    reload();
}
