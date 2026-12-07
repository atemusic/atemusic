//! Página «Radio»: búsqueda en radio-browser, rejilla de favoritas y alta por URL.
use std::cell::RefCell;
use std::rc::Rc;

use radio::{RadioError, Station};
use relm4::adw::{self, prelude::*};
use relm4::gtk::{self, gio, glib};

use super::art;
use crate::vm::library::art_px;
use super::library::{art_picture, card_label, fill_store, scrolled, CARD_ART_PX};
use super::sidebar::ID_STATIONS;
use super::Ctx;
use crate::bridge::{run_async, run_blocking};
use crate::tr::tr;
use crate::vm::follows::FollowChange;
use crate::vm::media::plain_art;
use crate::vm::browse::{BrowseList, Mode, QueryAction, Shown, Ticket};
use crate::vm::radio::{card_subtitle, error_text};

struct Menu {
    pop: gtk::Popover,
    play: gtk::Button,
    fav: gtk::Button,
    target: RefCell<Option<Station>>,
}

struct Page {
    ctx: Ctx,
    store: gio::ListStore,
    stack: gtk::Stack,
    empty: adw::StatusPage,
    entry: gtk::SearchEntry,
    menu: Menu,
    list: RefCell<BrowseList>,
    debounce: RefCell<Option<glib::SourceId>>,
}

impl Page {
    fn show(&self, shown: Shown<Station>) {
        if let Some(msg) = &shown.toast {
            self.ctx.shell.toast(msg);
        }
        self.empty.set_title(&tr(shown.empty_text));
        self.stack.set_visible_child_name(if shown.items.is_empty() { "empty" } else { "grid" });
        fill_store(&self.store, shown.items);
    }

    fn load_favorites(self: &Rc<Self>) {
        let t = self.list.borrow_mut().begin_default();
        self.load_favorites_with(t);
    }

    fn load_favorites_with(self: &Rc<Self>, t: Ticket) {
        let st = self.ctx.services.radio.store().clone();
        let page = self.clone();
        run_blocking(self.ctx.services.rt.handle(), move || st.favorites().unwrap_or_default(), move |favs| {
            let Some(favs) = favs else { return };
            let shown = page.list.borrow().on_default_result(t, favs);
            if let Some(shown) = shown {
                page.show(shown);
            }
        });
    }

    fn search(self: &Rc<Self>, t: Ticket, query: String) {
        let svc = self.ctx.services.radio.clone();
        let page = self.clone();
        run_async(self.ctx.services.rt.handle(), async move { svc.search(&query).await }, move |res| {
            let Some(res) = res else { return };
            let shown = page.list.borrow().on_search_result(t, res, |e| {
                if matches!(e, RadioError::Offline) { tr("error-offline") } else { tr("radio-search-failed") }
            });
            if let Some(shown) = shown {
                page.show(shown);
            }
        });
    }

    fn on_changed(self: &Rc<Self>) {
        if let Some(id) = self.debounce.borrow_mut().take() {
            id.remove();
        }
        let action = self.list.borrow_mut().on_query_changed(&self.entry.text());
        match action {
            QueryAction::Default(t) => self.load_favorites_with(t),
            QueryAction::Debounce { query, delay } => {
                let page = self.clone();
                let id = glib::timeout_add_local_once(delay, move || {
                    page.debounce.borrow_mut().take();
                    let t = page.list.borrow_mut().begin_search();
                    page.search(t, query);
                });
                *self.debounce.borrow_mut() = Some(id);
            }
        }
    }

    fn play(self: &Rc<Self>, st: Station) {
        self.ctx.play_station_entry(&st);
    }

    fn toggle_favorite(self: &Rc<Self>, st: Station) {
        let want = !st.favorite;
        let page = self.clone();
        // El cambio (y la actualización de la rejilla) llega por el oyente de `register`; aquí solo el fallo.
        self.ctx.set_favorite(st, want, move |res| {
            if !matches!(res, Some(Ok(_))) {
                page.ctx.shell.toast(&tr("radio-save-failed"));
            }
        });
    }

