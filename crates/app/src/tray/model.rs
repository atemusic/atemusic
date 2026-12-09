//! Modelo puro del menú de la bandeja: qué entradas hay según el estado (sin D-Bus ni GTK).

use crate::tr::{tr, tr_args, Arg};

/// Estado que el menú necesita para decidir sus entradas.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TrayState {
    /// `None` = no hay pista.
    pub title: Option<String>,
    pub artist: Option<String>,
    pub playing: bool,
    /// Versión nueva disponible.
    pub update_tag: Option<String>,
}

/// Órdenes que el menú puede enviar a la app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayCmd {
    Show,
    Toggle,
    TogglePause,
    Update,
    Quit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    /// Texto ya compuesto, no pulsable.
    NowPlaying(String),
    Item { label: String, cmd: TrayCmd },
    Separator,
}

/// En dbusmenu `_` marca un mnemónico: se duplica para mostrarlo literal.
pub fn escape_label(s: &str) -> String {
    s.replace('_', "__")
}

fn item(label: String, cmd: TrayCmd) -> Entry {
    Entry::Item { label: escape_label(&label), cmd }
}

/// Entradas del menú, en orden, para el estado dado.
pub fn entries(s: &TrayState) -> Vec<Entry> {
    let mut v = Vec::new();
    let has_track = s.title.is_some();
    if let Some(title) = &s.title {
        let text = match &s.artist {
            Some(a) => format!("{title} — {a}"),
            None => title.clone(),
        };
        v.push(Entry::NowPlaying(escape_label(&text)));
        v.push(Entry::Separator);
    }
    v.push(item(tr("tray-show"), TrayCmd::Show));
    if has_track {
        let id = if s.playing { "tray-pause" } else { "tray-play" };
        v.push(item(tr(id), TrayCmd::TogglePause));
    }
    v.push(Entry::Separator);
    if let Some(tag) = &s.update_tag {
        v.push(item(tr_args("tray-update", &[("version", Arg::Str(tag))]), TrayCmd::Update));
        v.push(Entry::Separator);
    }
    v.push(item(tr("tray-quit"), TrayCmd::Quit));
    v
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseAction {
    HideToTray,
    Quit,
}

/// Con bandeja disponible cerrar la ventana la oculta; sin ella, cierra la app.
/// Si hay un relanzado pendiente (actualización), siempre se cierra para poder relanzar.
pub fn close_action(tray_available: bool, relaunch_pending: bool) -> CloseAction {
    if tray_available && !relaunch_pending { CloseAction::HideToTray } else { CloseAction::Quit }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tr::tr;

    fn playing(title: &str, artist: Option<&str>, playing: bool) -> TrayState {
        TrayState { title: Some(title.into()), artist: artist.map(Into::into), playing, update_tag: None }
    }

    fn cmds(es: &[Entry]) -> Vec<TrayCmd> {
        es.iter().filter_map(|e| if let Entry::Item { cmd, .. } = e { Some(*cmd) } else { None }).collect()
    }

    #[test]
    fn no_track_has_no_now_playing_nor_pause() {
        let es = entries(&TrayState::default());
        assert!(!es.iter().any(|e| matches!(e, Entry::NowPlaying(_))));
        let c = cmds(&es);
        assert!(!c.contains(&TrayCmd::TogglePause));
        assert!(c.contains(&TrayCmd::Show) && c.contains(&TrayCmd::Quit));
    }

    #[test]
    fn now_playing_joins_title_and_artist() {
        assert_eq!(entries(&playing("A", Some("B"), true))[0], Entry::NowPlaying("A — B".into()));
        assert_eq!(entries(&playing("A", None, true))[0], Entry::NowPlaying("A".into()));
    }

    #[test]
    fn pause_label_follows_playing() {
        let label = |p| {
            entries(&playing("A", None, p)).into_iter().find_map(|e| match e {
                Entry::Item { label, cmd: TrayCmd::TogglePause } => Some(label),
                _ => None,
            })
        };
        assert_eq!(label(true), Some(escape_label(&tr("tray-pause"))));
        assert_eq!(label(false), Some(escape_label(&tr("tray-play"))));
    }

    #[test]
    fn update_entry_only_with_update_tag() {
        let mut s = TrayState::default();
        assert!(!cmds(&entries(&s)).contains(&TrayCmd::Update));
        s.update_tag = Some("v2".into());
        let es = entries(&s);
        assert!(es.iter().any(|e| matches!(e, Entry::Item { label, cmd: TrayCmd::Update } if label.contains("v2"))));
    }

    #[test]
    fn quit_is_last() {
        for s in [TrayState::default(), playing("A", Some("B"), true), TrayState { update_tag: Some("v2".into()), ..Default::default() }] {
            assert!(matches!(entries(&s).last(), Some(Entry::Item { cmd: TrayCmd::Quit, .. })));
        }
    }

    #[test]
    fn escape_label_doubles_underscores() {
        assert_eq!(escape_label("a_b & c"), "a__b & c");
    }

    #[test]
    fn close_action_depends_on_tray() {
        assert_eq!(close_action(true, false), CloseAction::HideToTray);
        assert_eq!(close_action(false, false), CloseAction::Quit);
    }

    #[test]
    fn close_action_quits_when_relaunch_pending_even_with_tray() {
        assert_eq!(close_action(true, true), CloseAction::Quit);
        assert_eq!(close_action(false, true), CloseAction::Quit);
    }
}
