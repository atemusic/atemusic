use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use relm4::adw;
use relm4::gtk::{self, prelude::*};

use crate::tr::tr;

type ShownHandler = Box<dyn Fn(&str)>;
type EachShow = Rc<RefCell<HashMap<String, Vec<Rc<dyn Fn()>>>>>;
type FirstShow = Rc<RefCell<HashMap<String, Box<dyn FnOnce()>>>>;

/// Registro de páginas de primer nivel (las de la barra lateral). Cada tarea registra la suya
/// con un id; mientras no lo haga se ve un marcador «Próximamente».
#[derive(Clone)]
pub struct Pages {
    stack: gtk::Stack,
    titles: Rc<RefCell<HashMap<String, String>>>,
    on_show: Rc<RefCell<Option<ShownHandler>>>,
    /// Acciones de una sola vez la primera vez que se muestra cada página (carga perezosa).
    first_show: FirstShow,
    /// Acciones de las visitas siguientes a la primera (volver a mostrar la página).
    each_show: EachShow,
}

impl Pages {
    pub fn new() -> Pages {
        let stack = gtk::Stack::new();
        stack.set_vexpand(true);
        stack.set_hexpand(true);
        Pages { stack, titles: Rc::default(), on_show: Rc::default(), first_show: Rc::default(), each_show: Rc::default() }
    }

    pub fn widget(&self) -> &gtk::Stack {
        &self.stack
    }

    /// Registra (o sustituye) la página `id`.
    pub fn register(&self, id: &str, title: &str, widget: &impl IsA<gtk::Widget>) {
        if let Some(old) = self.stack.child_by_name(id) {
            self.stack.remove(&old);
        }
        self.stack.add_named(widget, Some(id));
        self.titles.borrow_mut().insert(id.to_owned(), title.to_owned());
    }

    /// Marcador hasta que una tarea registre la página real.
    pub fn register_placeholder(&self, id: &str, title_id: &str) {
        if self.has(id) {
            return;
        }
        let title = tr(title_id);
        let page = adw::StatusPage::builder()
            .icon_name("content-loading-symbolic")
            .title(&title)
            .description(tr("pages-coming-soon"))
            .build();
        self.register(id, &title, &page);
    }

    pub fn has(&self, id: &str) -> bool {
        self.stack.child_by_name(id).is_some()
    }

    pub fn title_of(&self, id: &str) -> Option<String> {
        self.titles.borrow().get(id).cloned()
    }

    /// Muestra la página `id` si existe.
    pub fn show(&self, id: &str) -> bool {
        if !self.has(id) {
            return false;
        }
        self.stack.set_visible_child_name(id);
        let first = self.first_show.borrow_mut().remove(id);
        match first {
            Some(f) => f(),
            None => {
                let fs = self.each_show.borrow().get(id).cloned().unwrap_or_default();
                for f in fs {
                    f();
                }
            }
        }
        if let Some(f) = self.on_show.borrow().as_ref() {
            f(id);
        }
        true
    }

    /// Ejecuta `f` la primera vez que se muestre la página `id`.
    pub fn on_first_show(&self, id: &str, f: impl FnOnce() + 'static) {
        self.first_show.borrow_mut().insert(id.to_owned(), Box::new(f));
    }

    /// Ejecuta `f` cada vez que se vuelva a mostrar la página `id` (no en la primera visita,
    /// que ya cubre `on_first_show`).
    pub fn on_each_show(&self, id: &str, f: impl Fn() + 'static) {
        self.each_show.borrow_mut().entry(id.to_owned()).or_default().push(Rc::new(f));
    }

    pub(crate) fn connect_shown(&self, f: impl Fn(&str) + 'static) {
        *self.on_show.borrow_mut() = Some(Box::new(f));
    }
}

impl Default for Pages {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    #[test]
    fn show_runs_first_show_only_once_registered() {
        if gtk::init().is_err() {
            eprintln!("sin pantalla: se omite el test de Pages");
            return;
        }
        let pages = Pages::new();
        let hits = Rc::new(Cell::new(0));
        let h = hits.clone();
        pages.on_first_show("home", move || h.set(h.get() + 1));

        // Mostrar una página aún no registrada no hace nada y conserva `on_first_show`.
        assert!(!pages.show("home"));
        assert_eq!(hits.get(), 0);

        pages.register("home", "Home", &gtk::Label::new(None));
        assert!(pages.show("home"));
        assert_eq!(hits.get(), 1);

        // Las visitas siguientes no repiten la acción de primera vez.
        assert!(pages.show("home"));
        assert_eq!(hits.get(), 1);
    }
}