    /// Un cambio de favorita (desde esta página o desde otra): recarga las favoritas si se ven,
    /// o fija el estado de la tarjeta de los resultados sin repetir la búsqueda.
    fn on_station_changed(self: &Rc<Self>, id: &str, favorite: bool) {
        if self.list.borrow().mode(&self.entry.text()) == Mode::Default {
            self.load_favorites();
            return;
        }
        for i in 0..self.store.n_items() {
            if let Some(o) = self.store.item(i).and_downcast::<glib::BoxedAnyObject>() {
                if o.borrow::<Station>().id == id {
                    o.borrow_mut::<Station>().favorite = favorite;
                }
            }
        }
    }

    fn show_menu(&self, grid: &gtk::GridView, card: &gtk::Widget, st: Station, x: f64, y: f64) {
        let (gx, gy) = card.compute_point(grid, &gtk::graphene::Point::new(x as f32, y as f32)).map_or((x, y), |p| (p.x() as f64, p.y() as f64));
        self.menu.fav.set_label(&if st.favorite { tr("radio-remove-favorite") } else { tr("radio-add-favorite") });
        *self.menu.target.borrow_mut() = Some(st);
        self.menu.pop.set_pointing_to(Some(&gtk::gdk::Rectangle::new(gx as i32, gy as i32, 1, 1)));
        self.menu.pop.popup();
    }
}

type Slot = Rc<RefCell<Option<std::rc::Weak<Page>>>>;

fn card_factory(ctx: &Ctx, slot: &Slot, grid: &gtk::GridView) -> gtk::SignalListItemFactory {
    let factory = gtk::SignalListItemFactory::new();
    let (slot, grid) = (slot.clone(), grid.downgrade());
    factory.connect_setup(move |_, obj| {
        let Some(item) = obj.downcast_ref::<gtk::ListItem>() else { return };
        let card = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(4).margin_top(8).margin_bottom(8).margin_start(8).margin_end(8).build();
        let overlay = gtk::Overlay::new();
        overlay.set_child(Some(&art_picture(CARD_ART_PX)));
        let icon = gtk::Image::builder().icon_name("network-wireless-symbolic").pixel_size(CARD_ART_PX / 2).css_classes(["dim-label"]).can_target(false).build();
        overlay.add_overlay(&icon);
        card.append(&overlay);
        let texts = gtk::Box::builder().orientation(gtk::Orientation::Vertical).width_request(CARD_ART_PX).build();
        texts.append(&card_label("", &["heading"]));
        texts.append(&card_label("", &["dim-label", "caption"]));
        card.append(&texts);
        // Menú contextual (clic derecho o pulsación larga).
        let open_menu = {
            let (slot, grid, item, card) = (slot.clone(), grid.clone(), item.downgrade(), card.downgrade());
            move |x: f64, y: f64| {
                let (Some(grid), Some(item), Some(card)) = (grid.upgrade(), item.upgrade(), card.upgrade()) else { return };
                let Some(pg) = slot.borrow().as_ref().and_then(|w| w.upgrade()) else { return };
                if let Some(o) = item.item().and_downcast::<glib::BoxedAnyObject>() {
                    let st = o.borrow::<Station>().clone();
                    pg.show_menu(&grid, card.upcast_ref(), st, x, y);
                }
            }
        };
        let click = gtk::GestureClick::builder().button(3).build();
        let open = open_menu.clone();
        click.connect_pressed(move |_, _, x, y| open(x, y));
        card.add_controller(click);
        let long = gtk::GestureLongPress::new();
        long.connect_pressed(move |_, x, y| open_menu(x, y));
        card.add_controller(long);
        item.set_child(Some(&card));
    });
    let c = ctx.clone();
    factory.connect_bind(move |_, obj| {
        let Some(item) = obj.downcast_ref::<gtk::ListItem>() else { return };
        let Some(o) = item.item().and_downcast::<glib::BoxedAnyObject>() else { return };
        let Some(card) = item.child() else { return };
        let st = o.borrow::<Station>().clone();
        let Some(overlay) = card.first_child().and_downcast::<gtk::Overlay>() else { return };
        let pic = overlay.child().and_downcast::<gtk::Picture>();
        if let Some(l1) = overlay.next_sibling().and_then(|t| t.first_child()).and_downcast::<gtk::Label>() {
            l1.set_label(&st.name);
            if let Some(l2) = l1.next_sibling().and_downcast::<gtk::Label>() {
                l2.set_label(&card_subtitle(&st));
            }
        }
        let art = st.favicon_url.as_ref().map(|u| plain_art(u.clone()));
        if let Some(icon) = overlay.last_child().and_downcast::<gtk::Image>() {
            icon.set_visible(art.is_none());
        }
        if let Some(pic) = pic {
            art::show_art(&c, &pic, art.as_ref(), art_px(CARD_ART_PX, pic.scale_factor()));
        }
    });
    factory.connect_unbind(|_, obj| {
        let Some(item) = obj.downcast_ref::<gtk::ListItem>() else { return };
        let pic = item.child().and_then(|r| r.first_child()).and_downcast::<gtk::Overlay>().and_then(|o| o.child()).and_downcast::<gtk::Picture>();
        if let Some(pic) = pic {
            art::cancel_art(&pic);
        }
    });
    factory
}

