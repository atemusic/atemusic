//! Mensajes de error para el usuario. Los crates de bajo nivel dan su error en inglés técnico;
//! aquí se convierte en un texto traducido y, si no tiene mensaje propio, se añade el detalle
//! técnico entre paréntesis.

use crate::runtime::BootstrapError;
use crate::tr::tr;
use am_api::ApiError;
use am_auth::login::LoginError;
use player::engine::ErrorKind;
use std::fmt::Display;
use std::path::PathBuf;

/// «<texto traducido de `id`> (<detalle técnico>)».
pub fn with_detail(id: &str, detail: &dyn Display) -> String {
    format!("{} ({detail})", tr(id))
}

/// Mensaje de un error de la API de Apple Music.
pub fn api(e: &ApiError) -> String {
    match e {
        ApiError::UserTokenInvalid => tr("error-session-expired"),
        ApiError::RateLimited => tr("error-rate-limited"),
        ApiError::NotEditable => tr("error-playlist-not-editable"),
        ApiError::NotSupported => tr("error-forbidden"),
        ApiError::FlavorUnavailable { .. } => tr("error-flavor-unavailable"),
        ApiError::LicenseDenied(_) => tr("error-license-denied"),
        ApiError::Http(_) => with_detail("error-connection", e),
        _ => with_detail("error-generic", e),
    }
}

/// Mensaje de un fallo de arranque.
pub fn bootstrap(e: &BootstrapError) -> String {
    match e {
        BootstrapError::Auth => tr("error-session-expired"),
        BootstrapError::Offline(d) => with_detail("boot-offline", d),
        BootstrapError::Cache(d) => with_detail("boot-cache-failed", d),
        BootstrapError::Runtime(d) => with_detail("boot-runtime-failed", d),
    }
}

/// Mensaje de un fallo del inicio de sesión por navegador.
pub fn login(e: &LoginError) -> String {
    match e {
        LoginError::Timeout => tr("login-timeout"),
        LoginError::Browser(_) => with_detail("login-browser-failed", e),
        LoginError::Server(_) => with_detail("login-start-failed", e),
    }
}

/// Mensaje de un error del motor de reproducción (`message` es el detalle técnico en inglés).
pub fn playback(kind: ErrorKind, message: &str) -> String {
    match kind {
        ErrorKind::Auth => tr("error-session-expired"),
        ErrorKind::Network => with_detail("error-playback-network", &message),
        ErrorKind::Drm => with_detail("error-drm", &message),
        ErrorKind::Output => with_detail("error-audio-output", &message),
        ErrorKind::Format | ErrorKind::Unavailable => with_detail("error-playback-failed", &message),
    }
}

/// Mensaje de `LocateError`: rutas buscadas y cómo instalar Chrome.
pub fn cdm_missing(searched: &[PathBuf]) -> String {
    let mut s = tr("error-cdm-missing");
    for p in searched {
        s.push_str("\n  ");
        s.push_str(&p.display().to_string());
    }
    s.push('\n');
    s.push_str(&tr("error-cdm-install-hint"));
    s
}
