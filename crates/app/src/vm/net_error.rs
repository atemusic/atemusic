//! Texto del aviso para un fallo de red de podcasts: «Sin conexión» solo si de verdad no hay red.

use crate::tr::{tr, tr_args, Arg};
use podcasts::NetError;

/// Qué se estaba haciendo cuando falló.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetAction<'a> {
    /// Búsqueda en el directorio de podcasts.
    Search,
    /// Actualización del feed del programa con ese título.
    Refresh(&'a str),
}

pub fn net_error_text(err: &NetError, action: NetAction<'_>) -> String {
    match (err, action) {
        (NetError::Offline, _) => tr("error-offline"),
        (NetError::Feed(_), _) => tr("podcast-feed-invalid"),
        (_, NetAction::Search) => tr("podcast-search-failed"),
        (_, NetAction::Refresh(show)) => tr_args("podcast-refresh-failed", &[("show", Arg::Str(show))]),
    }
}
