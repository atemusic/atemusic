use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;

use am_api::{Artwork, UserProfile};
use relm4::adw;
use relm4::gtk::{self, gdk, prelude::*};

use crate::tr::{tr, tr_args, Arg};
use crate::vm::profile::{footer_text, FALLBACK_NAME};

/// Icono de reserva de «Mis playlists» (sin carátula). Existe en Adwaita; el antiguo
/// `media-playlist-symbolic` no, y GTK lo pintaba como `image-missing` (rojo).
pub const PLAYLIST_FALLBACK_ICON: &str = "media-playlist-consecutive-symbolic";
/// Lado en píxeles lógicos de la miniatura de cada playlist en la barra lateral.
pub const PLAYLIST_ART_PX: i32 = 24;

pub const ID_SEARCH: &str = "search";
pub const ID_LIB_PLAYLISTS: &str = "library/playlists";
pub const ID_LIB_ALBUMS: &str = "library/albums";
pub const ID_LIB_SONGS: &str = "library/songs";
// Entradas sin página todavía (ocultas): se activan con `enabled: true` en su fase.
pub const ID_RECENT: &str = "library/recent";
pub const ID_LIB_ARTISTS: &str = "library/artists";
pub const ID_LIB_GENRES: &str = "library/genres";
pub const ID_HOME: &str = "home";
pub const ID_NEW: &str = "new";
pub const ID_RADIO: &str = "radio";
pub const ID_PODCASTS: &str = "podcasts";
pub const ID_STATIONS: &str = "stations";
/// Prefijo de los ids de «Mis playlists»: `playlist:<id>`.
pub const PLAYLIST_PREFIX: &str = "playlist:";

pub struct Entry {
    pub id: &'static str,
    pub label: &'static str,
    pub icon: &'static str,
    /// `false` mientras la página no exista: la entrada no se muestra.
    pub enabled: bool,
}

pub struct Section {
    pub title: &'static str,
    pub entries: &'static [Entry],
    /// Sección rellenada en tiempo de ejecución (playlists): se muestra aunque no tenga entradas fijas.
    pub dynamic: bool,
}

const fn e(id: &'static str, label: &'static str, icon: &'static str, enabled: bool) -> Entry {
    Entry { id, label, icon, enabled }
}

/// Orden de la barra lateral, como en Cider: Apple Music, Library, Apple Music Playlists y
/// Playlists. Nada aquí depende de posiciones fijas: `owners`, `fixed_rows` y la sección
/// dinámica se calculan al construir la barra, y `select` busca por id.
pub const SECTIONS: [Section; 5] = [
    Section {
        title: "sidebar-apple-music",
        dynamic: false,
        entries: &[
            e(ID_HOME, "sidebar-home", "user-home-symbolic", true),
            e(ID_NEW, "sidebar-new", "starred-symbolic", false),
            e(ID_RADIO, "sidebar-radio", "network-wireless-symbolic", false),
        ],
    },
    Section {
        title: "sidebar-library",
        dynamic: false,
        entries: &[
            e(ID_RECENT, "recent-added", "document-open-recent-symbolic", true),
            e(ID_LIB_SONGS, "library-songs", "audio-x-generic-symbolic", true),
            e(ID_LIB_ALBUMS, "library-albums", "media-optical-symbolic", true),
            e(ID_LIB_PLAYLISTS, "library-playlists", "view-list-symbolic", true),
            e(ID_LIB_ARTISTS, "library-artists", "system-users-symbolic", false),
            e(ID_LIB_GENRES, "library-genres", "view-grid-symbolic", false),
        ],
    },
    Section {
        title: "sidebar-podcasts",
        dynamic: false,
        entries: &[
            e(ID_PODCASTS, "sidebar-podcasts", "audio-input-microphone-symbolic", true),
            e(ID_STATIONS, "sidebar-radio", "network-wireless-symbolic", true),
        ],
    },
    Section { title: "sidebar-apple-music-playlists", dynamic: false, entries: &[] },
    Section { title: "sidebar-playlists", dynamic: true, entries: &[] },
];

