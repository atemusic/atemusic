//! Ficha de un programa: cabecera, suscripción, filtro y lista de episodios.
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use podcasts::model::{show_id, Episode, Progress, Show};
use podcasts::rules::{visible, Filter};
use podcasts::SearchHit;
use relm4::adw::{self, prelude::*};
use relm4::gtk::{self, glib, graphene};

use super::art;
use super::library::art_picture;
use crate::vm::library::art_px;
use super::Ctx;
use crate::bridge::{run_async, run_blocking};
use crate::tr::tr;
use crate::vm::follows::{FollowChange, SubscribeTarget};
use crate::vm::media::plain_art;
use crate::vm::net_error::{net_error_text, NetAction};
use crate::vm::podcast_detail::{episode_row_at, EpisodeRow};

/// A qué programa se refiere la ficha.
#[derive(Clone, Debug)]
pub enum ShowRef {
    /// Programa ya guardado (id del `Show`).
    Stored(String),
    /// Resultado de búsqueda, todavía sin suscribir.
    Hit(SearchHit),
}

type Loaded = (Option<Show>, Vec<(Episode, Progress)>);

/// Menú contextual único de la página: se recoloca sobre la fila pulsada.
struct Menu {
    pop: gtk::Popover,
    mark: gtk::Button,
    /// Episodio al que apunta ahora el menú y si está escuchado.
    target: RefCell<Option<(String, bool)>>,
}

struct Page {
    ctx: Ctx,
    show_id: String,
    hit: Option<SearchHit>,
    page: glib::WeakRef<adw::NavigationPage>,
    art: gtk::Picture,
    /// Carátula ya cargada: recargarla en cada repintado la deja en blanco un rato.
    art_url: RefCell<Option<String>>,
    title: gtk::Label,
    author: gtk::Label,
    desc: gtk::Label,
    more: gtk::ToggleButton,
    subscribe: gtk::Button,
    list: gtk::ListView,
    model: gtk::StringList,
    menu: Menu,
    filter: Cell<Filter>,
    show: RefCell<Option<Show>>,
    data: RefCell<Vec<(Episode, Progress)>>,
    /// Ids de los episodios visibles, en el orden del modelo.
    visible: RefCell<Vec<String>>,
    /// Posición de cada episodio en `data`.
    index: RefCell<HashMap<String, usize>>,
    /// Última carga pedida: las respuestas de otras se descartan.
    gen: Cell<u64>,
    /// Ya se avisó de un fallo de refresco en esta ficha.
    warned: Cell<bool>,
}

fn today() -> (i32, u32, u32) {
    glib::DateTime::now_local().map(|d| (d.year(), d.month() as u32, d.day_of_month() as u32)).unwrap_or((1970, 1, 1))
}

fn utc_offset_secs(unix: i64) -> i64 {
    glib::DateTime::from_unix_local(unix).map(|d| d.utc_offset().as_seconds() / 1_000_000).unwrap_or(0)
}

fn row_text(ep: &Episode, p: &Progress) -> EpisodeRow {
    episode_row_at(ep, p, today(), utc_offset_secs(ep.published_at))
}

/// Pinta los tres textos de una fila (`date`, `title`, `right`) y su atenuado.
fn paint(row: &gtk::Widget, text: &EpisodeRow) {
    let date = row.first_child().and_downcast::<gtk::Label>();
    let title = date.as_ref().and_then(|d| d.next_sibling()).and_downcast::<gtk::Label>();
    let right = title.as_ref().and_then(|t| t.next_sibling()).and_downcast::<gtk::Label>();
    if let (Some(d), Some(t), Some(r)) = (date, title, right) {
        d.set_label(&text.date);
        t.set_label(&text.title);
        r.set_label(&text.right);
    }
    if text.dimmed {
        row.add_css_class("dim-label");
    } else {
        row.remove_css_class("dim-label");
    }
}

impl Page {
    fn set_header(&self, title: &str, author: &str, desc: &str, art: Option<&str>) {
        if let Some(p) = self.page.upgrade() {
            p.set_title(title);
        }
        self.title.set_label(title);
        self.author.set_label(author);
        self.desc.set_label(desc);
        self.desc.set_visible(!desc.is_empty());
        self.more.set_visible(!desc.is_empty());
        if art.is_some() && self.art_url.borrow().as_deref() == art {
            return;
        }
        *self.art_url.borrow_mut() = art.map(str::to_owned);
        let art = art.map(plain_art);
        art::show_art(&self.ctx, &self.art, art.as_ref(), art_px(128, self.art.scale_factor()));
    }

