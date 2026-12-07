//! Núcleo stale-while-revalidate: refrescos deduplicados por clave y canal de actualizaciones.
use std::any::Any;
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use am_api::ApiError;
use cache::{now_secs, Cache, Cached};
use tokio::sync::mpsc::{self, Sender};

use crate::MusicApi;

/// Resultado de un refresco en segundo plano.
#[derive(Debug, Clone, PartialEq)]
pub enum Update<T> {
    Fresh(T),
    /// `auth` es `true` si la causa es una sesión inválida o caducada (`ApiError::UserTokenInvalid`):
    /// la interfaz debería pedir un nuevo inicio de sesión en vez de solo mostrar el mensaje.
    Failed { message: String, auth: bool },
}

/// Lo cacheado (si hay) y el canal por el que llegará el refresco.
/// Si lo cacheado está fresco, el canal se cierra sin mensajes.
pub struct Query<T> {
    pub cached: Option<T>,
    pub updates: mpsc::Receiver<Update<T>>,
}

pub(crate) type Fetch<T> =
    Box<dyn FnOnce(Arc<dyn MusicApi>) -> Pin<Box<dyn Future<Output = Result<T, ApiError>> + Send>> + Send>;
pub(crate) type Store<T> = Box<dyn FnOnce(&Cache, &T) + Send>;

#[derive(Default)]
pub(crate) struct Swr {
    /// Clave → emisores (`Sender<Update<T>>` borrados) a la espera del refresco en vuelo.
    inflight: Mutex<HashMap<String, Vec<Box<dyn Any + Send>>>>,
    /// Claves invalidadas por escrituras: se tratan como caducadas.
    dirty: Mutex<HashSet<String>>,
}

impl Swr {
    pub(crate) fn invalidate(&self, key: &str) {
        self.dirty.lock().expect("mutex envenenado").insert(key.to_string());
    }

    pub(crate) fn is_dirty(&self, key: &str) -> bool {
        self.dirty.lock().expect("mutex envenenado").contains(key)
    }

    fn take_dirty(&self, key: &str) -> bool {
        self.dirty.lock().expect("mutex envenenado").remove(key)
    }
}

pub(crate) struct Ctx {
    pub api: Arc<dyn MusicApi>,
    pub cache: Arc<Cache>,
    pub swr: Swr,
    pub meta: crate::tracks::MetaState,
}

pub(crate) fn run<T>(
    ctx: &Arc<Ctx>,
    rt: &tokio::runtime::Handle,
    key: String,
    ttl: Duration,
    cached: Option<Cached<T>>,
    fetch: Fetch<T>,
    store: Store<T>,
) -> Query<T>
where
    T: Clone + Send + 'static,
{
    let (tx, rx) = mpsc::channel(1);
    let fresh = cached.as_ref().is_some_and(|c| c.is_fresh(ttl, now_secs())) && !ctx.swr.is_dirty(&key);
    let value = cached.map(|c| c.value);
    if fresh {
        return Query { cached: value, updates: rx };
    }
    {
        let mut inflight = ctx.swr.inflight.lock().expect("mutex envenenado");
        if let Some(waiters) = inflight.get_mut(&key) {
            waiters.push(Box::new(tx));
            return Query { cached: value, updates: rx };
        }
        inflight.insert(key.clone(), vec![Box::new(tx) as Box<dyn Any + Send>]);
    }
    let ctx = ctx.clone();
    rt.spawn(async move {
        // Si esta tarea muere (pánico/cancelación), el guard libera la clave.
        let mut guard = InflightGuard { ctx: ctx.clone(), key: key.clone(), was_dirty: ctx.swr.take_dirty(&key), done: false };
        let update = match fetch(ctx.api.clone()).await {
            Ok(t) => {
                // Escritura en una transacción y fuera de los hilos asíncronos.
                let cache = ctx.cache.clone();
                let t = tokio::task::spawn_blocking(move || {
                    store(&cache, &t);
                    t
                })
                .await;
                match t {
                    Ok(t) => Update::Fresh(t),
                    Err(e) => Update::Failed { message: format!("could not save to cache: {e}"), auth: false },
                }
            }
            Err(e) => {
                if guard.was_dirty {
                    ctx.swr.invalidate(&key);
                }
                Update::Failed { message: e.to_string(), auth: matches!(e, ApiError::UserTokenInvalid) }
            }
        };
        for w in guard.finish() {
            if let Ok(s) = w.downcast::<Sender<Update<T>>>() {
                let _ = s.try_send(update.clone());
            }
        }
    });
    Query { cached: value, updates: rx }
}

/// Retira la clave de `inflight` al terminar o, si la tarea cae, al soltarse (`Drop`).
/// Los receptores esperando ven el canal cerrado.
struct InflightGuard {
    ctx: Arc<Ctx>,
    key: String,
    was_dirty: bool,
    done: bool,
}

impl InflightGuard {
    fn finish(&mut self) -> Vec<Box<dyn Any + Send>> {
        self.done = true;
        self.ctx.swr.inflight.lock().unwrap_or_else(|e| e.into_inner()).remove(&self.key).unwrap_or_default()
    }
}

impl Drop for InflightGuard {
    fn drop(&mut self) {
        if !self.done {
            if self.was_dirty {
                self.ctx.swr.invalidate(&self.key);
            }
            self.finish();
        }
    }
}