/// ¿Esta tecla debe enfocar el campo de búsqueda? Ctrl+F siempre; «/» solo si no se está
/// escribiendo ya en un campo de texto.
pub fn is_focus_shortcut(key: gdk::Key, ctrl: bool, typing: bool) -> bool {
    match key {
        gdk::Key::f | gdk::Key::F => ctrl,
        gdk::Key::slash => !ctrl && !typing,
        _ => false,
    }
}

/// Texto que abre la página de búsqueda al escribir (vacío: la búsqueda solo se reinicia).
pub fn wants_search_page(text: &str) -> bool {
    !text.trim().is_empty()
}

/// Entradas con página existente, en orden.
pub fn visible_entries() -> impl Iterator<Item = &'static Entry> {
    SECTIONS.iter().flat_map(|s| s.entries.iter()).filter(|e| e.enabled)
}

/// Secciones a pintar con sus entradas visibles (las vacías no dinámicas se omiten).
pub fn visible_sections() -> impl Iterator<Item = (&'static Section, Vec<&'static Entry>)> {
    SECTIONS.iter().filter_map(|s| {
        let v: Vec<_> = s.entries.iter().filter(|e| e.enabled).collect();
        (s.dynamic || !v.is_empty()).then_some((s, v))
    })
}

type SelectHandler = Box<dyn Fn(&str)>;
type Callback = Rc<RefCell<Option<Box<dyn Fn()>>>>;

#[derive(Clone)]
pub struct Sidebar {
    list: gtk::ListBox,
    ids: Rc<RefCell<Vec<Option<String>>>>,
    on_select: Rc<RefCell<Option<SelectHandler>>>,
    /// Miniaturas de «Mis playlists» vigentes; se cancelan sus cargas al reconstruir la lista.
    pics: Rc<RefCell<Vec<gtk::Picture>>>,
    /// Sección (índice en `SECTIONS`) de cada fila.
    owners: Rc<RefCell<Vec<usize>>>,
    collapsed: Rc<RefCell<HashSet<usize>>>,
    /// Filas hasta el final de las entradas fijas (antes de las playlists dinámicas).
    fixed_rows: Rc<Cell<usize>>,
    /// Campo de búsqueda de lo alto de la barra; lo comparte la página de búsqueda.
    search: gtk::SearchEntry,
    footer: UserFooter,
}

/// Texto de la entrada «Actualizar a la versión X» del menú del usuario.
pub fn update_label(version: &str) -> String {
    tr_args("sidebar-update", &[("version", Arg::Str(version))])
}

/// Estilo del punto rojo de «hay actualización» sobre el avatar.
const UPDATE_DOT_CSS: &str = ".update-dot { background-color: @error_color; border-radius: 5px; min-width: 10px; min-height: 10px; }";

