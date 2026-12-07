//! Apagado ordenado: motor (con los `release` de sesiones del CDM), MPRIS y runtime.
use std::sync::mpsc;
use std::time::{Duration, Instant};

use mpris::MprisServer;

use crate::runtime::Services;

#[derive(Debug, Clone, PartialEq)]
pub struct ShutdownReport {
    /// El motor terminó (y liberó sus sesiones) dentro del plazo. `true` también si no había motor.
    pub engine_joined: bool,
    pub elapsed: Duration,
}

/// Apaga el motor (y MPRIS) sin consumir `Services`: lo usa la ventana, cuyas vistas aún
/// pueden tener clones. El runtime se libera al soltarse el último `Arc`.
pub fn shutdown_shared(services: &Services, mpris: Option<MprisServer>, timeout: Duration) -> ShutdownReport {
    let start = Instant::now();
    // MPRIS fuera del bus primero: los controles multimedia dejan de ver la app.
    drop(mpris);
    let engine_joined = match services.engine.clone() {
        None => true,
        Some(h) => {
            let deadline = start + timeout;
            let (tx, rx) = mpsc::channel();
            let spawned = std::thread::Builder::new().name("atemusic-shutdown".into()).spawn(move || {
                let _ = tx.send(h.shutdown_and_join_until(deadline));
            });
            match spawned {
                Ok(_) => rx.recv_timeout(timeout.saturating_sub(start.elapsed())).unwrap_or(false),
                Err(_) => false,
            }
        }
    };
    ShutdownReport { engine_joined, elapsed: start.elapsed() }
}

/// Apaga todo sin superar `timeout` (aprox.) y consume los servicios, incluido el runtime.
pub fn shutdown(services: Services, mpris: Option<MprisServer>, timeout: Duration) -> ShutdownReport {
    let start = Instant::now();
    let mut report = shutdown_shared(&services, mpris, timeout);
    // No esperar a tareas colgadas del runtime.
    let Services { rt, .. } = services;
    rt.shutdown_timeout(timeout.saturating_sub(start.elapsed()).min(Duration::from_millis(500)));
    report.elapsed = start.elapsed();
    report
}
