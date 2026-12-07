//! Textos del usuario al pie de la barra lateral (sin GTK).
use am_api::UserProfile;

/// Nombre de reserva cuando Apple no ofrece perfil.
pub const FALLBACK_NAME: &str = "Apple Music";

/// Lo que se pinta: título, «@handle» opcional y el texto del que `adw::Avatar` saca las iniciales.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FooterText {
    pub title: String,
    pub subtitle: Option<String>,
}

/// Textos del pie: sin perfil, «Apple Music» sin subtítulo (el avatar mostrará «AM»).
pub fn footer_text(profile: Option<&UserProfile>) -> FooterText {
    match profile {
        Some(p) if !p.name.trim().is_empty() => FooterText {
            title: p.name.trim().to_string(),
            subtitle: p
                .handle
                .as_deref()
                .map(|h| h.trim().trim_start_matches('@'))
                .filter(|h| !h.is_empty())
                .map(|h| format!("@{h}")),
        },
        _ => FooterText { title: FALLBACK_NAME.into(), subtitle: None },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(name: &str, handle: Option<&str>) -> UserProfile {
        UserProfile { name: name.into(), handle: handle.map(Into::into), artwork: None }
    }

    #[test]
    fn profile_shows_name_and_at_handle() {
        let t = footer_text(Some(&p("Ana M", Some("ana.m"))));
        assert_eq!(t, FooterText { title: "Ana M".into(), subtitle: Some("@ana.m".into()) });
    }

    #[test]
    fn handle_is_not_double_prefixed_and_blank_is_dropped() {
        assert_eq!(footer_text(Some(&p("Ana", Some("@ana")))).subtitle.as_deref(), Some("@ana"));
        assert_eq!(footer_text(Some(&p("Ana", Some("  ")))).subtitle, None);
        assert_eq!(footer_text(Some(&p("Ana", None))).subtitle, None);
    }

    #[test]
    fn no_profile_or_blank_name_falls_back_to_apple_music() {
        let fb = FooterText { title: "Apple Music".into(), subtitle: None };
        assert_eq!(footer_text(None), fb);
        assert_eq!(footer_text(Some(&p("  ", Some("x")))), fb);
    }
}
