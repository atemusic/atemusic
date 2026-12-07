//! Carátulas asíncronas: descarga/caché en tokio, decodificación fuera de GTK y una caché LRU
//! de texturas (≤ 64 entradas). Lo usan la barra, la cola, la búsqueda, el perfil y las vistas
//! de biblioteca. Interfaz pública: [`show_art`] muestra una carátula en un [`ArtTarget`] (la
//! carga en curso queda atada al widget) y [`cancel_art`] la cancela y vacía el widget (p. ej.
//! al reciclar una fila).
use std::cell::RefCell;
use std::sync::{Arc, OnceLock};

use library::Artwork;
use relm4::adw;
use relm4::gtk::{self, gdk, gio, glib, prelude::*};
use tokio::sync::Semaphore;

use super::Ctx;

const TEXTURE_CACHE_MAX: usize = 64;

type TexKey = (String, u32);

thread_local! {
    static TEXTURES: RefCell<Vec<(TexKey, gdk::Texture)>> = const { RefCell::new(Vec::new()) };
}

fn cache_get(key: &TexKey) -> Option<gdk::Texture> {
    TEXTURES.with(|c| {
        let mut c = c.borrow_mut();
        let pos = c.iter().position(|(k, _)| k == key)?;
        let e = c.remove(pos);
        let t = e.1.clone();
        c.push(e);
        Some(t)
    })
}

fn cache_put(key: TexKey, t: gdk::Texture) {
    TEXTURES.with(|c| {
        let mut c = c.borrow_mut();
        c.retain(|(k, _)| *k != key);
        c.push((key, t));
        while c.len() > TEXTURE_CACHE_MAX {
            c.remove(0);
        }
    });
}

/// Descargas de carátulas simultáneas como máximo (global a toda la app).
const ART_DOWNLOADS: usize = 6;

fn art_slots() -> &'static Arc<Semaphore> {
    static SLOTS: OnceLock<Arc<Semaphore>> = OnceLock::new();
    SLOTS.get_or_init(|| Arc::new(Semaphore::new(ART_DOWNLOADS)))
}

/// Carga pendiente de una carátula. Soltarla (o llamar a `cancel`) la aborta: lo usan las filas
/// reutilizadas por un `ListView`, que cancelan en `unbind`.
struct ArtTask {
    net: tokio::task::AbortHandle,
    ui: glib::JoinHandle<()>,
}

impl ArtTask {
    pub fn cancel(&self) {
        self.net.abort();
        self.ui.abort();
    }
}

impl Drop for ArtTask {
    fn drop(&mut self) {
        self.cancel();
    }
}

const ART_TASK_KEY: &str = "atemusic-art-task";

/// Guarda la carga en curso en el widget; la anterior (si la hay) se cancela.
fn attach_art_task(w: &impl IsA<glib::Object>, t: Option<ArtTask>) {
    // SAFETY: la clave es privada de este módulo y siempre guarda un `ArtTask`.
    unsafe {
        match t {
            Some(t) => w.set_data(ART_TASK_KEY, t),
            None => drop(w.steal_data::<ArtTask>(ART_TASK_KEY)),
        }
    }
}

/// Cancela la carga pendiente del widget (en `unbind`).
fn cancel_art_task(w: &impl IsA<glib::Object>) {
    attach_art_task(w, None);
}

/// Decodifica la carátula a como mucho `px`. Las de Apple Music (con `{w}`) ya vienen al tamaño pedido
/// y se cargan igual que siempre; el resto se reduce al decodificar (también ficheros antiguos de la caché).
fn decode_art(path: std::path::PathBuf, px: u32, templated: bool) -> Option<gdk::Texture> {
    if templated {
        return gdk::Texture::from_filename(path).ok();
    }
    let pix = gdk::gdk_pixbuf::Pixbuf::from_file_at_scale(path, px as i32, px as i32, true).ok()?;
    Some(gdk::Texture::for_pixbuf(&pix))
}

/// Carga la carátula sin bloquear GTK: descarga/caché en tokio (máx. 6 a la vez) y
/// decodificación en un hilo aparte. `done` se llama en el hilo de GTK (con `None` si falla).
/// Devuelve `None` si estaba en la caché de texturas (`done` ya se ha llamado).
fn load_art(ctx: &Ctx, art: &Artwork, px: u32, done: impl FnOnce(Option<gdk::Texture>) + 'static) -> Option<ArtTask> {
    let key = (art.url.clone(), px);
    if let Some(t) = cache_get(&key) {
        done(Some(t));
        return None;
    }
    let lib = ctx.services.library.clone();
    let art = art.clone();
    let templated = art.url.contains("{w}");
    let task = ctx.services.rt.spawn(async move {
        let _slot = art_slots().acquire().await.ok()?;
        lib.artwork_file(&art, px).await
    });
    let net = task.abort_handle();
    let ui = glib::spawn_future_local(async move {
        let path = task.await.ok().flatten();
        let tex = match path {
            Some(p) => gio::spawn_blocking(move || decode_art(p, px, templated)).await.ok().flatten(),
            None => None,
        };
        if let Some(t) = &tex {
            cache_put(key, t.clone());
        }
        done(tex);
    });
    Some(ArtTask { net, ui })
}

/// Widget que sabe mostrar una carátula (o quedar vacío). Lo implementan los que usa la app.
pub trait ArtTarget: IsA<gtk::Widget> + IsA<glib::Object> {
    fn set_texture(&self, t: &gdk::Texture);
    fn set_empty(&self);
}

impl ArtTarget for gtk::Picture {
    fn set_texture(&self, t: &gdk::Texture) {
        self.set_paintable(Some(t));
    }
    fn set_empty(&self) {
        self.set_paintable(None::<&gdk::Paintable>);
    }
}

impl ArtTarget for gtk::Image {
    fn set_texture(&self, t: &gdk::Texture) {
        self.set_paintable(Some(t));
    }
    fn set_empty(&self) {
        self.set_paintable(gdk::Paintable::NONE);
        self.set_icon_name(Some("audio-x-generic-symbolic"));
    }
}

impl ArtTarget for adw::Avatar {
    fn set_texture(&self, t: &gdk::Texture) {
        self.set_custom_image(Some(t));
    }
    fn set_empty(&self) {
        self.set_custom_image(None::<&gdk::Paintable>);
    }
}

/// Muestra la carátula `art` (a `px` píxeles) en `w`. El nombre del widget guarda la clave de la
/// petición vigente: si ya es esa, no hace nada; si cambia, se cancela la carga anterior y una
/// respuesta tardía de una petición vieja no pinta (filas recicladas).
pub fn show_art<W: ArtTarget>(ctx: &Ctx, w: &W, art: Option<&Artwork>, px: u32) {
    let key = art.map(|a| format!("{}@{px}", a.url)).unwrap_or_default();
    if !key.is_empty() && w.widget_name() == key {
        return;
    }
    cancel_art_task(w);
    w.set_empty();
    w.set_widget_name(&key);
    let Some(art) = art else { return };
    // La clave debe estar puesta antes: con la textura en la LRU, `done` se llama síncrono.
    let weak = w.downgrade();
    let task = load_art(ctx, art, px, move |tex| {
        if let (Some(t), Some(w)) = (tex, weak.upgrade()) {
            if w.widget_name() == key {
                w.set_texture(&t);
            }
        }
    });
    attach_art_task(w, task);
}

/// Cancela la carga pendiente de `w` y olvida su clave (en `unbind`).
pub fn cancel_art<W: ArtTarget>(w: &W) {
    cancel_art_task(w);
    w.set_widget_name("");
}
