//! Tokens de Apple Music: developer token (detrás de un trait) y Media-User-Token.

pub mod jwt;
pub mod login;
pub mod redact;
pub mod session;
pub mod store;
pub mod web_token;

use std::fmt;

use async_trait::async_trait;
use thiserror::Error;

pub use jwt::{extract_jwt, jwt_exp};
pub use redact::redact;
pub use session::{resolve_user_session, TokenSource, UserSession};
pub use store::{KeyringStore, MemoryStore, StoreError, UserTokenStore};
pub use web_token::{find_index_script, WebTokenProvider};

/// Developer token (JWT) con su caducidad en segundos Unix.
#[derive(Clone)]
pub struct DevToken {
    pub jwt: String,
    pub expires_at: i64,
}

// Debug nunca muestra el JWT completo.
impl fmt::Debug for DevToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DevToken")
            .field("jwt", &redact(&self.jwt))
            .field("expires_at", &self.expires_at)
            .finish()
    }
}

/// Fuente del developer token. El resto de la app solo conoce este trait.
#[async_trait]
pub trait DeveloperTokenProvider: Send + Sync {
    async fn token(&self) -> Result<DevToken, AuthError>;

    /// Descarta el token en caché para que la siguiente llamada a `token` lo obtenga de nuevo.
    /// Por defecto no hace nada, para no romper implementaciones que no tienen caché.
    async fn invalidate(&self) {}
}

#[derive(Debug, Error)]
pub enum AuthError {
    #[error("HTTP error fetching the token: {0}")]
    Http(String),
    #[error("developer token not found on the Apple Music web page")]
    TokenNotFound,
    #[error("malformed JWT")]
    BadJwt,
    #[error("missing environment variable {0}")]
    MissingEnv(&'static str),
}
