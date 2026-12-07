//! Página «Podcasts»: búsqueda en el directorio de Apple y rejilla de programas suscritos.
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use am_api::Artwork;
use podcasts::model::Show;
use podcasts::SearchHit;
use relm4::adw::{self, prelude::*};
use relm4::gtk::{self, gio, glib};

use super::art;
use crate::vm::library::art_px;
use super::library::{art_picture, card_label, fill_store, scrolled, CARD_ART_PX};
use super::podcast_detail::{self, ShowRef};
use super::sidebar::ID_PODCASTS;
use super::Ctx;
use crate::bridge::{run_async, run_blocking};
use crate::tr::tr;
use crate::vm::follows::FollowChange;
use crate::vm::media::plain_art;
use crate::vm::net_error::{net_error_text, NetAction};
use crate::vm::browse::{BrowseList, Mode, QueryAction, Shown, Ticket};

#[derive(Clone)]
enum Item {
    Stored(Show),
    Hit(SearchHit),
}

impl Item {
    fn info(&self) -> (String, String, Option<Artwork>) {
        let (t, a, art) = match self {
            Item::Stored(s) => (&s.title, &s.author, &s.artwork_url),
            Item::Hit(h) => (&h.title, &h.author, &h.artwork_url),
        };
        // Las URL de podcasts son normales (sin `{w}x{h}`): `url_for` las deja tal cual.
        (t.clone(), a.clone(), art.as_ref().map(|u| plain_art(u.clone())))
    }

    fn show_ref(&self) -> ShowRef {
        match self {
            Item::Stored(s) => ShowRef::Stored(s.id.clone()),
            Item::Hit(h) => ShowRef::Hit(h.clone()),
        }
    }
}

struct Page {
    ctx: Ctx,
    store: gio::ListStore,
    stack: gtk::Stack,
    empty: adw::StatusPage,
    entry: gtk::SearchEntry,
    list: RefCell<BrowseList>,
    debounce: RefCell<Option<glib::SourceId>>,
}

impl Page {
    fn show(&self, shown: Shown<Item>) {
        if let Some(msg) = &shown.toast {
            self.ctx.shell.toast(msg);
        }
        self.empty.set_title(&tr(shown.empty_text));
        self.stack.set_visible_child_name(if shown.items.is_empty() { "empty" } else { "grid" });
        fill_store(&self.store, shown.items);
    }

    /// Recarga los suscritos desde el almacén (SQLite es bloqueante: va en `rt`).
    fn load_subscribed(self: &Rc<Self>) {
        let t = self.list.borrow_mut().begin_default();
        self.load_subscribed_with(t);
    }

    fn load_subscribed_with(self: &Rc<Self>, t: Ticket) {
        let st = self.ctx.services.podcasts.store().clone();
        let page = self.clone();
        run_blocking(self.ctx.services.rt.handle(), move || st.subscribed_shows().unwrap_or_default(), move |shows| {
            let Some(shows) = shows else { return };
            let shown = page.list.borrow().on_default_result(t, shows.into_iter().map(Item::Stored).collect());
            if let Some(shown) = shown {
                page.show(shown);
            }
        });
    }

    fn search(self: &Rc<Self>, t: Ticket, query: String, country: String) {
        let svc = self.ctx.services.podcasts.clone();
        let page = self.clone();
        run_async(self.ctx.services.rt.handle(), async move { svc.search(&query, &country).await }, move |res| {
            let Some(res) = res else { return };
            let res = res.map(|hits| hits.into_iter().map(Item::Hit).collect::<Vec<_>>());
            let shown = page.list.borrow().on_search_result(t, res, |e| net_error_text(e, NetAction::Search));
            if let Some(shown) = shown {
                page.show(shown);
            }
        });
    }

    fn on_changed(self: &Rc<Self>, country: String) {
        if let Some(id) = self.debounce.borrow_mut().take() {
            id.remove();
        }
        let action = self.list.borrow_mut().on_query_changed(&self.entry.text());
        match action {
            QueryAction::Default(t) => self.load_subscribed_with(t),
            QueryAction::Debounce { query, delay } => {
                let page = self.clone();
                let id = glib::timeout_add_local_once(delay, move || {
                    page.debounce.borrow_mut().take();
                    let t = page.list.borrow_mut().begin_search();
                    page.search(t, query, country);
                });
                *self.debounce.borrow_mut() = Some(id);
            }
        }
    }
}

