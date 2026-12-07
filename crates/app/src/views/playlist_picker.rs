//! Selector «Añadir a playlist…»: playlists editables + «Nueva playlist…».
//!
//! Se abre con [`present`] o con `ctx.shell.navigate_to("pick-playlist:<songId>")`.
use std::cell::RefCell;
use std::rc::Rc;

use am_api::{ApiError, LibraryPlaylist};
use relm4::adw::{self, prelude::*};
use relm4::gtk::{self, gio, glib};

use super::library::{fill_store, refresh_library, watch, StatePages};
use super::Ctx;
use crate::tr::tr;
use crate::vm::playlist_picker::{outcome_message, PickerRequest, PickerVm};

pub fn register(ctx: &Ctx) {
    let c = ctx.clone();
    ctx.shell.connect_navigate(move |id| match id.strip_prefix("pick-playlist:") {
        Some(song) if !song.is_empty() => {
            present(&c, vec![song.to_owned()]);
            true
        }
        _ => false,
    });
}

/// Ejecuta la petición, avisa con un toast y refresca las listas.
fn execute(ctx: &Ctx, dialog: &adw::Dialog, req: PickerRequest) {
    let lib = ctx.services.library.clone();
    let r2 = req.clone();
    let (c, dlg) = (ctx.clone(), dialog.clone());
    crate::bridge::run_async(
        ctx.services.rt.handle(),
        async move {
            match r2 {
                PickerRequest::Create { name, description, ids } => {
                    lib.create_playlist(&name, description.as_deref(), &ids).await.map(|_| ())
                }
                PickerRequest::Add { playlist_id, ids, .. } => lib.add_tracks_to_playlist(&playlist_id, &ids).await,
            }
        },
        move |res: Option<Result<(), ApiError>>| {
            let Some(res) = res else { return };
            if matches!(res, Err(ApiError::UserTokenInvalid)) {
                (c.relogin)();
            }
            c.shell.toast(&outcome_message(&req, &res));
            if res.is_ok() {
                dlg.close();
            }
            refresh_library();
        },
    );
}

/// Muestra el selector para añadir `ids` (ids de catálogo) a una playlist.
pub fn present(ctx: &Ctx, ids: Vec<String>) {
    let vm = Rc::new(RefCell::new(PickerVm::new(ids, None)));
    let dialog = adw::Dialog::builder().title(tr("picker-title")).content_width(380).content_height(480).build();

    let store = gio::ListStore::new::<glib::BoxedAnyObject>();
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(|_, obj| {
        if let Some(item) = obj.downcast_ref::<gtk::ListItem>() {
            let l = gtk::Label::builder().xalign(0.0).margin_top(10).margin_bottom(10).margin_start(12).margin_end(12).ellipsize(gtk::pango::EllipsizeMode::End).build();
            item.set_child(Some(&l));
        }
    });
    factory.connect_bind(|_, obj| {
        let Some(item) = obj.downcast_ref::<gtk::ListItem>() else { return };
        if let (Some(o), Some(l)) = (item.item().and_downcast::<glib::BoxedAnyObject>(), item.child().and_downcast::<gtk::Label>()) {
            l.set_label(&o.borrow::<LibraryPlaylist>().name);
        }
    });
    let list = gtk::ListView::new(Some(gtk::NoSelection::new(Some(store.clone()))), Some(factory));
    list.add_css_class("rich-list");
    list.set_single_click_activate(true);
    let scroller = gtk::ScrolledWindow::builder().vexpand(true).child(&list).build();
    let states = Rc::new(StatePages::new(&scroller, &tr("picker-no-editable"), "media-playlist-symbolic"));

    let new_btn = gtk::Button::builder().label(tr("picker-new")).css_classes(["suggested-action", "pill"]).margin_top(12).margin_bottom(12).margin_start(12).margin_end(12).build();
    let list_page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    list_page.append(&new_btn);
    list_page.append(&states.root);

    // Formulario «Nueva playlist».
    let name = adw::EntryRow::builder().title(tr("picker-name")).build();
    let desc = adw::EntryRow::builder().title(tr("picker-description")).build();
    let group = adw::PreferencesGroup::new();
    group.add(&name);
    group.add(&desc);
    let create = gtk::Button::builder().label(tr("common-create")).css_classes(["suggested-action", "pill"]).halign(gtk::Align::Center).build();
    let form = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(16).margin_top(16).margin_bottom(16).margin_start(16).margin_end(16).build();
    form.append(&group);
    form.append(&create);

    let stack = gtk::Stack::new();
    stack.add_named(&list_page, Some("list"));
    stack.add_named(&form, Some("new"));
    let view = adw::ToolbarView::new();
    view.add_top_bar(&adw::HeaderBar::new());
    view.set_content(Some(&stack));
    dialog.set_child(Some(&view));

    let s = stack.clone();
    new_btn.connect_clicked(move |_| s.set_visible_child_name("new"));

    let (c, d, v, n, ds) = (ctx.clone(), dialog.clone(), vm.clone(), name.clone(), desc.clone());
    create.connect_clicked(move |_| match v.borrow().create(&n.text(), &ds.text()) {
        Ok(req) => execute(&c, &d, req),
        Err(e) => c.shell.toast(&e.to_string()),
    });

    let (c, d, v, st) = (ctx.clone(), dialog.clone(), vm.clone(), store.clone());
    list.connect_activate(move |_, pos| {
        let Some(o) = st.item(pos).and_downcast::<glib::BoxedAnyObject>() else { return };
        let id = o.borrow::<LibraryPlaylist>().id.clone();
        match v.borrow().choose(&id) {
            Ok(req) => execute(&c, &d, req),
            Err(e) => c.shell.toast(&e.to_string()),
        }
    });

    let render = {
        let (vm, store, states) = (vm.clone(), store.clone(), states.clone());
        Rc::new(move || {
            let v = vm.borrow();
            fill_store(&store, v.editable());
            let editable = v.editable().len();
            states.show(v.playlists.state(), |_| editable == 0);
        })
    };
    let (r1, r2, vm1, vm2, ctx2) = (render.clone(), render, vm.clone(), vm, ctx.clone());
    let lib = ctx.services.library.clone();
    watch(
        async move { lib.library_playlists().await },
        move |cached| {
            if cached.is_some() {
                vm1.borrow_mut().playlists = crate::vm::library::ListVm::from_query(cached);
                r1();
            }
        },
        move |u| {
            let toast = vm2.borrow_mut().playlists.on_update(u);
            r2();
            if let Some(t) = toast {
                ctx2.shell.toast(&t);
            }
        },
    );
    dialog.present(Some(&ctx.shell.window));
}
