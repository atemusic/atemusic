//! Lógica pura de la página «Radio»: subtítulo de tarjeta y textos de error.
use radio::{RadioError, Station};

/// «{codec} {bitrate}», o el país si falta el codec.
pub fn card_subtitle(st: &Station) -> String {
    match (st.codec.as_deref().filter(|c| !c.is_empty()), st.bitrate.filter(|b| *b > 0)) {
        (Some(c), Some(b)) => format!("{c} {b}"),
        (Some(c), None) => c.to_owned(),
        (None, _) => st.country.clone().unwrap_or_default(),
    }
}

/// Texto traducido del error al añadir una emisora por URL.
pub fn error_text(e: &RadioError) -> String {
    let id = match e {
        RadioError::Unsupported => "radio-error-unsupported",
        RadioError::NotAudio => "radio-error-not-audio",
        RadioError::Offline => "error-offline",
        _ => "radio-error-add-failed",
    };
    crate::tr::tr(id)
}

/// Id del texto del error de reproducción de una emisora (lo traduce el llamador); `None` si no tiene texto propio
/// y vale el mensaje del motor.
pub fn playback_error_text(kind: player::engine::ErrorKind) -> Option<&'static str> {
    use player::engine::ErrorKind;
    match kind {
        ErrorKind::Format => Some("radio-error-unsupported"),
        ErrorKind::Network => Some("radio-playback-cut"),
        ErrorKind::Unavailable => Some("radio-playback-unavailable"),
        _ => None,
    }
}