    fn update_subscribe(&self) {
        let sub = self.show.borrow().as_ref().is_some_and(|s| s.subscribed);
        self.subscribe.set_label(&tr(if sub { "podcast-subscribed-check" } else { "podcast-subscribe" }));
        if sub {
            self.subscribe.remove_css_class("suggested-action");
        } else {
            self.subscribe.add_css_class("suggested-action");
        }
    }

    /// Lee programa, episodios y progreso del almacén (en `rt`) y repinta.
    fn reload(self: &Rc<Self>) {
        let n = self.gen.get() + 1;
        self.gen.set(n);
        let st = self.ctx.services.podcasts.store().clone();
        let id = self.show_id.clone();
        let page = Rc::downgrade(self);
        run_blocking(self.ctx.services.rt.handle(), move || -> Loaded {
            let show = st.show(&id).ok().flatten();
            let eps = st.episodes(&id).unwrap_or_default();
            let data = eps.into_iter().map(|e| { let p = st.progress(&e.id).unwrap_or_default(); (e, p) }).collect();
            (show, data)
        }, move |loaded| {
            let Some((show, data)) = loaded else { return };
            let Some(page) = page.upgrade() else { return };
            if page.gen.get() != n {
                return;
            }
            if let Some(s) = &show {
                page.set_header(&s.title, &s.author, &s.description, s.artwork_url.as_deref());
            }
            *page.show.borrow_mut() = show;
            *page.data.borrow_mut() = data;
            page.update_subscribe();
            page.render_list();
        });
    }

    fn render_list(self: &Rc<Self>) {
        let data = self.data.borrow();
        *self.index.borrow_mut() = data.iter().enumerate().map(|(i, (e, _))| (e.id.clone(), i)).collect();
        let eps: Vec<Episode> = data.iter().map(|(e, _)| e.clone()).collect();
        let prog = |id: &str| data.iter().find(|(e, _)| e.id == id).map(|(_, p)| *p).unwrap_or_default();
        let ids: Vec<String> = visible(&eps, self.filter.get(), prog).into_iter().map(|e| e.id.clone()).collect();
        let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
        self.model.splice(0, self.model.n_items(), &refs);
        *self.visible.borrow_mut() = ids;
    }

    /// Episodio y progreso de `id` en `data`.
    fn entry(&self, id: &str) -> Option<(Episode, Progress)> {
        let i = *self.index.borrow().get(id)?;
        self.data.borrow().get(i).cloned()
    }

    /// Menú contextual (clic derecho o pulsación larga) sobre la fila `row`.
    fn show_menu(&self, row: &gtk::Widget, id: &str, x: f64, y: f64) {
        let Some((_, p)) = self.entry(id) else { return };
        self.menu.mark.set_label(&tr(if p.played { "podcast-mark-unplayed" } else { "podcast-mark-played" }));
        *self.menu.target.borrow_mut() = Some((id.to_owned(), p.played));
        let pt = row.compute_point(&self.list, &graphene::Point::new(x as f32, y as f32)).unwrap_or_else(|| graphene::Point::new(x as f32, y as f32));
        self.menu.pop.set_pointing_to(Some(&gtk::gdk::Rectangle::new(pt.x() as i32, pt.y() as i32, 1, 1)));
        self.menu.pop.popup();
    }

    fn play(&self, episode_id: &str) {
        self.ctx.play_episode(episode_id);
    }

    fn set_played(self: &Rc<Self>, episode_id: &str, played: bool) {
        let st = self.ctx.services.podcasts.store().clone();
        let id = episode_id.to_owned();
        let page = Rc::downgrade(self);
        run_blocking(self.ctx.services.rt.handle(), move || st.set_played(&id, played).is_ok(), move |ok| {
            if ok == Some(true) {
                if let Some(p) = page.upgrade() {
                    p.reload();
                }
            }
        });
    }