/// Registra el CSS del punto una sola vez para la pantalla por defecto.
fn register_update_css() {
    thread_local!(static DONE: Cell<bool> = const { Cell::new(false) });
    if DONE.with(|d| d.replace(true)) {
        return;
    }
    if let Some(display) = gdk::Display::default() {
        let provider = gtk::CssProvider::new();
        provider.load_from_string(UPDATE_DOT_CSS);
        gtk::style_context_add_provider_for_display(&display, &provider, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
    }
}

/// Usuario al pie: avatar redondo, nombre y «@handle»; al pulsar, menú con «Acerca de», «Idioma» y «Cerrar sesión».
#[derive(Clone)]
struct UserFooter {
    button: gtk::MenuButton,
    avatar: adw::Avatar,
    name: gtk::Label,
    handle: gtk::Label,
    on_logout: Callback,
    on_about: Callback,
    on_language: Callback,
    on_renderer: Callback,
    on_update: Callback,
    update_dot: gtk::Box,
    update_button: gtk::Button,
}

impl UserFooter {
    fn new() -> UserFooter {
        let avatar = adw::Avatar::new(32, Some(FALLBACK_NAME), true);
        let name = gtk::Label::builder().xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).build();
        let handle = gtk::Label::builder().xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["dim-label", "caption"]).build();
        let texts = gtk::Box::builder().orientation(gtk::Orientation::Vertical).valign(gtk::Align::Center).hexpand(true).build();
        texts.append(&name);
        texts.append(&handle);
        let row = gtk::Box::builder().orientation(gtk::Orientation::Horizontal).spacing(10).build();
        // Punto rojo de «hay actualización» en la esquina superior derecha del avatar.
        let update_dot = gtk::Box::builder().width_request(10).height_request(10).halign(gtk::Align::End).valign(gtk::Align::Start).css_classes(["update-dot"]).visible(false).build();
        let overlay = gtk::Overlay::new();
        overlay.set_child(Some(&avatar));
        overlay.add_overlay(&update_dot);
        row.append(&overlay);
        row.append(&texts);
        let on_logout: Callback = Rc::default();
        let on_about: Callback = Rc::default();
        let on_language: Callback = Rc::default();
        let on_renderer: Callback = Rc::default();
        let on_update: Callback = Rc::default();
        let popover = gtk::Popover::new();
        let menu = gtk::Box::builder().orientation(gtk::Orientation::Vertical).build();
        // Entrada de actualización: la primera del menú, oculta hasta que haya versión nueva.
        let update_button = gtk::Button::builder().css_classes(["flat"]).visible(false).build();
        {
            let (pop, handler) = (popover.clone(), on_update.clone());
            update_button.connect_clicked(move |_| {
                pop.popdown();
                if let Some(f) = handler.borrow().as_ref() {
                    f();
                }
            });
        }
        menu.append(&update_button);
        for (label, handler) in [(tr("sidebar-about"), on_about.clone()), (tr("language-menu"), on_language.clone()), (tr("renderer-menu"), on_renderer.clone()), (tr("sidebar-sign-out"), on_logout.clone())] {
            let b = gtk::Button::builder().label(label).css_classes(["flat"]).build();
            let pop = popover.clone();
            b.connect_clicked(move |_| {
                pop.popdown();
                if let Some(f) = handler.borrow().as_ref() {
                    f();
                }
            });
            menu.append(&b);
        }
        popover.set_child(Some(&menu));
        let button = gtk::MenuButton::builder().child(&row).popover(&popover).direction(gtk::ArrowType::Up).css_classes(["flat"]).build();
        button.set_margin_start(6);
        button.set_margin_end(6);
        button.set_margin_top(6);
        button.set_margin_bottom(6);
        let f = UserFooter { button, avatar, name, handle, on_logout, on_about, on_language, on_renderer, on_update, update_dot, update_button };
        f.set_profile(None);
        f
    }

    fn set_update_available(&self, version: Option<&str>) {
        self.update_dot.set_visible(version.is_some());
        self.update_button.set_visible(version.is_some());
        if let Some(v) = version {
            self.update_button.set_label(&update_label(v));
        }
    }

    fn set_profile(&self, profile: Option<&UserProfile>) {
        let t = footer_text(profile);
        self.avatar.set_text(Some(&t.title));
        self.name.set_label(&t.title);
        self.handle.set_label(t.subtitle.as_deref().unwrap_or(""));
        self.handle.set_visible(t.subtitle.is_some());
    }
}

const CHEVRON_OPEN: &str = "pan-down-symbolic";
const CHEVRON_CLOSED: &str = "pan-end-symbolic";

/// Cabecera colapsable: clic (activar la fila) alterna la sección. Devuelve fila y chevron.
fn header_row(text: &str) -> (gtk::ListBoxRow, gtk::Image) {
    let l = gtk::Label::builder().label(tr(text)).xalign(0.0).hexpand(true).css_classes(["heading", "dim-label"]).build();
    let chev = gtk::Image::from_icon_name(CHEVRON_OPEN);
    chev.add_css_class("dim-label");
    let b = gtk::Box::builder().orientation(gtk::Orientation::Horizontal).spacing(6).build();
    b.set_margin_top(12);
    b.set_margin_bottom(4);
    b.set_margin_start(12);
    b.set_margin_end(12);
    b.append(&l);
    b.append(&chev);
    let r = gtk::ListBoxRow::new();
    r.set_child(Some(&b));
    r.set_selectable(false);
    r.set_activatable(true);
    (r, chev)
}

fn item_row(text: &str, icon: &str) -> gtk::ListBoxRow {
    item_row_with(text, &gtk::Image::from_icon_name(icon))
}

