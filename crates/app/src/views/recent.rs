//! Página «Recently Added» con «Recently Played» como segunda pestaña. Reutiliza la rejilla de
//! tarjetas, las acciones y los estados de `library`.
use std::rc::Rc;

use am_api::RecentItem;
use relm4::gtk::{self, gio, glib, prelude::*};

use super::library::{card_grid, new_page, register_refresh, scrolled, CardInfo, Fetch};
use super::sidebar::ID_RECENT;
use super::Ctx;
use crate::tr::tr;
use crate::vm::recent;

/// Datos de la tarjeta de un elemento reciente.
pub(crate) fn card_info(i: &RecentItem) -> CardInfo {
    let (t, s) = recent::card_texts(i);
    (t, s, i.artwork().cloned())
}

pub fn register(ctx: &Ctx) {
    let mk = |empty: &str| {
        let store = gio::ListStore::new::<glib::BoxedAnyObject>();
        let c = ctx.clone();
        let grid = card_grid::<RecentItem>(
            ctx,
            &store,
            card_info,
            recent::target,
            move |i| {
                if let Some(d) = recent::detail_ref(i) {
                    super::detail::open(&c, d)
                }
            },
        );
        new_page::<RecentItem>(&scrolled(&grid), store, empty, "document-open-recent-symbolic", |_| {})
    };
    let added = mk("recent-empty-added");
    let played = mk("recent-empty-played");
    let f_added: Fetch<RecentItem> = Rc::new(|l| Box::pin(async move { l.recently_added().await }));
    let f_played: Fetch<RecentItem> = Rc::new(|l| Box::pin(async move { l.recently_played().await }));

    let stack = gtk::Stack::new();
    stack.add_titled(&added.states.root, Some("added"), &tr("recent-added"));
    stack.add_titled(&played.states.root, Some("played"), &tr("home-recently-played"));
    let switcher = gtk::StackSwitcher::builder().stack(&stack).halign(gtk::Align::Center).margin_top(8).build();
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    root.append(&switcher);
    root.append(&stack);

    // Carga perezosa: «Added» al mostrar la página; «Played» al abrir su pestaña.
    let (c, p, f) = (ctx.clone(), added.clone(), f_added.clone());
    ctx.shell.pages.on_first_show(ID_RECENT, move || p.ensure(&c, &f));
    let (c, p, f) = (ctx.clone(), played.clone(), f_played.clone());
    stack.connect_visible_child_name_notify(move |s| {
        if s.visible_child_name().as_deref() == Some("played") {
            // Primera vez: carga; después, relee si ha caducado (cada pista nueva la invalida).
            p.load(&c, &f);
        }
    });
    // Al volver a la página y con «Actualizar»: relee lo ya cargado (las consultas al día no tocan la red).
    let reload: Rc<dyn Fn()> = {
        let (c, added, played) = (ctx.clone(), added.clone(), played.clone());
        let (fa, fp) = (f_added.clone(), f_played.clone());
        Rc::new(move || {
            added.reload(&c, &fa);
            played.reload(&c, &fp);
        })
    };
    register_refresh(reload.clone());
    ctx.shell.pages.on_each_show(ID_RECENT, move || reload());
    ctx.shell.pages.register(ID_RECENT, &tr("recent-added"), &root);
}
