//! Página Home: «Recently Played» y las recomendaciones como secciones horizontales
//! desplazables con flechas ‹ ›. Las tarjetas usan las acciones compartidas.
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use am_api::{HomeSection, RecentItem};
use library::Update;
use relm4::gtk::{self, gio, glib, prelude::*};

use super::library::{card_factory, fill_store, register_refresh, watch, StatePages};
use super::sidebar::ID_HOME;
use super::Ctx;
use crate::tr::tr;
use crate::vm::home::{arrows_enabled, plan_sections, scroll_target, HomeVm, PageState, SectionSlot, SectionView};
use crate::vm::library::LoadState;
use crate::vm::recent;

/// Alto de una sección: carátula + línea de textos + márgenes (el `ListView` horizontal no
/// mide filas aún sin crear, así que se fija un mínimo).
const SECTION_H: i32 = 232;

/// Una sección pintada: su widget y el modelo que alimenta su `ListView` virtualizado.
struct SectionWidget {
    root: gtk::Box,
    store: gio::ListStore,
}

struct HomePage {
    vm: RefCell<HomeVm>,
    states: StatePages,
    sections: gtk::Box,
    factory: gtk::SignalListItemFactory,
    /// Lo ya pintado, con sus widgets en el mismo orden (para reemplazar solo lo que cambie).
    shown: RefCell<Vec<SectionView>>,
    widgets: RefCell<Vec<SectionWidget>>,
    loaded: Cell<bool>,
}

fn section(factory: &gtk::SignalListItemFactory, s: &SectionView) -> SectionWidget {
    let store = gio::ListStore::new::<glib::BoxedAnyObject>();
    fill_store(&store, s.items.iter().cloned());
    let view = gtk::ListView::new(Some(gtk::NoSelection::new(Some(store.clone()))), Some(factory.clone()));
    view.set_orientation(gtk::Orientation::Horizontal);
    let scroller = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::External)
        .vscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .min_content_height(SECTION_H)
        .child(&view)
        .build();
    let adj = scroller.hadjustment();

    let title = gtk::Label::builder().label(&s.title).xalign(0.0).hexpand(true).css_classes(["title-3"]).build();
    let mk = |icon: &str, tip: &str| gtk::Button::builder().icon_name(icon).tooltip_text(tr(tip)).css_classes(["flat", "circular"]).build();
    let (prev, next) = (mk("go-previous-symbolic", "player-previous"), mk("go-next-symbolic", "player-next"));
    let header = gtk::Box::builder().orientation(gtk::Orientation::Horizontal).spacing(4).margin_start(12).margin_end(12).build();
    header.append(&title);
    header.append(&prev);
    header.append(&next);

    // Los handlers reciben la `adj` y los botones son débiles: sin ciclos adj → closure → adj.
    let update = {
        let (prev, next) = (prev.downgrade(), next.downgrade());
        Rc::new(move |adj: &gtk::Adjustment| {
            let (l, r) = arrows_enabled(adj.value(), adj.page_size(), adj.upper());
            if let Some(p) = prev.upgrade() {
                p.set_sensitive(l);
            }
            if let Some(n) = next.upgrade() {
                n.set_sensitive(r);
            }
        })
    };
    update(&adj);
    adj.connect_value_changed({ let u = update.clone(); move |a| u(a) });
    adj.connect_upper_notify({ let u = update.clone(); move |a| u(a) });
    adj.connect_page_size_notify(move |a| update(a));
    for (btn, dir) in [(&prev, -1), (&next, 1)] {
        let adj = adj.downgrade();
        btn.connect_clicked(move |_| {
            if let Some(adj) = adj.upgrade() {
                adj.set_value(scroll_target(adj.value(), adj.page_size(), adj.upper(), dir));
            }
        });
    }

    let root = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(4).margin_top(12).build();
    root.append(&header);
    root.append(&scroller);
    SectionWidget { root, store }
}