/// Fila con `leading` (icono o miniatura) a la izquierda de la etiqueta.
fn item_row_with(text: &str, leading: &impl IsA<gtk::Widget>) -> gtk::ListBoxRow {
    let b = gtk::Box::builder().orientation(gtk::Orientation::Horizontal).spacing(12).build();
    b.set_margin_top(8);
    b.set_margin_bottom(8);
    b.set_margin_start(12);
    b.set_margin_end(12);
    b.append(leading);
    let l = gtk::Label::builder().label(text).xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).build();
    b.append(&l);
    let r = gtk::ListBoxRow::new();
    r.set_child(Some(&b));
    r
}

/// Fila de playlist: la miniatura va encima del icono de reserva. Sin carátula, la `Picture`
/// queda vacía y se ve el icono; al llegar la textura la tapa. Devuelve la fila y su `Picture`.
fn playlist_row(text: &str) -> (gtk::ListBoxRow, gtk::Picture) {
    let fallback = gtk::Image::from_icon_name(PLAYLIST_FALLBACK_ICON);
    fallback.set_pixel_size(PLAYLIST_ART_PX);
    let pic = gtk::Picture::new();
    pic.set_content_fit(gtk::ContentFit::Cover);
    pic.set_size_request(PLAYLIST_ART_PX, PLAYLIST_ART_PX);
    let slot = gtk::Overlay::new();
    slot.set_child(Some(&fallback));
    slot.add_overlay(&pic);
    (item_row_with(text, &slot), pic)
}

impl Sidebar {
    pub fn new() -> Sidebar {
        register_update_css();
        let list = gtk::ListBox::builder().css_classes(["navigation-sidebar"]).selection_mode(gtk::SelectionMode::Single).build();
        let ids: Rc<RefCell<Vec<Option<String>>>> = Rc::default();
        let on_select: Rc<RefCell<Option<SelectHandler>>> = Rc::default();
        let sb = Sidebar {
            list: list.clone(),
            ids: ids.clone(),
            on_select: on_select.clone(),
            pics: Rc::default(),
            owners: Rc::default(),
            collapsed: Rc::default(),
            fixed_rows: Rc::default(),
            // El debounce de 300 ms lo hace el view-model de búsqueda: el de GTK sobra.
            footer: UserFooter::new(),
            search: gtk::SearchEntry::builder().placeholder_text(tr("sidebar-search")).search_delay(0).build(),
        };
        let chevrons: Rc<RefCell<Vec<(usize, gtk::Image)>>> = Rc::default();
        for (idx, sec) in SECTIONS.iter().enumerate() {
            let Some((_, entries)) = visible_sections().find(|(s, _)| std::ptr::eq(*s, sec)) else { continue };
            let (hdr, chev) = header_row(sec.title);
            list.append(&hdr);
            ids.borrow_mut().push(None);
            sb.owners.borrow_mut().push(idx);
            chevrons.borrow_mut().push((idx, chev));
            for en in entries {
                list.append(&item_row(&tr(en.label), en.icon));
                ids.borrow_mut().push(Some(en.id.into()));
                sb.owners.borrow_mut().push(idx);
            }
        }
        sb.fixed_rows.set(ids.borrow().len());
        let (owners, collapsed, ids2, l2) = (sb.owners.clone(), sb.collapsed.clone(), ids.clone(), list.clone());
        list.connect_row_activated(move |_, row| {
            let i = row.index() as usize;
            if ids2.borrow().get(i).is_none_or(|x| x.is_some()) {
                return;
            }
            let sec = owners.borrow()[i];
            let now_collapsed = {
                let mut c = collapsed.borrow_mut();
                if !c.remove(&sec) {
                    c.insert(sec);
                }
                c.contains(&sec)
            };
            if let Some((_, img)) = chevrons.borrow().iter().find(|(s, _)| *s == sec) {
                img.set_icon_name(Some(if now_collapsed { CHEVRON_CLOSED } else { CHEVRON_OPEN }));
            }
            for (j, o) in owners.borrow().iter().enumerate() {
                if *o == sec && j != i {
                    if let Some(r) = l2.row_at_index(j as i32) {
                        r.set_visible(!now_collapsed);
                    }
                }
            }
        });
        list.connect_row_selected(move |_, row| {
            let Some(row) = row else { return };
            let id = ids.borrow().get(row.index() as usize).cloned().flatten();
            if let (Some(id), Some(f)) = (id, on_select.borrow().as_ref()) {
                f(&id);
            }
        });
        sb
    }