fn card_factory(ctx: &Ctx) -> gtk::SignalListItemFactory {
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(|_, obj| {
        let Some(item) = obj.downcast_ref::<gtk::ListItem>() else { return };
        let card = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(4).margin_top(8).margin_bottom(8).margin_start(8).margin_end(8).build();
        card.append(&art_picture(CARD_ART_PX));
        let texts = gtk::Box::builder().orientation(gtk::Orientation::Vertical).width_request(CARD_ART_PX).build();
        texts.append(&card_label("", &["heading"]));
        texts.append(&card_label("", &["dim-label", "caption"]));
        card.append(&texts);
        item.set_child(Some(&card));
    });
    let c = ctx.clone();
    factory.connect_bind(move |_, obj| {
        let Some(item) = obj.downcast_ref::<gtk::ListItem>() else { return };
        let Some(o) = item.item().and_downcast::<glib::BoxedAnyObject>() else { return };
        let Some(card) = item.child() else { return };
        let (title, sub, art) = o.borrow::<Item>().info();
        let pic = card.first_child().and_downcast::<gtk::Picture>();
        let l1 = pic.as_ref().and_then(|p| p.next_sibling()).and_then(|t| t.first_child()).and_downcast::<gtk::Label>();
        if let Some(l1) = l1 {
            l1.set_label(&title);
            if let Some(l2) = l1.next_sibling().and_downcast::<gtk::Label>() {
                l2.set_label(&sub);
            }
        }
        if let Some(pic) = pic {
            art::show_art(&c, &pic, art.as_ref(), art_px(CARD_ART_PX, pic.scale_factor()));
        }
    });
    factory.connect_unbind(|_, obj| {
        let Some(item) = obj.downcast_ref::<gtk::ListItem>() else { return };
        if let Some(pic) = item.child().and_then(|r| r.first_child()).and_downcast::<gtk::Picture>() {
            art::cancel_art(&pic);
        }
    });
    factory
}

pub fn register(ctx: &Ctx) {
    let store = gio::ListStore::new::<glib::BoxedAnyObject>();
    let grid = gtk::GridView::new(Some(gtk::NoSelection::new(Some(store.clone()))), Some(card_factory(ctx)));
    grid.set_max_columns(8);
    grid.set_min_columns(1);
    grid.set_single_click_activate(true);
    let c = ctx.clone();
    let st = store.clone();
    grid.connect_activate(move |_, pos| {
        if let Some(o) = st.item(pos).and_downcast::<glib::BoxedAnyObject>() {
            let r = o.borrow::<Item>().show_ref();
            podcast_detail::open(&c, r);
        }
    });

    let empty = adw::StatusPage::builder().icon_name("audio-input-microphone-symbolic").title(tr("podcast-empty-search")).build();
    let stack = gtk::Stack::new();
    stack.add_named(&scrolled(&grid), Some("grid"));
    stack.add_named(&empty, Some("empty"));
    stack.set_visible_child_name("empty");
    stack.set_vexpand(true);

    let entry = gtk::SearchEntry::builder().placeholder_text(tr("podcast-search-placeholder")).margin_top(8).margin_bottom(8).margin_start(12).margin_end(12).build();
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    root.append(&entry);
    root.append(&stack);

    let page = Rc::new(Page { ctx: ctx.clone(), store, stack, empty, entry: entry.clone(), list: RefCell::new(BrowseList::new("podcast-empty-search")), debounce: RefCell::new(None) });
    let country = ctx.services.library.storefront().to_owned();
    let p = page.clone();
    entry.connect_search_changed(move |_| p.on_changed(country.clone()));

    // Un cambio de suscripción desde cualquier página recarga la rejilla si muestra los suscritos.
    let p = page.clone();
    ctx.on_follow(move |ch| {
        if matches!(ch, FollowChange::Show { .. }) && p.list.borrow().mode(&p.entry.text()) == Mode::Default {
            p.load_subscribed();
        }
    });

    // Primera vez: aviso si no hay base de datos, recarga de programas viejos y rejilla.
    let (p, c) = (page.clone(), ctx.clone());
    ctx.shell.pages.on_first_show(ID_PODCASTS, move || {
        if c.services.podcasts_error.is_some() {
            c.shell.toast(&tr("podcast-db-failed"));
        }
        p.load_subscribed();
        let svc = c.services.podcasts.clone();
        let p = p.clone();
        run_async(c.services.rt.handle(), async move { svc.refresh_stale(Duration::from_secs(6 * 3600)).await }, move |done| {
            if done.is_some() && p.list.borrow().mode(&p.entry.text()) == Mode::Default {
                p.load_subscribed();
            }
        });
    });
    // Al volver a la página (p. ej. tras suscribirse en la ficha) se relee la rejilla.
    let p = page.clone();
    ctx.shell.pages.on_each_show(ID_PODCASTS, move || {
        if p.list.borrow().mode(&p.entry.text()) == Mode::Default {
            p.load_subscribed();
        }
    });
    ctx.shell.pages.register(ID_PODCASTS, &tr("sidebar-podcasts"), &root);
}
