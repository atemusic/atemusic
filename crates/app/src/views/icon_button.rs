//! Botón circular con icono y leyenda visible debajo (sin tooltip).
//! La leyenda sirve también de etiqueta accesible del botón.
use relm4::gtk::{self, prelude::*};
use std::path::PathBuf;
use std::sync::Once;

/// Iconos simbólicos propios (el tema Adwaita no los trae).
const OWN_ICONS: [(&str, &str); 3] = [
    ("atemusic-bell-symbolic", include_str!("../../icons/atemusic-bell-symbolic.svg")),
    ("atemusic-bell-filled-symbolic", include_str!("../../icons/atemusic-bell-filled-symbolic.svg")),
    ("atemusic-playlist-add-symbolic", include_str!("../../icons/atemusic-playlist-add-symbolic.svg")),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ActionStyle {
    Primary,
    Secondary,
}

/// Icono y clave i18n de la leyenda del botón de suscripción.
pub fn subscribe_look(subscribed: bool) -> (&'static str, &'static str) {
    if subscribed {
        ("atemusic-bell-filled-symbolic", "podcast-subscribed")
    } else {
        ("atemusic-bell-symbolic", "podcast-subscribe")
    }
}

/// Icono y clave i18n del botón de biblioteca (según esté ya añadido).
pub fn library_look(added: bool) -> (&'static str, &'static str) {
    if added { ("object-select-symbolic", "action-in-library") } else { ("list-add-symbolic", "action-add-to-library") }
}

/// Clases CSS del botón y tamaño de icono en píxeles.
pub fn style_spec(style: ActionStyle) -> (&'static [&'static str], i32) {
    match style {
        ActionStyle::Primary => (&["suggested-action", "circular"], 32),
        ActionStyle::Secondary => (&["flat", "circular"], 16),
    }
}

fn own_icons_dir() -> PathBuf {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .unwrap_or_else(std::env::temp_dir);
    base.join("atemusic/icons")
}

/// Registra (una vez) los iconos propios en el tema de iconos.
fn ensure_own_icons() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let root = own_icons_dir();
        let dir = root.join("hicolor/scalable/actions");
        if std::fs::create_dir_all(&dir).is_err() {
            return;
        }
        for (name, svg) in OWN_ICONS {
            let _ = std::fs::write(dir.join(format!("{name}.svg")), svg);
        }
        if let Some(display) = gtk::gdk::Display::default() {
            gtk::IconTheme::for_display(&display).add_search_path(&root);
        }
    });
}

/// Columna botón + leyenda. Devuelve la columna y el botón.
pub fn action_button(icon: &str, label: &str, style: ActionStyle) -> (gtk::Box, gtk::Button) {
    ensure_own_icons();
    let (classes, px) = style_spec(style);
    let image = gtk::Image::builder().icon_name(icon).pixel_size(px).build();
    let button = gtk::Button::builder().child(&image).css_classes(classes.to_vec()).halign(gtk::Align::Center).build();
    if style == ActionStyle::Primary {
        button.set_size_request(64, 64);
    }
    button.update_property(&[gtk::accessible::Property::Label(label)]);
    let caption = gtk::Label::builder().label(label).css_classes(["caption"]).justify(gtk::Justification::Center).wrap(true).max_width_chars(12).build();
    let col = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(4).halign(gtk::Align::Center).valign(gtk::Align::Start).build();
    col.append(&button);
    col.append(&caption);
    (col, button)
}

/// Cambia icono y leyenda de un botón creado con [`action_button`].
pub fn set_look(button: &gtk::Button, icon: &str, label: &str) {
    if let Some(img) = button.child().and_downcast::<gtk::Image>() {
        img.set_icon_name(Some(icon));
    }
    if let Some(cap) = button.next_sibling().and_downcast::<gtk::Label>() {
        cap.set_label(label);
    }
    button.update_property(&[gtk::accessible::Property::Label(label)]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subscribe_alterna_icono_y_leyenda() {
        assert_eq!(subscribe_look(false), ("atemusic-bell-symbolic", "podcast-subscribe"));
        assert_eq!(subscribe_look(true), ("atemusic-bell-filled-symbolic", "podcast-subscribed"));
    }

    #[test]
    fn biblioteca_pasa_a_check() {
        assert_eq!(library_look(false).0, "list-add-symbolic");
        assert_eq!(library_look(true), ("object-select-symbolic", "action-in-library"));
        assert_eq!(library_look(false).1, "action-add-to-library");
    }

    #[test]
    fn primario_lleva_acento_y_secundario_es_plano() {
        assert!(style_spec(ActionStyle::Primary).0.contains(&"suggested-action"));
        assert!(style_spec(ActionStyle::Secondary).0.contains(&"flat"));
        assert!(!style_spec(ActionStyle::Secondary).0.contains(&"suggested-action"));
    }
}