    /// Repinta la fila de un episodio tras guardarse su progreso.
    fn on_progress(self: &Rc<Self>, episode_id: &str) {
        if !self.visible.borrow().iter().any(|id| id == episode_id) {
            return;
        }
        let st = self.ctx.services.podcasts.store().clone();
        let id = episode_id.to_owned();
        let page = Rc::downgrade(self);
        run_blocking(self.ctx.services.rt.handle(), move || (id.clone(), st.progress(&id).unwrap_or_default()), move |res| {
            let Some((id, p)) = res else { return };
            let Some(page) = page.upgrade() else { return };
            let i = page.index.borrow().get(&id).copied();
            if let Some(i) = i {
                if let Some((_, old)) = page.data.borrow_mut().get_mut(i) {
                    *old = p;
                }
            }
            // Reemplazar el elemento fuerza el `bind` de su fila (si está en pantalla).
            let pos = page.visible.borrow().iter().position(|v| *v == id);
            if let Some(pos) = pos {
                page.model.splice(pos as u32, 1, &[id.as_str()]);
            }
        });
    }

    fn toggle_subscription(self: &Rc<Self>) {
        let subscribed = self.show.borrow().as_ref().is_some_and(|s| s.subscribed);
        self.subscribe.set_sensitive(false);
        let target = match &self.hit {
            Some(h) => SubscribeTarget::Hit(h.clone()),
            None => SubscribeTarget::Stored(self.show_id.clone()),
        };
        let want = !subscribed;
        let page = Rc::downgrade(self);
        // La recarga tras desuscribirse la hace el oyente de `open`, no este `done`.
        self.ctx.set_subscribed(target, want, move |res| {
            let Some(page) = page.upgrade() else { return };
            page.subscribe.set_sensitive(true);
            match res {
                Some(Ok(_)) if want => {
                    // Suscrito: se vuelve a la rejilla de suscritos.
                    if let Some(p) = page.page.upgrade() {
                        let _ = p.activate_action("navigation.pop", None);
                    }
                }
                Some(Ok(_)) => {}
                _ => page.ctx.shell.toast(&tr("podcast-subscription-failed")),
            }
        });
    }

    /// Descarga el feed (en `rt`) y, si va bien, relee el almacén.
    fn refresh(self: &Rc<Self>, feed_url: String) {
        let svc = self.ctx.services.podcasts.clone();
        let page = Rc::downgrade(self);
        run_async(self.ctx.services.rt.handle(), async move { svc.refresh(&feed_url).await.map(|_| ()) }, move |res| {
            let Some(res) = res else { return };
            let Some(page) = page.upgrade() else { return };
            match res {
                Ok(()) => page.reload(),
                // Como mucho un aviso por ficha abierta.
                Err(e) if !page.warned.replace(true) => {
                    let title = page.show.borrow().as_ref().map(|s| s.title.clone())
                        .or_else(|| page.hit.as_ref().map(|h| h.title.clone()))
                        .unwrap_or_default();
                    page.ctx.shell.toast(&net_error_text(&e, NetAction::Refresh(&title)));
                }
                Err(_) => {}
            }
        });
    }
}

/// Un único popover para toda la página, hijo de la lista; sus acciones se conectan en `wire_menu`.
fn new_menu(list: &gtk::ListView) -> Menu {
    let pop = gtk::Popover::new();
    pop.set_parent(list);
    pop.set_has_arrow(false);
    let play = gtk::Button::builder().label(tr("player-play")).css_classes(["flat"]).build();
    let mark = gtk::Button::builder().css_classes(["flat"]).build();
    let menu = gtk::Box::new(gtk::Orientation::Vertical, 0);
    menu.append(&play);
    menu.append(&mark);
    pop.set_child(Some(&menu));
    // El popover cuelga de la lista: hay que soltarlo cuando ella desaparece.
    let weak = pop.downgrade();
    list.connect_destroy(move |_| {
        if let Some(p) = weak.upgrade() {
            p.unparent();
        }
    });
    Menu { pop, mark, target: RefCell::new(None) }
}

/// Conecta los botones del menú con la página (capturas débiles: sin ciclos).
fn wire_menu(page: &Rc<Page>) {
    let pop = &page.menu.pop;
    let Some(menu) = pop.child().and_downcast::<gtk::Box>() else { return };
    let Some(play) = menu.first_child().and_downcast::<gtk::Button>() else { return };
    let weak = Rc::downgrade(page);
    play.connect_clicked({
        let weak = weak.clone();
        move |_| {
            let Some(pg) = weak.upgrade() else { return };
            pg.menu.pop.popdown();
            let target = pg.menu.target.borrow().clone();
            if let Some((id, _)) = target {
                pg.play(&id);
            }
        }
    });
    page.menu.mark.connect_clicked(move |_| {
        let Some(pg) = weak.upgrade() else { return };
        pg.menu.pop.popdown();
        let target = pg.menu.target.borrow().clone();
        if let Some((id, played)) = target {
            pg.set_played(&id, !played);
        }
    });
}

