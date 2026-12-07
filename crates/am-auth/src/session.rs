use std::fmt;

use crate::{AuthError, StoreError, UserTokenStore};

/// Sesión del usuario. En la Fase 0 el Media-User-Token viene de `ATEMUSIC_MEDIA_USER_TOKEN`.
#[derive(Clone)]
pub struct UserSession {
    pub media_user_token: String,
}

impl UserSession {
    pub fn from_env() -> Result<UserSession, AuthError> {
        match std::env::var("ATEMUSIC_MEDIA_USER_TOKEN") {
            Ok(v) if !v.is_empty() => Ok(UserSession {
                media_user_token: v,
            }),
            _ => Err(AuthError::MissingEnv("ATEMUSIC_MEDIA_USER_TOKEN")),
        }
    }
}

/// De dónde salió el token de usuario.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenSource {
    Env,
    Store,
}

/// Prioridad: variable `ATEMUSIC_MEDIA_USER_TOKEN` → store → ninguno.
/// Si el store no está disponible se avisa por stderr (sin el token) y se devuelve `None`.
pub fn resolve_user_session(
    store: &dyn UserTokenStore,
) -> Result<Option<(UserSession, TokenSource)>, AuthError> {
    if let Ok(s) = UserSession::from_env() {
        return Ok(Some((s, TokenSource::Env)));
    }
    match store.load() {
        Ok(Some(t)) if !t.is_empty() => Ok(Some((
            UserSession {
                media_user_token: t,
            },
            TokenSource::Store,
        ))),
        Ok(_) => Ok(None),
        Err(StoreError::Unavailable(why)) => {
            eprintln!("aviso: keyring no disponible ({why}); haz login o usa ATEMUSIC_MEDIA_USER_TOKEN");
            Ok(None)
        }
        Err(StoreError::Other(why)) => {
            eprintln!("aviso: error leyendo el keyring ({why})");
            Ok(None)
        }
    }
}

// Debug nunca muestra el token completo.
impl fmt::Debug for UserSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UserSession")
            .field("media_user_token", &crate::redact(&self.media_user_token))
            .finish()
    }
}