fn new_menu(grid: &gtk::GridView) -> Menu {
    let pop = gtk::Popover::new();
    pop.set_parent(grid);
    pop.set_has_arrow(false);
    let play = gtk::Button::builder().label(tr("player-play")).css_classes(["flat"]).build();
    let fav = gtk::Button::builder().css_classes(["flat"]).build();
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.append(&play);
    b.append(&fav);
    pop.set_child(Some(&b));
    let weak = pop.downgrade();
    grid.connect_destroy(move |_| {
        if let Some(p) = weak.upgrade() {
            p.unparent();
        }
    });
    Menu { pop, play, fav, target: RefCell::new(None) }
}

/// Diálogo «Añadir URL». Si `add_by_url` falla, se vuelve a abrir con el error y lo escrito.
fn add_url_dialog(page: &Rc<Page>, name0: &str, url0: &str, err: Option<String>) {
    let dlg = adw::AlertDialog::new(Some(&tr("radio-add-url")), None);
    dlg.add_response("cancel", &tr("common-cancel"));
    dlg.add_response("add", &tr("radio-add"));
    dlg.set_response_appearance("add", adw::ResponseAppearance::Suggested);
    dlg.set_default_response(Some("add"));
    dlg.set_close_response("cancel");
    let name = adw::EntryRow::builder().title(tr("picker-name")).text(name0).build();
    let url = adw::EntryRow::builder().title(tr("radio-url")).text(url0).build();
    let group = adw::PreferencesGroup::new();
    group.add(&name);
    group.add(&url);
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.append(&group);
    if let Some(e) = err {
        b.append(&gtk::Label::builder().label(e).css_classes(["error"]).wrap(true).margin_top(6).build());
    }
    dlg.set_extra_child(Some(&b));
    let validate = {
        let (dlg, name, url) = (dlg.clone(), name.clone(), url.clone());
        move || dlg.set_response_enabled("add", !name.text().trim().is_empty() && !url.text().trim().is_empty())
    };
    validate();
    let v = validate.clone();
    name.connect_changed(move |_| v());
    url.connect_changed(move |_| validate());

    let win = page.ctx.shell.window.clone();
    let page = page.clone();
    dlg.connect_response(None, move |d, resp| {
        if resp != "add" {
            return;
        }
        let (n, u) = (name.text().trim().to_owned(), url.text().trim().to_owned());
        // Mientras se comprueba la URL, el diálogo (que ya se cierra) no admite otro «Añadir».
        d.set_response_enabled("add", false);
        let svc = page.ctx.services.radio.clone();
        let (n2, u2) = (n.clone(), u.clone());
        let rt = page.ctx.services.rt.handle().clone();
        let page = page.clone();
        run_async(&rt, async move { svc.add_by_url(&n2, &u2).await }, move |res| {
            let Some(res) = res else { return };
            match res {
                Ok(_) => {
                    page.ctx.shell.toast(&tr("radio-added"));
                    if page.list.borrow().mode(&page.entry.text()) == Mode::Default {
                        page.load_favorites();
                    }
                }
                Err(e) => add_url_dialog(&page, &n, &u, Some(error_text(&e))),
            }
        });
    });
    dlg.present(Some(&win));
}

