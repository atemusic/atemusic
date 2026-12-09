//! View-model de las listas de la biblioteca (stale-while-revalidate) y utilidades de
//! reproducción compartidas por las vistas de la Tarea 4.
use am_api::Song;
use library::Update;
use player::engine::Command;

use crate::tr::tr;

/// Estado de una consulta con caché: `Loading | Shown { items, stale } | Error`.
#[derive(Debug, Clone, PartialEq)]
pub enum LoadState<T> {
    /// Sin caché y esperando la primera respuesta.
    Loading,
    /// `stale`: el último refresco falló y se muestra lo guardado.
    Shown { items: T, stale: bool },
    /// Sin caché y sin respuesta: mensaje para el usuario.
    Error(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct LoadVm<T> {
    state: LoadState<T>,
    /// La última actualización fallida era de autenticación y aún no se ha atendido.
    relogin: bool,
}

/// Una lista de elementos con caché.
pub type ListVm<T> = LoadVm<Vec<T>>;

impl<T> LoadVm<T> {
    /// `cached`: lo que devuelve `Query::cached`.
    pub fn from_query(cached: Option<T>) -> Self {
        let state = match cached {
            Some(items) => LoadState::Shown { items, stale: false },
            None => LoadState::Loading,
        };
        LoadVm { state, relogin: false }
    }

    /// Aplica una actualización. Devuelve el texto de un toast si el refresco falló.
    pub fn on_update(&mut self, u: Update<T>) -> Option<String> {
        match u {
            Update::Fresh(items) => {
                self.state = LoadState::Shown { items, stale: false };
                None
            }
            Update::Failed { message: msg, auth } => {
                self.relogin |= auth;
                // Con la sesión caducada el aviso es el diálogo de login, no «Sin conexión».
                let toast = self.on_failed(msg);
                if auth {
                    None
                } else {
                    toast
                }
            }
        }
    }

    fn on_failed(&mut self, msg: String) -> Option<String> {
        match &mut self.state {
                LoadState::Shown { stale, .. } => {
                    *stale = true;
                    Some(tr("library-offline-cached"))
                }
                _ => {
                    self.state = LoadState::Error(crate::user_error::with_detail("error-generic", &msg));
                    Some(tr("error-offline"))
                }
        }
    }

    /// `true` una sola vez tras un fallo de autenticación: la vista debe pedir el nuevo login.
    pub fn take_relogin(&mut self) -> bool {
        std::mem::take(&mut self.relogin)
    }

    /// El usuario pulsa «Actualizar»: si había un error vuelve a «cargando»; lo mostrado se conserva.
    pub fn begin_refresh(&mut self) {
        if matches!(self.state, LoadState::Error(_)) {
            self.state = LoadState::Loading;
        }
    }

    pub fn state(&self) -> &LoadState<T> {
        &self.state
    }

    pub fn items(&self) -> Option<&T> {
        match &self.state {
            LoadState::Shown { items, .. } => Some(items),
            _ => None,
        }
    }

    pub fn is_stale(&self) -> bool {
        matches!(self.state, LoadState::Shown { stale: true, .. })
    }
}

/// Separa los datos de una actualización de lista de su número de elementos: los datos van
/// directos al `ListStore` (una sola copia) y el view-model solo guarda el recuento.
pub fn split_update<T>(u: Update<Vec<T>>) -> (Update<usize>, Option<Vec<T>>) {
    match u {
        Update::Fresh(items) => (Update::Fresh(items.len()), Some(items)),
        Update::Failed { message, auth } => (Update::Failed { message, auth }, None),
    }
}

/// Píxeles de carátula que hay que pedir para un widget de `size` px lógicos con
/// `scale_factor` `scale`: tamaño real redondeado al múltiplo de 16 superior (150 → 160,
/// 40 → 48), para compartir ficheros y texturas entre vistas.
pub fn art_px(size: i32, scale: i32) -> u32 {
    let px = (size.max(1) as u32) * (scale.max(1) as u32);
    px.div_ceil(16) * 16
}

/// Id que se reproduce: el `catalog_id` de una canción de la biblioteca si existe; si no, `id`.
pub fn play_id(s: &Song) -> &str {
    s.catalog_id.as_deref().unwrap_or(&s.id)
}

/// Cola para reproducir `songs` empezando en `index`. Se descartan las canciones no
/// reproducibles; `None` si la elegida no lo es o no hay nada que reproducir.
pub fn queue_from(songs: &[Song], index: usize) -> Option<(Vec<String>, usize)> {
    if !songs.get(index)?.playable {
        return None;
    }
    let start = songs[..index].iter().filter(|s| s.playable).count();
    let ids = songs.iter().filter(|s| s.playable).map(|s| play_id(s).to_owned()).collect();
    Some((ids, start))
}

/// Órdenes del botón «Aleatorio»: activa el modo y carga las canciones reproducibles
/// empezando por la `pick`-ésima (módulo su número; el llamante aporta el azar).
pub fn shuffle_all(songs: &[Song], pick: usize) -> Option<Vec<Command>> {
    let n = songs.iter().filter(|s| s.playable).count();
    if n == 0 {
        return None;
    }
    let ids = songs.iter().filter(|s| s.playable).map(|s| play_id(s).to_owned()).collect();
    Some(vec![Command::SetShuffle(true), Command::Load { queue: ids, start: pick % n }])
}

/// Comando para reproducir todas las canciones desde el principio.
pub fn play_all(songs: &[Song]) -> Option<Command> {
    let first = songs.iter().position(|s| s.playable)?;
    queue_from(songs, first).map(|(queue, start)| Command::Load { queue, start })
}
