//! Ventana principal: barra lateral, contenido, zona de la barra de reproducción y panel de cola.
use std::cell::RefCell;
use std::rc::Rc;

use relm4::adw::{self, prelude::*};
use relm4::gtk;

use super::sidebar::{self, Sidebar};
use super::Pages;
use crate::tr::tr;

type Navigator = Box<dyn Fn(&str) -> bool>;

#[derive(Clone)]
pub struct Shell {
    pub window: adw::ApplicationWindow,
    /// Contenedor raíz de la ventana: «boot» (arranque/sin sesión) y «main».
    root: gtk::Stack,
    boot_status: adw::StatusPage,
    toasts: adw::ToastOverlay,
    banner: adw::Banner,
    nav: adw::NavigationView,
    pub pages: Pages,
    pub sidebar: Sidebar,
    /// Zona inferior reservada para la barra de reproducción (Tarea 2).
    pub player_slot: gtk::Box,
    /// Panel lateral derecho de la cola (Tarea 2); se muestra con `queue_split.set_show_sidebar`.
    pub queue_slot: gtk::Box,
    pub queue_split: adw::OverlaySplitView,
    /// Botones extra de la cabecera del contenido (p. ej. «Actualizar»).
    pub header: adw::HeaderBar,
    content_page: adw::NavigationPage,
    navigate: Rc<RefCell<Vec<Navigator>>>,
}

impl Shell {
    pub fn new(window: adw::ApplicationWindow) -> Shell {
        let pages = Pages::new();
        pages.register_placeholder(sidebar::ID_SEARCH, "sidebar-search");
        for e in sidebar::visible_entries() {
            pages.register_placeholder(e.id, e.label);
        }
        let sidebar = Sidebar::new();

        // Contenido: cabecera + pila de páginas, dentro de un NavigationView para los detalles.
        let header = adw::HeaderBar::new();
        let content_view = adw::ToolbarView::new();
        content_view.add_top_bar(&header);
        content_view.set_content(Some(pages.widget()));
        let content_page = adw::NavigationPage::builder().title("atemusic").child(&content_view).build();
        let nav = adw::NavigationView::new();
        nav.add(&content_page);
        let content_outer = adw::NavigationPage::builder().title("atemusic").child(&nav).build();

        let sidebar_view = adw::ToolbarView::new();
        sidebar_view.add_top_bar(&adw::HeaderBar::builder().show_end_title_buttons(false).build());
        let scroller = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(sidebar.widget()).build();
        sidebar_view.set_content(Some(&scroller));
        let search_box = gtk::Box::builder().margin_top(6).margin_bottom(6).margin_start(8).margin_end(8).build();
        search_box.append(sidebar.search_entry());
        sidebar.search_entry().set_hexpand(true);
        sidebar_view.add_top_bar(&search_box);
        sidebar_view.add_bottom_bar(sidebar.footer_widget());
        let sidebar_page = adw::NavigationPage::builder().title("atemusic").child(&sidebar_view).build();

        let split = adw::NavigationSplitView::new();
        split.set_sidebar(Some(&sidebar_page));
        split.set_content(Some(&content_outer));
        split.set_min_sidebar_width(200.0);

        let queue_slot = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let queue_split = adw::OverlaySplitView::builder()
            .sidebar_position(gtk::PackType::End)
            .show_sidebar(false)
            .collapsed(true)
            .build();
        queue_split.set_sidebar(Some(&queue_slot));
        queue_split.set_content(Some(&split));

        let player_slot = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let banner = adw::Banner::builder().revealed(false).build();
        let toolbar = adw::ToolbarView::new();
        toolbar.add_top_bar(&banner);
        toolbar.set_content(Some(&queue_split));
        toolbar.add_bottom_bar(&player_slot);
        let toasts = adw::ToastOverlay::new();
        toasts.set_child(Some(&toolbar));

        // Pantalla de arranque / sin sesión: nunca una ventana vacía sin explicación.
        let boot_status = adw::StatusPage::builder().icon_name("audio-x-generic-symbolic").title("atemusic").build();
        let boot_view = adw::ToolbarView::new();
        boot_view.add_top_bar(&adw::HeaderBar::new());
        boot_view.set_content(Some(&boot_status));

        let root = gtk::Stack::new();
        root.add_named(&boot_view, Some("boot"));
        root.add_named(&toasts, Some("main"));
        window.set_content(Some(&root));
        window.set_default_size(1100, 720);
        window.set_width_request(360);
        window.set_title(Some("atemusic"));

        // Estrecha: la barra lateral y la cola pasan a ser superpuestas.
        if let Ok(cond) = adw::BreakpointCondition::parse("max-width: 720sp") {
            let bp = adw::Breakpoint::new(cond);
            bp.add_setter(&split, "collapsed", Some(&true.to_value()));
            window.add_breakpoint(bp);
        }

        let shell = Shell {
            window,
            root,
            boot_status,
            toasts,
            banner,
            nav,
            pages,
            sidebar,
            player_slot,
            queue_slot,
            queue_split,
            header,
            content_page,
            navigate: Rc::default(),
        };
        shell.wire(&split);
        shell.wire_search(&split);
        shell.show_boot(&tr("boot-starting"), &tr("boot-opening-session"));
        shell
    }

