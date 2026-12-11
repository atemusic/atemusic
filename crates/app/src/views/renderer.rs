//! Selector de renderizado: diálogo con GPU (predeterminado) y Cairo. El cambio se aplica al reiniciar.

use relm4::adw::{self, prelude::*};
use relm4::gtk;

use super::Ctx;
use crate::renderer_store::{load, renderer_file, save, Renderer};
use crate::tr::tr;

pub fn open(ctx: &Ctx) {
    let Some(home) = std::env::var_os("HOME").map(std::path::PathBuf::from) else { return };
    let current = load(&renderer_file(&home));
    let dlg = adw::AlertDialog::new(Some(&tr("renderer-dialog-heading")), Some(&tr("renderer-dialog-body")));
    dlg.add_response("cancel", &tr("renderer-cancel"));
    dlg.add_response("apply", &tr("renderer-apply"));
    dlg.set_response_appearance("apply", adw::ResponseAppearance::Suggested);
    dlg.set_default_response(Some("apply"));
    dlg.set_close_response("cancel");

    let list = gtk::Box::new(gtk::Orientation::Vertical, 4);
    let gpu = gtk::CheckButton::with_label(&tr("renderer-gpu"));
    let cairo = gtk::CheckButton::with_label(&tr("renderer-cairo"));
    cairo.set_group(Some(&gpu));
    gpu.set_active(current == Renderer::Gpu);
    cairo.set_active(current == Renderer::Cairo);
    list.append(&gpu);
    list.append(&cairo);
    dlg.set_extra_child(Some(&list));

    let window = ctx.shell.window.clone();
    let ctx = ctx.clone();
    dlg.connect_response(None, move |_, id| {
        if id != "apply" {
            return;
        }
        let choice = if cairo.is_active() { Renderer::Cairo } else { Renderer::Gpu };
        save(&renderer_file(&home), choice);
        ctx.shell.toast(&tr("renderer-restart-toast"));
    });
    dlg.present(Some(&window));
}