/// Fábrica de filas de la lista virtualizada: solo existen las que se ven.
fn row_factory(page: &Rc<Page>) -> gtk::SignalListItemFactory {
    let factory = gtk::SignalListItemFactory::new();
    let weak = Rc::downgrade(page);
    factory.connect_setup(move |_, obj| {
        let Some(item) = obj.downcast_ref::<gtk::ListItem>() else { return };
        let b = gtk::Box::builder().spacing(12).margin_top(8).margin_bottom(8).margin_start(12).margin_end(12).build();
        b.append(&gtk::Label::builder().xalign(0.0).width_chars(11).css_classes(["dim-label", "caption"]).build());
        b.append(&gtk::Label::builder().xalign(0.0).hexpand(true).ellipsize(gtk::pango::EllipsizeMode::End).build());
        b.append(&gtk::Label::builder().xalign(1.0).css_classes(["dim-label", "caption"]).build());
        // Menú contextual (clic derecho o pulsación larga).
        let open_menu = {
            let (weak, item, row) = (weak.clone(), item.downgrade(), b.downgrade());
            move |x: f64, y: f64| {
                let (Some(pg), Some(item), Some(row)) = (weak.upgrade(), item.upgrade(), row.upgrade()) else { return };
                if let Some(id) = item.item().and_downcast::<gtk::StringObject>() {
                    pg.show_menu(row.upcast_ref(), &id.string(), x, y);
                }
            }
        };
        let click = gtk::GestureClick::builder().button(3).build();
        let open = open_menu.clone();
        click.connect_pressed(move |_, _, x, y| open(x, y));
        b.add_controller(click);
        let long = gtk::GestureLongPress::new();
        long.connect_pressed(move |_, x, y| open_menu(x, y));
        b.add_controller(long);
        item.set_child(Some(&b));
    });
    let weak = Rc::downgrade(page);
    factory.connect_bind(move |_, obj| {
        let Some(item) = obj.downcast_ref::<gtk::ListItem>() else { return };
        let (Some(pg), Some(id), Some(row)) = (weak.upgrade(), item.item().and_downcast::<gtk::StringObject>(), item.child()) else { return };
        if let Some((ep, p)) = pg.entry(&id.string()) {
            paint(&row, &row_text(&ep, &p));
        }
    });
    factory
}

