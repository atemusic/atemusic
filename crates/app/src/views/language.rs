//! Selector de idioma: diálogo con «Automático» y los seis idiomas. El cambio se aplica al reiniciar.

use i18n::{tr_in, Lang};
use relm4::adw::{self, prelude::*};
use relm4::gtk;

use super::Ctx;
use crate::language_store::{account_language_file, language_file, load_account_tag, load_manual, save_manual};
use crate::tr::tr;

/// Aviso de reinicio, en el idioma que tendrá la app: el elegido o, en Automático, el que resolvería
/// el arranque (cuenta de Apple y luego entorno).
pub fn restart_message(choice: Option<Lang>, account_tag: Option<&str>, env: &dyn Fn(&str) -> Option<String>) -> String {
    let target = i18n::resolve(choice, account_tag, env);
    tr_in(target, "language-restart-toast", &[])
}

pub fn open(ctx: &Ctx) {
    let Some(home) = std::env::var_os("HOME").map(std::path::PathBuf::from) else { return };
    let current = load_manual(&language_file(&home));
    let dlg = adw::AlertDialog::new(Some(&tr("language-dialog-heading")), Some(&tr("language-dialog-body")));
    dlg.add_response("cancel", &tr("language-cancel"));
    dlg.add_response("apply", &tr("language-apply"));
    dlg.set_response_appearance("apply", adw::ResponseAppearance::Suggested);
    dlg.set_default_response(Some("apply"));
    dlg.set_close_response("cancel");

    let options: Vec<(Option<Lang>, String)> = std::iter::once((None, tr("language-auto")))
        .chain(Lang::ALL.into_iter().map(|l| (Some(l), l.native_name().to_owned())))
        .collect();
    let list = gtk::Box::new(gtk::Orientation::Vertical, 4);
    let mut first: Option<gtk::CheckButton> = None;
    let mut buttons = Vec::new();
    for (lang, label) in &options {
        let b = gtk::CheckButton::with_label(label);
        match &first {
            Some(f) => b.set_group(Some(f)),
            None => first = Some(b.clone()),
        }
        b.set_active(*lang == current);
        list.append(&b);
        buttons.push((*lang, b));
    }
    dlg.set_extra_child(Some(&list));
    let window = ctx.shell.window.clone();
    let ctx = ctx.clone();
    dlg.connect_response(None, move |_, id| {
        if id != "apply" {
            return;
        }
        let Some((choice, _)) = buttons.iter().find(|(_, b)| b.is_active()) else { return };
        save_manual(&language_file(&home), *choice);
        let tag = load_account_tag(&account_language_file(&home));
        ctx.shell.toast(&restart_message(*choice, tag.as_deref(), &|k| std::env::var(k).ok()));
    });
    dlg.present(Some(&window));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_env(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn toast_is_in_the_chosen_language() {
        assert_eq!(restart_message(Some(Lang::En), Some("es-ES"), &no_env), tr_in(Lang::En, "language-restart-toast", &[]));
        assert!(restart_message(Some(Lang::En), None, &no_env).contains("restart"));
        assert!(restart_message(Some(Lang::Es), None, &no_env).contains("reiniciar"));
    }

    #[test]
    fn auto_uses_account_language() {
        assert!(restart_message(None, Some("en-US"), &no_env).contains("restart"));
        assert!(restart_message(None, Some("es-ES"), &no_env).contains("reiniciar"));
    }
}
