//! Servicio StatusNotifierItem (bandeja del sistema) sobre `ksni`, en el runtime tokio de la app.

use std::sync::Arc;

use ksni::menu::{MenuItem, StandardItem};
use ksni::{Handle, OfflineReason, Tray, TrayMethods};

use super::model::{entries, Entry, TrayCmd, TrayState};
use crate::app::APP_ID;

type OnCmd = Arc<dyn Fn(TrayCmd) + Send + Sync>;
type OnAvail = Arc<dyn Fn(bool) + Send + Sync>;

struct AtemusicTray {
    state: TrayState,
    on_cmd: OnCmd,
    on_availability: OnAvail,
}

impl Tray for AtemusicTray {
    fn id(&self) -> String {
        "atemusic".into()
    }

    fn icon_name(&self) -> String {
        APP_ID.into()
    }

    fn title(&self) -> String {
        "atemusic".into()
    }

    /// Clic izquierdo sobre el icono.
    fn activate(&mut self, _x: i32, _y: i32) {
        (self.on_cmd)(TrayCmd::Toggle);
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        entries(&self.state)
            .into_iter()
            .map(|e| match e {
                Entry::NowPlaying(label) => {
                    StandardItem { label, enabled: false, ..Default::default() }.into()
                }
                Entry::Item { label, cmd } => StandardItem {
                    label,
                    activate: Box::new(move |t: &mut Self| (t.on_cmd)(cmd)),
                    ..Default::default()
                }
                .into(),
                Entry::Separator => MenuItem::Separator,
            })
            .collect()
    }

    fn watcher_online(&self) {
        (self.on_availability)(true);
    }

    /// Devuelve `true` para mantener el servicio vivo: el watcher puede volver (p. ej. reinicio del shell).
    fn watcher_offline(&self, _reason: OfflineReason) -> bool {
        (self.on_availability)(false);
        true
    }
}

pub struct TrayHandle {
    rt: tokio::runtime::Handle,
    handle: Handle<AtemusicTray>,
}

impl TrayHandle {
    /// Arranca el icono en `rt` (el runtime tokio ya existente; ksni usa zbus con la feature `tokio`).
    /// `on_cmd` y `on_availability` se llaman desde el hilo del servicio: deben limitarse a enviar por un canal.
    /// Devuelve `None` si no hay watcher SNI (o D-Bus) en el bus.
    pub fn spawn(
        rt: &tokio::runtime::Handle,
        on_cmd: impl Fn(TrayCmd) + Send + Sync + 'static,
        on_availability: impl Fn(bool) + Send + Sync + 'static,
    ) -> Option<TrayHandle> {
        let tray = AtemusicTray {
            state: TrayState::default(),
            on_cmd: Arc::new(on_cmd),
            on_availability: Arc::new(on_availability),
        };
        // Se llama desde el hilo de GTK (fuera del runtime), por lo que `block_on` es válido.
        match rt.block_on(tray.spawn()) {
            Ok(handle) => Some(TrayHandle { rt: rt.clone(), handle }),
            Err(e) => {
                eprintln!("bandeja: no disponible ({e})");
                None
            }
        }
    }

    /// Reemplaza el estado y refresca el menú (sin bloquear al llamante).
    pub fn set_state(&self, s: TrayState) {
        let handle = self.handle.clone();
        self.rt.spawn(async move {
            handle.update(move |t| t.state = s).await;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tray(state: TrayState) -> AtemusicTray {
        AtemusicTray { state, on_cmd: Arc::new(|_| {}), on_availability: Arc::new(|_| {}) }
    }

    #[test]
    fn menu_maps_entries_one_to_one() {
        let s = TrayState { title: Some("A".into()), artist: Some("B".into()), playing: true, update_tag: Some("v2".into()) };
        let t = tray(s.clone());
        let m = t.menu();
        let e = entries(&s);
        assert_eq!(m.len(), e.len());
        for (mi, en) in m.iter().zip(&e) {
            match (mi, en) {
                (MenuItem::Standard(i), Entry::NowPlaying(l)) => assert!(!i.enabled && &i.label == l),
                (MenuItem::Standard(i), Entry::Item { label, .. }) => assert!(i.enabled && &i.label == label),
                (MenuItem::Separator, Entry::Separator) => {}
                _ => panic!("mapeo incorrecto"),
            }
        }
    }

    #[test]
    fn item_activation_sends_its_command() {
        let got = Arc::new(std::sync::Mutex::new(Vec::new()));
        let g = got.clone();
        let mut t = AtemusicTray {
            state: TrayState::default(),
            on_cmd: Arc::new(move |c| g.lock().unwrap().push(c)),
            on_availability: Arc::new(|_| {}),
        };
        t.activate(0, 0);
        let items = t.menu();
        if let MenuItem::Standard(i) = items.last().unwrap() {
            (i.activate)(&mut t);
        }
        assert_eq!(*got.lock().unwrap(), vec![TrayCmd::Toggle, TrayCmd::Quit]);
    }

    #[test]
    fn watcher_offline_notifies_and_keeps_service() {
        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
        let s = seen.clone();
        let t = AtemusicTray {
            state: TrayState::default(),
            on_cmd: Arc::new(|_| {}),
            on_availability: Arc::new(move |b| s.lock().unwrap().push(b)),
        };
        assert!(t.watcher_offline(OfflineReason::No));
        t.watcher_online();
        assert_eq!(*seen.lock().unwrap(), vec![false, true]);
    }
}
