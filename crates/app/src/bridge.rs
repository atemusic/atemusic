//! Puente hilos/tokio → hilo de GTK.
//!
//! - Desde un hilo con `std::sync::mpsc` (p. ej. los eventos del motor): [`spawn_forward`].
//! - Desde tokio u otro hilo: crea un `async_channel::unbounded()`, envía con `try_send` o
//!   `send_blocking` y recibe con [`forward_async`] en el hilo de GTK.
//! - Una función bloqueante en el pool de tokio, con el resultado en GTK: [`run_blocking`].
//! - Un futuro en tokio, con el resultado en GTK: [`run_async`].
//! - Salir a un hilo bloqueante desde dentro de un futuro que ya corre en tokio: [`unblock`].
use relm4::gtk::glib;

/// Ejecuta `f` en el hilo de GTK por cada mensaje de `rx`. Debe llamarse desde el hilo de GTK.
pub fn forward_async<T: 'static>(rx: async_channel::Receiver<T>, f: impl Fn(T) + 'static) {
    glib::MainContext::default().spawn_local(async move {
        while let Ok(v) = rx.recv().await {
            f(v);
        }
    });
}

/// Lleva los mensajes de un canal `std::sync::mpsc` al hilo de GTK (con un hilo auxiliar que
/// bloquea en `recv`; termina cuando el emisor se cierra o la interfaz deja de recibir).
pub fn spawn_forward<T: Send + 'static>(rx: std::sync::mpsc::Receiver<T>, f: impl Fn(T) + 'static) {
    let (tx, arx) = async_channel::unbounded();
    let spawned = std::thread::Builder::new().name("atemusic-bridge".into()).spawn(move || {
        while let Ok(v) = rx.recv() {
            if tx.send_blocking(v).is_err() {
                break;
            }
        }
    });
    if spawned.is_ok() {
        forward_async(arx, f);
    }
}

/// Ejecuta `work` en el pool bloqueante de `rt` y llama a `done` exactamente una vez en el hilo
/// de GTK: con `Some(resultado)`, o con `None` si `work` hizo pánico o se canceló.
/// Debe llamarse desde el hilo de GTK.
pub fn run_blocking<R: Send + 'static>(
    rt: &tokio::runtime::Handle,
    work: impl FnOnce() -> R + Send + 'static,
    done: impl FnOnce(Option<R>) + 'static,
) {
    let task = rt.spawn_blocking(work);
    glib::spawn_future_local(async move { done(task.await.ok()) });
}

/// Como [`run_blocking`], pero para un futuro que necesita el reactor de tokio.
pub fn run_async<R: Send + 'static>(
    rt: &tokio::runtime::Handle,
    fut: impl std::future::Future<Output = R> + Send + 'static,
    done: impl FnOnce(Option<R>) + 'static,
) {
    let task = rt.spawn(fut);
    glib::spawn_future_local(async move { done(task.await.ok()) });
}

/// Ejecuta `work` en un hilo bloqueante desde dentro de un futuro que ya corre en tokio;
/// `None` si `work` hizo pánico o se canceló.
pub async fn unblock<R: Send + 'static>(work: impl FnOnce() -> R + Send + 'static) -> Option<R> {
    tokio::task::spawn_blocking(work).await.ok()
}