pub fn register(ctx: &Ctx) {
    let store = gio::ListStore::new::<glib::BoxedAnyObject>();
    let grid = gtk::GridView::new(Some(gtk::NoSelection::new(Some(store.clone()))), None::<gtk::SignalListItemFactory>);
    let slot: Slot = Rc::new(RefCell::new(None));
    grid.set_factory(Some(&card_factory(ctx, &slot, &grid)));
    grid.set_max_columns(8);
    grid.set_min_columns(1);
    grid.set_single_click_activate(true);

    let empty = adw::StatusPage::builder().icon_name("network-wireless-symbolic").title(tr("radio-empty")).build();
    let stack = gtk::Stack::new();
    stack.add_named(&scrolled(&grid), Some("grid"));
    stack.add_named(&empty, Some("empty"));
    stack.set_visible_child_name("empty");
    stack.set_vexpand(true);

    let entry = gtk::SearchEntry::builder().placeholder_text(tr("radio-search-placeholder")).hexpand(true).build();
    let add = gtk::Button::builder().label(tr("radio-add-url")).build();
    let top = gtk::Box::builder().spacing(8).margin_top(8).margin_bottom(8).margin_start(12).margin_end(12).build();
    top.append(&entry);
    top.append(&add);
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    root.append(&top);
    root.append(&stack);

    let menu = new_menu(&grid);
    let page = Rc::new(Page { ctx: ctx.clone(), store: store.clone(), stack, empty, entry: entry.clone(), menu, list: RefCell::new(BrowseList::new("radio-empty")), debounce: RefCell::new(None) });

    let p = page.clone();
    entry.connect_search_changed(move |_| p.on_changed());

    let (weak, st) = (Rc::downgrade(&page), store.clone());
    grid.connect_activate(move |_, pos| {
        let (Some(pg), Some(o)) = (weak.upgrade(), st.item(pos).and_downcast::<glib::BoxedAnyObject>()) else { return };
        let station = o.borrow::<Station>().clone();
        pg.play(station);
    });

    *slot.borrow_mut() = Some(Rc::downgrade(&page));

    let p = page.clone();
    page.menu.play.connect_clicked(move |_| {
        p.menu.pop.popdown();
        let t = p.menu.target.borrow().clone();
        if let Some(st) = t {
            p.play(st);
        }
    });
    let p = page.clone();
    page.menu.fav.connect_clicked(move |_| {
        p.menu.pop.popdown();
        let t = p.menu.target.borrow().clone();
        if let Some(st) = t {
            p.toggle_favorite(st);
        }
    });
    let p = page.clone();
    add.connect_clicked(move |_| add_url_dialog(&p, "", "", None));

    // Un cambio de favorita desde cualquier página refleja aquí su estado (las suscripciones no nos afectan).
    let p = page.clone();
    ctx.on_follow(move |ch| {
        if let FollowChange::Station { id, favorite } = ch {
            p.on_station_changed(id, *favorite);
        }
    });

    let (p, c) = (page.clone(), ctx.clone());
    ctx.shell.pages.on_first_show(ID_STATIONS, move || {
        if c.services.radio_error.is_some() {
            c.shell.toast(&tr("radio-db-failed"));
        }
        p.load_favorites();
    });
    let p = page.clone();
    ctx.shell.pages.on_each_show(ID_STATIONS, move || {
        if p.list.borrow().mode(&p.entry.text()) == Mode::Default {
            p.load_favorites();
        }
    });
    ctx.shell.pages.register(ID_STATIONS, &tr("kind-radio"), &root);
}