    fn wire(&self, split: &adw::NavigationSplitView) {
        let me = self.clone();
        let split = split.clone();
        self.sidebar.connect_select(move |id| {
            let handled = me.navigate.borrow().iter().any(|h| h(id));
            if !handled && me.pages.show(id) {
                me.nav.pop_to_page(&me.content_page);
            }
            split.set_show_content(true);
        });
        let page = self.content_page.clone();
        let pages = self.pages.clone();
        self.pages.connect_shown(move |id| {
            if let Some(t) = pages.title_of(id) {
                page.set_title(&t);
            }
        });
    }

    /// Campo de búsqueda de la barra: escribir o Intro abre la página de búsqueda (que reutiliza
    /// su VM y hace el debounce); Ctrl+F y «/» lo enfocan; Esc lo vacía.
    fn wire_search(&self, split: &adw::NavigationSplitView) {
        let entry = self.sidebar.search_entry().clone();
        let open = {
            let me = self.clone();
            move || {
                if me.pages.show(sidebar::ID_SEARCH) {
                    me.nav.pop_to_page(&me.content_page);
                    me.sidebar.widget().unselect_all();
                }
            }
        };
        {
            let open = open.clone();
            entry.connect_search_changed(move |e| {
                if sidebar::wants_search_page(&e.text()) {
                    open();
                }
            });
        }
        {
            let split = split.clone();
            entry.connect_activate(move |e| {
                if sidebar::wants_search_page(&e.text()) {
                    open();
                    split.set_show_content(true);
                }
            });
        }
        let (split, focus_entry) = (split.clone(), entry.clone());
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let window = self.window.clone();
        keys.connect_key_pressed(move |_, key, _, state| {
            let ctrl = state.contains(gtk::gdk::ModifierType::CONTROL_MASK);
            let typing = gtk::prelude::GtkWindowExt::focus(&window).is_some_and(|w| w.is::<gtk::Editable>());
            if sidebar::is_focus_shortcut(key, ctrl, typing) {
                split.set_show_content(false);
                focus_entry.grab_focus();
                return gtk::glib::Propagation::Stop;
            }
            gtk::glib::Propagation::Proceed
        });
        self.window.add_controller(keys);
    }

    /// Un manejador de navegación por id (p. ej. `playlist:<id>`); devuelve `true` si lo atiende.
    pub fn connect_navigate(&self, f: impl Fn(&str) -> bool + 'static) {
        self.navigate.borrow_mut().push(Box::new(f));
    }

    /// Pide a los manejadores de navegación abrir `id` (p. ej. `album:<id>`); `true` si alguno lo atiende.
    pub fn navigate_to(&self, id: &str) -> bool {
        self.navigate.borrow().iter().any(|h| h(id))
    }

    /// Apila una página de detalle sobre el contenido.
    pub fn push_detail(&self, page: &adw::NavigationPage) {
        self.nav.push(page);
    }

    pub fn toast(&self, msg: &str) {
        self.toasts.add_toast(adw::Toast::new(msg));
    }

    /// Muestra la pantalla de arranque con un texto (sin sesión, error de arranque…).
    pub fn show_boot(&self, title: &str, description: &str) {
        self.boot_status.set_title(title);
        self.boot_status.set_description(Some(description));
        self.root.set_visible_child_name("boot");
    }

    pub fn show_main(&self) {
        self.root.set_visible_child_name("main");
        self.sidebar.select(sidebar::ID_HOME);
    }

    /// Aviso persistente bajo la cabecera (p. ej. «Reproducción no disponible»), con un botón.
    pub fn set_banner(&self, text: &str, button: Option<&str>) {
        self.banner.set_title(text);
        self.banner.set_button_label(button);
        self.banner.set_revealed(true);
    }

    pub fn connect_banner_clicked(&self, f: impl Fn() + 'static) {
        self.banner.connect_button_clicked(move |_| f());
    }
}
