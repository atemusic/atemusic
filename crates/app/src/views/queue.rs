//! Panel lateral de la cola (Tarea 2): `ListView` virtualizado con reordenación por arrastre.
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use player::engine::Event;
use relm4::gtk::{self, gdk, gio, glib, prelude::*};

use super::art::{cancel_art, show_art};
use super::Ctx;
use crate::tr::tr;
use crate::vm::library::art_px;
use crate::vm::player::{PlayerVm, QueueRow};

/// Lado lógico de la carátula de una fila.
const ART_SIZE: i32 = 40;

/// Espera antes de pedir los metadatos de las filas que aparecen (agrupa un desplazamiento).
const META_DELAY: Duration = Duration::from_millis(120);

struct Panel {
    ctx: Ctx,
    vm: Rc<RefCell<PlayerVm>>,
    store: gio::ListStore,
    empty: gtk::Label,
    /// Ids de filas visibles (enlazadas) pendientes de pedir.
    wanted: RefCell<Vec<String>>,
    flush_scheduled: Cell<bool>,
}

impl Panel {
    /// Repinta toda la cola (cambia su contenido).
    fn refresh(&self) {
        let rows = self.vm.borrow().queue_rows();
        self.empty.set_visible(rows.is_empty());
        let items: Vec<glib::BoxedAnyObject> = rows.into_iter().map(glib::BoxedAnyObject::new).collect();
        self.store.splice(0, self.store.n_items(), &items);
    }

    /// Filas mostradas ahora mismo (copia de los datos del almacén).
    fn shown(&self) -> Vec<QueueRow> {
        (0..self.store.n_items())
            .filter_map(|i| self.store.item(i).and_downcast::<glib::BoxedAnyObject>())
            .map(|o| o.borrow::<QueueRow>().clone())
            .collect()
    }

    /// Sustituye cada fila por un objeto NUEVO: GTK 4.24 no vuelve a llamar a `bind` si el
    /// objeto de la posición es el mismo (mutar en sitio + `items_changed` no repinta).
    fn replace_rows(&self, updates: Vec<(usize, QueueRow)>) {
        for (i, row) in updates {
            self.store.splice(i as u32, 1, &[glib::BoxedAnyObject::new(row)]);
        }
    }

    /// Cambio de pista: quita las filas ya sonadas del principio y actualiza la marca de
    /// actual, sin reconstruir la lista ni perder el desplazamiento. Si la pista actual no
    /// está entre las mostradas (p. ej. «Anterior»), refresca la lista entera.
    fn sync_current(&self) {
        let shown = self.shown();
        let trim = self.vm.borrow().rows_to_trim(&shown);
        match trim {
            Some(n) => {
                if n > 0 {
                    self.store.splice(0, n as u32, &[] as &[glib::BoxedAnyObject]);
                }
                let updates = self.vm.borrow().current_row_updates(&self.shown());
                self.replace_rows(updates);
                self.empty.set_visible(self.store.n_items() == 0);
            }
            None => self.refresh(),
        }
    }

    /// Llegaron metadatos de `ids`: solo se actualizan esas filas.
    fn on_meta(&self, ids: &[String]) {
        let updates = self.vm.borrow().meta_row_updates(&self.shown(), ids);
        self.replace_rows(updates);
    }

    /// Una fila sin metadatos se ha enlazado (es visible): se pide en el siguiente lote.
    fn want(self: &Rc<Self>, id: String) {
        self.wanted.borrow_mut().push(id);
        if self.flush_scheduled.replace(true) {
            return;
        }
        let me = self.clone();
        glib::timeout_add_local_once(META_DELAY, move || {
            me.flush_scheduled.set(false);
            let ids = std::mem::take(&mut *me.wanted.borrow_mut());
            me.ctx.request_meta(&ids);
        });
    }
}