/// Abre la ficha del programa apilándola sobre la página actual.
pub fn open(ctx: &Ctx, show: ShowRef) {
    let (id, hit) = match &show {
        ShowRef::Stored(id) => (id.clone(), None),
        ShowRef::Hit(h) => (show_id(&h.feed_url), Some(h.clone())),
    };
    let art = art_picture(128);
    let title = gtk::Label::builder().xalign(0.0).wrap(true).css_classes(["title-2"]).build();
    let author = gtk::Label::builder().xalign(0.0).wrap(true).css_classes(["dim-label"]).build();
    let desc = gtk::Label::builder().xalign(0.0).wrap(true).lines(3).ellipsize(gtk::pango::EllipsizeMode::End).build();
    let more = gtk::ToggleButton::builder().label(tr("common-more")).css_classes(["flat"]).halign(gtk::Align::Start).visible(false).build();
    let subscribe = gtk::Button::builder().label(tr("podcast-subscribe")).css_classes(["pill", "suggested-action"]).halign(gtk::Align::Start).build();
    let all = gtk::ToggleButton::builder().label(tr("podcast-filter-all")).build();
    let unplayed = gtk::ToggleButton::builder().label(tr("podcast-filter-unplayed")).group(&all).active(true).build();
    let model = gtk::StringList::new(&[]);
    let list = gtk::ListView::builder()
        .model(&gtk::NoSelection::new(Some(model.clone())))
        .single_click_activate(true)
        .show_separators(true)
        .margin_start(16)
        .margin_end(16)
        .margin_bottom(16)
        .build();
    let menu = new_menu(&list);

    let info = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(4).valign(gtk::Align::Center).hexpand(true).build();
    for w in [title.upcast_ref::<gtk::Widget>(), author.upcast_ref(), desc.upcast_ref(), more.upcast_ref(), subscribe.upcast_ref()] {
        info.append(w);
    }
    let head = gtk::Box::builder().spacing(16).margin_top(12).margin_bottom(12).margin_start(16).margin_end(16).build();
    head.append(&art);
    head.append(&info);
    let filters = gtk::Box::builder().css_classes(["linked"]).halign(gtk::Align::Start).margin_start(16).margin_bottom(8).build();
    filters.append(&all);
    filters.append(&unplayed);
    // La cabecera tiene altura acotada (la descripción desplegada puede ser larga) y la lista, al
    // ser virtualizada, es la que scrollea: solo se construyen las filas visibles.
    let head_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .max_content_height(260)
        .child(&head)
        .build();
    let list_scroll = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).child(&list).build();
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    body.append(&head_scroll);
    body.append(&filters);
    body.append(&list_scroll);
    let scroll = body;
    let view = adw::ToolbarView::new();
    view.add_top_bar(&adw::HeaderBar::new());
    view.set_content(Some(&scroll));
    let nav = adw::NavigationPage::builder().title(hit.as_ref().map(|h| h.title.as_str()).unwrap_or("")).child(&view).build();

    let page = Rc::new(Page {
        ctx: ctx.clone(),
        show_id: id,
        hit: hit.clone(),
        page: nav.downgrade(),
        art,
        art_url: RefCell::new(None),
        title,
        author,
        desc: desc.clone(),
        more: more.clone(),
        subscribe: subscribe.clone(),
        list: list.clone(),
        model,
        menu,
        filter: Cell::new(Filter::Unplayed),
        show: RefCell::new(None),
        data: RefCell::new(Vec::new()),
        visible: RefCell::new(Vec::new()),
        index: RefCell::new(HashMap::new()),
        gen: Cell::new(0),
        warned: Cell::new(false),
    });
    if let Some(h) = &hit {
        page.set_header(&h.title, &h.author, "", h.artwork_url.as_deref());
    }

    more.connect_toggled(move |b| {
        desc.set_lines(if b.is_active() { -1 } else { 3 });
        desc.set_ellipsize(if b.is_active() { gtk::pango::EllipsizeMode::None } else { gtk::pango::EllipsizeMode::End });
        b.set_label(&tr(if b.is_active() { "common-less" } else { "common-more" }));
    });
    let p = Rc::downgrade(&page);
    subscribe.connect_clicked(move |_| {
        if let Some(p) = p.upgrade() {
            p.toggle_subscription();
        }
    });
    for (btn, f) in [(&all, Filter::All), (&unplayed, Filter::Unplayed)] {
        let p = Rc::downgrade(&page);
        btn.connect_toggled(move |b| {
            if let (true, Some(p)) = (b.is_active(), p.upgrade()) {
                p.filter.set(f);
                p.render_list();
            }
        });
    }
    list.set_factory(Some(&row_factory(&page)));
    let p = Rc::downgrade(&page);
    list.connect_activate(move |_, pos| {
        let Some(p) = p.upgrade() else { return };
        let id = p.model.string(pos);
        if let Some(id) = id {
            p.play(&id);
        }
    });
    wire_menu(&page);
    // Oyentes ligados a la página: se podan solos cuando ella muere.
    ctx.on_progress_weak(&page, |p, id| p.on_progress(id));
    // Un cambio de suscripción de este programa (desde aquí o desde otra página) recarga la ficha.
    ctx.on_follow_weak(&page, |p, ch| {
        if let FollowChange::Show { id, .. } = ch {
            if *id == p.show_id {
                p.reload();
            }
        }
    });
    // El estado vive lo que la página apilada (los oyentes solo lo sujetan débilmente).
    unsafe { nav.set_data("podcast-page", page.clone()) };

    ctx.shell.push_detail(&nav);
    page.reload();
    match hit.as_ref().map(|h| h.feed_url.clone()) {
        Some(url) => page.refresh(url),
        None => {
            // Programa guardado: su URL de feed sale del almacén.
            let (svc, id) = (ctx.services.podcasts.clone(), page.show_id.clone());
            let p = Rc::downgrade(&page);
            run_blocking(ctx.services.rt.handle(), move || svc.store().show(&id).ok().flatten().map(|s| s.feed_url), move |url| {
                if let (Some(Some(url)), Some(p)) = (url, p.upgrade()) {
                    p.refresh(url);
                }
            });
        }
    }
}