    /// Campo de búsqueda de la barra lateral.
    pub fn search_entry(&self) -> &gtk::SearchEntry {
        &self.search
    }

    /// Botón del usuario (para la zona inferior de la barra).
    pub fn footer_widget(&self) -> &gtk::MenuButton {
        &self.footer.button
    }

    /// Avatar del pie (la vista le pone la carátula con `set_custom_image`).
    pub fn avatar(&self) -> &adw::Avatar {
        &self.footer.avatar
    }

    /// Pinta nombre y «@handle»; `None`: «Apple Music» con iniciales genéricas.
    pub fn set_profile(&self, profile: Option<&UserProfile>) {
        self.footer.set_profile(profile);
    }

    pub fn connect_logout(&self, f: impl Fn() + 'static) {
        *self.footer.on_logout.borrow_mut() = Some(Box::new(f));
    }

    pub fn connect_about(&self, f: impl Fn() + 'static) {
        *self.footer.on_about.borrow_mut() = Some(Box::new(f));
    }

    pub fn connect_language(&self, f: impl Fn() + 'static) {
        *self.footer.on_language.borrow_mut() = Some(Box::new(f));
    }

    pub fn connect_renderer(&self, f: impl Fn() + 'static) {
        *self.footer.on_renderer.borrow_mut() = Some(Box::new(f));
    }

    /// `Some(versión)`: punto rojo y entrada «Actualizar a la versión X»; `None`: los oculta.
    pub fn set_update_available(&self, version: Option<&str>) {
        self.footer.set_update_available(version);
    }

    pub fn connect_update(&self, f: impl Fn() + 'static) {
        *self.footer.on_update.borrow_mut() = Some(Box::new(f));
    }

    /// Dispara el mismo callback que el botón «Actualizar» (lo usa la bandeja); no hace nada si no hay.
    pub fn trigger_update(&self) {
        if let Some(f) = self.footer.on_update.borrow().as_ref() {
            f();
        }
    }

    pub fn widget(&self) -> &gtk::ListBox {
        &self.list
    }

    pub fn connect_select(&self, f: impl Fn(&str) + 'static) {
        *self.on_select.borrow_mut() = Some(Box::new(f));
    }

    /// Selecciona una entrada fija sin esperar al usuario.
    pub fn select(&self, id: &str) {
        let pos = self.ids.borrow().iter().position(|x| x.as_deref() == Some(id));
        if let Some(p) = pos {
            if let Some(r) = self.list.row_at_index(p as i32) {
                self.list.select_row(Some(&r));
            }
        }
    }

    /// Sustituye las entradas de «Mis playlists»: `(id de playlist, nombre, carátula)`. Devuelve
    /// `(id, fila, miniatura)` por cada una: quien la use le enlace gestos y cargue la carátula
    /// (p. ej. `art::show_art` con [`PLAYLIST_ART_PX`]). Las cargas de las filas anteriores se cancelan.
    pub fn set_my_playlists(&self, items: &[(String, String, Option<Artwork>)]) -> Vec<(String, gtk::ListBoxRow, gtk::Picture)> {
        for old in self.pics.borrow_mut().drain(..) {
            super::art::cancel_art(&old);
        }
        let fixed = self.fixed_rows.get();
        while self.ids.borrow().len() > fixed {
            let last = self.ids.borrow().len() as i32 - 1;
            if let Some(r) = self.list.row_at_index(last) {
                self.list.remove(&r);
            }
            self.ids.borrow_mut().pop();
            self.owners.borrow_mut().pop();
        }
        let pl_sec = SECTIONS.iter().position(|s| s.dynamic).unwrap_or(0);
        let hidden = self.collapsed.borrow().contains(&pl_sec);
        let mut rows = Vec::new();
        for (id, name, _art) in items {
            let (row, pic) = playlist_row(name);
            row.set_visible(!hidden);
            self.list.append(&row);
            self.owners.borrow_mut().push(pl_sec);
            self.ids.borrow_mut().push(Some(format!("{PLAYLIST_PREFIX}{id}")));
            self.pics.borrow_mut().push(pic.clone());
            rows.push((id.clone(), row, pic));
        }
        rows
    }
}