impl HomePage {
    fn render(&self) {
        let state = match self.vm.borrow().state() {
            PageState::Loading => LoadState::Loading,
            PageState::Content => LoadState::Shown { items: 1usize, stale: false },
            PageState::Empty => LoadState::Shown { items: 0, stale: false },
            PageState::Error(m) => LoadState::Error(m),
        };
        let secs = self.vm.borrow().sections();
        let plan = plan_sections(&self.shown.borrow(), &secs);
        let identity = plan.len() == self.widgets.borrow().len()
            && plan.iter().enumerate().all(|(i, s)| matches!(s, SectionSlot::Same(j) if *j == i));
        if !identity {
            // Solo se tocan las secciones que cambian; el resto conserva su widget y su modelo.
            let mut old: Vec<Option<SectionWidget>> = self.widgets.borrow_mut().drain(..).map(Some).collect();
            let mut next = Vec::with_capacity(secs.len());
            for (slot, sec) in plan.iter().zip(&secs) {
                next.push(match *slot {
                    SectionSlot::Same(i) => old[i].take().expect("emparejada una vez"),
                    SectionSlot::Update(i) => {
                        let w = old[i].take().expect("emparejada una vez");
                        fill_store(&w.store, sec.items.iter().cloned());
                        w
                    }
                    SectionSlot::New => section(&self.factory, sec),
                });
            }
            while let Some(c) = self.sections.first_child() {
                self.sections.remove(&c);
            }
            for w in &next {
                self.sections.append(&w.root);
            }
            *self.widgets.borrow_mut() = next;
            *self.shown.borrow_mut() = secs;
        }
        self.states.show(&state, |n| *n == 0);
    }

    /// Vuelve a consultar solo si la página ya se había cargado (las consultas al día no tocan la red).
    fn reload(self: &Rc<Self>, ctx: &Ctx) {
        if self.loaded.get() {
            self.load(ctx);
        }
    }

    fn load(self: &Rc<Self>, ctx: &Ctx) {
        self.loaded.set(true);
        self.vm.borrow_mut().begin_refresh();
        self.render();
        let lib = ctx.services.library.clone();
        let (p1, p2, c2) = (self.clone(), self.clone(), ctx.clone());
        let (p3, p4, c4) = (self.clone(), self.clone(), ctx.clone());
        let l1 = lib.clone();
        watch(
            async move { l1.recently_played().await },
            move |cached| {
                if let Some(items) = cached {
                    p1.vm.borrow_mut().on_recent(Update::Fresh(items));
                    p1.render();
                }
            },
            move |u| p2.apply(&c2, |vm| vm.on_recent(u)),
        );
        watch(
            async move { lib.home().await },
            move |cached| {
                if let Some(items) = cached {
                    p3.vm.borrow_mut().on_recs(Update::Fresh(items));
                    p3.render();
                }
            },
            move |u: Update<Vec<HomeSection>>| {
                if matches!(u, Update::Fresh(_)) {
                    c4.online();
                }
                p4.apply(&c4, |vm| vm.on_recs(u))
            },
        );
    }

    fn apply(&self, ctx: &Ctx, f: impl FnOnce(&mut HomeVm) -> Option<String>) {
        let (toast, relogin) = {
            let mut vm = self.vm.borrow_mut();
            (f(&mut vm), vm.take_relogin())
        };
        self.render();
        if relogin {
            (ctx.relogin)();
        } else if let Some(t) = toast {
            ctx.toast_offline(&t);
        }
    }
}

pub fn register(ctx: &Ctx) {
    let sections = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(8).margin_bottom(16).build();
    let scroll = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).child(&sections).build();
    let c = ctx.clone();
    let factory = card_factory::<RecentItem>(
        ctx,
        super::recent::card_info,
        recent::target,
        move |i| {
            if let Some(d) = recent::detail_ref(i) {
                super::detail::open(&c, d)
            }
        },
    );
    let page = Rc::new(HomePage {
        vm: RefCell::new(HomeVm::new(None, None)),
        states: StatePages::new(&scroll, &tr("home-empty"), "user-home-symbolic"),
        sections,
        factory,
        shown: RefCell::default(),
        widgets: RefCell::default(),
        loaded: Cell::new(false),
    });
    let (c, p) = (ctx.clone(), page.clone());
    ctx.shell.pages.on_first_show(ID_HOME, move || {
        if !p.loaded.get() {
            p.load(&c);
        }
    });
    // Al volver a la Home y con «Actualizar»: relee lo caducado (p. ej. Recently Played).
    let (c, p) = (ctx.clone(), page.clone());
    let reload: Rc<dyn Fn()> = Rc::new(move || p.reload(&c));
    register_refresh(reload.clone());
    ctx.shell.pages.on_each_show(ID_HOME, move || reload());
    ctx.shell.pages.register(ID_HOME, &tr("sidebar-home"), &page.states.root);
}
