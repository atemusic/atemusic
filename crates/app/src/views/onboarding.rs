//! Diálogo de primer inicio: login por navegador o pegado del token.
use std::rc::Rc;

use relm4::adw::{self, prelude::*};
use relm4::gtk;

use crate::tr::tr;
use crate::vm::onboarding::Onboarding;

pub struct OnboardingView {
    dialog: adw::Dialog,
    status: gtk::Label,
    spinner: gtk::Spinner,
    browser_btn: gtk::Button,
    paste_row: adw::PasswordEntryRow,
    paste_btn: gtk::Button,
    url_box: gtk::Box,
    url_entry: gtk::Entry,
}

impl OnboardingView {
    pub fn new(on_browser: impl Fn() + 'static, on_paste: impl Fn(String) + 'static) -> Rc<OnboardingView> {
        let content = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(12).build();
        content.set_margin_top(18);
        content.set_margin_bottom(18);
        content.set_margin_start(18);
        content.set_margin_end(18);
        let intro = gtk::Label::builder()
            .label(tr("login-onboarding-text"))
            .wrap(true)
            .xalign(0.0)
            .build();
        content.append(&intro);

        let browser_btn = gtk::Button::builder().label(tr("login-with-browser")).css_classes(["suggested-action", "pill"]).build();
        content.append(&browser_btn);

        let url_entry = gtk::Entry::builder().editable(false).hexpand(true).build();
        let copy = gtk::Button::builder().icon_name("edit-copy-symbolic").tooltip_text(tr("login-copy-link")).build();
        let url_box = gtk::Box::builder().orientation(gtk::Orientation::Horizontal).spacing(6).visible(false).build();
        url_box.append(&url_entry);
        url_box.append(&copy);
        content.append(&gtk::Label::builder().label(tr("login-copy-hint")).xalign(0.0).visible(false).build());
        content.append(&url_box);
        {
            let e = url_entry.clone();
            copy.connect_clicked(move |b| b.clipboard().set_text(&e.text()));
        }

        content.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        content.append(&gtk::Label::builder().label(tr("login-paste-token")).xalign(0.0).wrap(true).build());
        let paste_row = adw::PasswordEntryRow::builder().title(tr("login-token")).build();
        let group = adw::PreferencesGroup::new();
        group.add(&paste_row);
        content.append(&group);
        let paste_btn = gtk::Button::builder().label(tr("login-use-token")).build();
        content.append(&paste_btn);

        let status = gtk::Label::builder().wrap(true).xalign(0.0).css_classes(["dim-label"]).build();
        let spinner = gtk::Spinner::new();
        let st = gtk::Box::builder().orientation(gtk::Orientation::Horizontal).spacing(8).build();
        st.append(&spinner);
        st.append(&status);
        content.append(&st);

        let view = adw::ToolbarView::new();
        view.add_top_bar(&adw::HeaderBar::builder().show_end_title_buttons(false).show_start_title_buttons(false).build());
        view.set_content(Some(&content));
        let dialog = adw::Dialog::builder().title(tr("login-sign-in")).content_width(420).can_close(false).child(&view).build();

        let this = Rc::new(OnboardingView { dialog, status, spinner, browser_btn, paste_row, paste_btn, url_box, url_entry });
        this.browser_btn.connect_clicked(move |_| on_browser());
        {
            let row = this.paste_row.clone();
            let on_paste = on_paste;
            let go = move || {
                let t = row.text().to_string();
                row.set_text("");
                on_paste(t);
            };
            let go = Rc::new(go);
            let g2 = go.clone();
            this.paste_btn.connect_clicked(move |_| g2());
            let g3 = go;
            this.paste_row.connect_apply(move |_| g3());
        }
        this
    }

    pub fn present(&self, parent: &impl IsA<gtk::Widget>) {
        self.dialog.present(Some(parent));
    }

    /// Cierra el diálogo aunque `can-close` sea falso.
    pub fn close(&self) {
        self.dialog.force_close();
    }

    pub fn set_url(&self, url: &str) {
        self.url_entry.set_text(url);
        self.url_box.set_visible(true);
        if let Some(prev) = self.url_box.prev_sibling() {
            prev.set_visible(true);
        }
    }

    /// Refleja el estado del view-model.
    pub fn render(&self, s: &Onboarding) {
        let busy = matches!(s, Onboarding::LoggingIn);
        self.spinner.set_spinning(busy);
        self.spinner.set_visible(busy);
        self.browser_btn.set_sensitive(!busy);
        self.paste_btn.set_sensitive(!busy);
        self.paste_row.set_sensitive(!busy);
        let text = match s {
            Onboarding::NeedsLogin => String::new(),
            Onboarding::LoggingIn => tr("login-waiting"),
            Onboarding::Ready(_) => tr("login-signed-in"),
            Onboarding::Failed(e) => e.clone(),
        };
        self.status.set_text(&text);
    }
}