/// Punto de registro: se llama una vez cuando la sesión y los servicios están listos.
pub fn register(ctx: &Ctx) {
    let store = gio::ListStore::new::<glib::BoxedAnyObject>();
    let empty = gtk::Label::builder().label(tr("queue-empty")).margin_top(24).margin_bottom(24).build();
    empty.add_css_class("dim-label");
    let panel = Rc::new(Panel {
        ctx: ctx.clone(),
        vm: ctx.player.clone(),
        store: store.clone(),
        empty: empty.clone(),
        wanted: RefCell::default(),
        flush_scheduled: Cell::new(false),
    });

    let factory = gtk::SignalListItemFactory::new();
    let p = panel.clone();
    factory.connect_setup(move |_, obj| {
        let Some(item) = obj.downcast_ref::<gtk::ListItem>() else { return };
        item.set_child(Some(&build_row(&p, item)));
    });
    let p = panel.clone();
    factory.connect_bind(move |_, obj| {
        let Some(item) = obj.downcast_ref::<gtk::ListItem>() else { return };
        bind_row(&p, &p_ctx(item), item);
    });
    factory.connect_unbind(|_, obj| {
        let Some(item) = obj.downcast_ref::<gtk::ListItem>() else { return };
        let w = p_ctx(item);
        // La fila reciclada vuelve a pedir su carátula al enlazarse.
        cancel_art(&w.art);
    });
    // `bind` necesita el ctx para las carátulas: se guarda en el propio widget.
    let sel = gtk::NoSelection::new(Some(store.clone()));
    let list = gtk::ListView::new(Some(sel), Some(factory));
    list.add_css_class("navigation-sidebar");
    list.set_single_click_activate(true);
    let p = panel.clone();
    list.connect_activate(move |_, pos| {
        // La posición en la lista no es el índice en la cola: se usa el de la fila.
        let Some(row) = p.store.item(pos).and_downcast::<glib::BoxedAnyObject>().map(|o| o.borrow::<QueueRow>().index) else { return };
        let cmd = p.vm.borrow().play_at(row);
        if let Some(cmd) = cmd {
            p.ctx.send(cmd);
        }
    });

    let scroller = gtk::ScrolledWindow::builder().vexpand(true).hscrollbar_policy(gtk::PolicyType::Never).child(&list).build();
    let heading = gtk::Label::builder().label(tr("queue-title")).xalign(0.0).margin_start(12).margin_top(12).margin_bottom(6).build();
    heading.add_css_class("title-4");
    ctx.shell.queue_slot.append(&heading);

    // Fila «Emisora: …» con botón para detenerla; oculta mientras no haya emisora activa.
    let station_label = gtk::Label::builder()
        .xalign(0.0)
        .hexpand(true)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .margin_start(12)
        .build();
    station_label.add_css_class("dim-label");
    let stop_btn = gtk::Button::builder().icon_name("process-stop-symbolic").tooltip_text(tr("queue-stop-station")).build();
    stop_btn.add_css_class("flat");
    stop_btn.add_css_class("circular");
    stop_btn.set_margin_end(6);
    let station_row = gtk::Box::builder().orientation(gtk::Orientation::Horizontal).margin_bottom(6).visible(false).build();
    station_row.append(&station_label);
    station_row.append(&stop_btn);
    ctx.shell.queue_slot.append(&station_row);
    {
        let ctx = ctx.clone();
        stop_btn.connect_clicked(move |_| ctx.stop_station());
    }
    {
        let station_row = station_row.clone();
        ctx.on_station_change(move |name| match crate::vm::station::station_label(name) {
            Some(text) => {
                station_label.set_label(&text);
                station_row.set_visible(true);
            }
            None => station_row.set_visible(false),
        });
    }
    ctx.shell.queue_slot.append(&empty);
    ctx.shell.queue_slot.append(&scroller);
    ctx.shell.queue_slot.set_size_request(300, -1);

    panel.refresh();
    // El `PlayerVm` compartido ya aplicó el evento; aquí solo se repinta.
    let p = panel.clone();
    ctx.on_engine_event(move |ev| match ev {
        Event::QueueChanged(_) => p.refresh(),
        Event::TrackChanged { id, .. } => {
            p.sync_current();
            // El título ICY se reinicia al cambiar de pista.
            p.on_meta(std::slice::from_ref(id));
        }
        Event::EndOfQueue => p.sync_current(),
        Event::StreamTitle { id, .. } => p.on_meta(std::slice::from_ref(id)),
        _ => {}
    });
    let p = panel.clone();
    ctx.on_meta(move |ids| p.on_meta(ids));
}