impl Default for Sidebar {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_label_contains_version() {
        assert!(update_label("build-20261207-ab12cd3").contains("build-20261207-ab12cd3"));
    }

    #[test]
    fn ids_table_is_stable_and_unique() {
        assert_eq!(ID_HOME, "home");
        assert_eq!(ID_RECENT, "library/recent");
        assert_eq!(ID_SEARCH, "search");
        assert_eq!(ID_LIB_PLAYLISTS, "library/playlists");
        assert_eq!(ID_LIB_ALBUMS, "library/albums");
        assert_eq!(ID_LIB_SONGS, "library/songs");
        let mut ids: Vec<&str> = SECTIONS.iter().flat_map(|s| s.entries.iter().map(|e| e.id)).collect();
        let n = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), n, "ids duplicados");
    }

    #[test]
    fn only_entries_with_a_page_are_visible() {
        let vis: Vec<&str> = visible_entries().map(|e| e.id).collect();
        assert_eq!(vis, [ID_HOME, ID_RECENT, ID_LIB_SONGS, ID_LIB_ALBUMS, ID_LIB_PLAYLISTS, ID_PODCASTS, ID_STATIONS]);
        assert!(!vis.contains(&ID_NEW));
        // Las secciones sin entradas visibles no se pintan.
        let titles: Vec<&str> = visible_sections().map(|(s, _)| s.title).collect();
        assert_eq!(titles, ["sidebar-apple-music", "sidebar-library", "sidebar-podcasts", "sidebar-playlists"]);
    }

    #[test]
    fn sections_follow_cider_order() {
        let titles: Vec<&str> = SECTIONS.iter().map(|s| s.title).collect();
        assert_eq!(titles, ["sidebar-apple-music", "sidebar-library", "sidebar-podcasts", "sidebar-apple-music-playlists", "sidebar-playlists"]);
        // La sección dinámica (playlists del usuario) sigue siendo la última.
        assert_eq!(SECTIONS.iter().position(|s| s.dynamic), Some(4));
        // Home es la primera entrada visible: la página por defecto.
        assert_eq!(visible_entries().next().map(|e| e.id), Some(ID_HOME));
    }

    #[test]
    fn search_has_no_sidebar_row_but_keeps_its_page_id() {
        assert_eq!(ID_SEARCH, "search");
        assert!(visible_entries().all(|e| e.id != ID_SEARCH));
        assert!(SECTIONS.iter().flat_map(|s| s.entries.iter()).all(|e| e.id != ID_SEARCH));
    }

    #[test]
    fn ctrl_f_focuses_search_even_while_typing() {
        assert!(is_focus_shortcut(gdk::Key::f, true, true));
        assert!(is_focus_shortcut(gdk::Key::F, true, false));
        assert!(!is_focus_shortcut(gdk::Key::f, false, false));
    }

    #[test]
    fn slash_focuses_search_only_when_not_typing() {
        assert!(is_focus_shortcut(gdk::Key::slash, false, false));
        assert!(!is_focus_shortcut(gdk::Key::slash, false, true));
        assert!(!is_focus_shortcut(gdk::Key::a, false, false));
    }

    #[test]
    fn only_non_blank_text_opens_the_search_page() {
        assert!(wants_search_page("rosalía"));
        assert!(!wants_search_page("   "));
        assert!(!wants_search_page(""));
    }

    #[test]
    fn playlist_fallback_icon_exists_in_adwaita() {
        // `media-playlist-symbolic` no existe en Adwaita (GTK pinta `image-missing`, rojo).
        assert_eq!(PLAYLIST_FALLBACK_ICON, "media-playlist-consecutive-symbolic");
        assert_ne!(PLAYLIST_FALLBACK_ICON, "media-playlist-symbolic");
    }
}