fn p_ctx(item: &gtk::ListItem) -> RowWidgets {
    // El hijo guarda sus widgets en un `Rc` dentro de los datos del objeto.
    item.child().and_then(|c| unsafe { c.data::<RowWidgets>("row").map(|p| p.as_ref().clone()) }).expect("fila sin inicializar")
}

#[derive(Clone)]
struct RowWidgets {
    ctx: Ctx,
    art: gtk::Image,
    title: gtk::Label,
    artist: gtk::Label,
}

fn build_row(panel: &Rc<Panel>, item: &gtk::ListItem) -> gtk::Widget {
    let art = gtk::Image::builder().pixel_size(ART_SIZE).icon_name("audio-x-generic-symbolic").build();
    art.add_css_class("card");
    let title = gtk::Label::builder().xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).build();
    let artist = gtk::Label::builder().xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).build();
    artist.add_css_class("dim-label");
    artist.add_css_class("caption");
    let text = gtk::Box::new(gtk::Orientation::Vertical, 2);
    text.set_hexpand(true);
    text.set_valign(gtk::Align::Center);
    text.append(&title);
    text.append(&artist);
    let handle = gtk::Image::from_icon_name("list-drag-handle-symbolic");
    handle.add_css_class("dim-label");
    let remove = gtk::Button::from_icon_name("window-close-symbolic");
    remove.add_css_class("flat");
    remove.set_valign(gtk::Align::Center);
    remove.set_tooltip_text(Some(&tr("queue-remove")));

    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    row.set_margin_start(8);
    row.set_margin_end(4);
    row.set_margin_top(4);
    row.set_margin_bottom(4);
    row.append(&handle);
    row.append(&art);
    row.append(&text);
    row.append(&remove);

    let p = panel.clone();
    let it = item.clone();
    remove.connect_clicked(move |_| {
        let cmd = p.vm.borrow().remove(it.position() as usize);
        p.ctx.send(cmd);
    });

    // Arrastrar para reordenar: el origen lleva el índice de origen; el destino, el suyo.
    let drag = gtk::DragSource::new();
    drag.set_actions(gdk::DragAction::MOVE);
    let it = item.clone();
    drag.connect_prepare(move |_, _, _| Some(gdk::ContentProvider::for_value(&it.position().to_value())));
    let r = row.clone();
    drag.connect_drag_begin(move |src, _| {
        let paintable = gtk::WidgetPaintable::new(Some(&r));
        src.set_icon(Some(&paintable), 0, 0);
    });
    handle.add_controller(drag);
    let drop = gtk::DropTarget::new(u32::static_type(), gdk::DragAction::MOVE);
    let p = panel.clone();
    let it = item.clone();
    drop.connect_drop(move |_, value, _, _| {
        let Ok(from) = value.get::<u32>() else { return false };
        let to = it.position();
        if from == to {
            return false;
        }
        let cmd = p.vm.borrow().move_item(from as usize, to as usize);
        p.ctx.send(cmd);
        true
    });
    row.add_controller(drop);

    let w = RowWidgets { ctx: panel.ctx.clone(), art, title, artist };
    // SAFETY: la clave es privada de este módulo y siempre guarda un `RowWidgets`.
    unsafe { row.set_data("row", w) };
    row.upcast()
}

fn bind_row(panel: &Rc<Panel>, w: &RowWidgets, item: &gtk::ListItem) {
    let Some(obj) = item.item().and_downcast::<glib::BoxedAnyObject>() else { return };
    let row: std::cell::Ref<QueueRow> = obj.borrow();
    if row.title.is_none() {
        panel.want(row.id.clone());
    }
    w.title.set_label(&row.title.clone().unwrap_or_else(|| tr("common-loading")));
    let artist = row.artist.clone().unwrap_or_default();
    // Una emisora no tiene duración: la fila dice «En directo».
    w.artist.set_label(&if row.live { if artist.is_empty() { tr("player-live") } else { format!("{artist} · {}", tr("player-live")) } } else { artist });
    if row.current {
        w.title.add_css_class("accent");
    } else {
        w.title.remove_css_class("accent");
    }
    show_art(&w.ctx, &w.art, row.art.as_ref(), art_px(ART_SIZE, w.art.scale_factor()));
}
