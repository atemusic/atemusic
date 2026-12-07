//! Comandos de sesión, búsqueda y biblioteca, y ayudas comunes de sesión.
use std::error::Error;
use std::sync::Arc;
use std::time::Duration;

use am_api::AppleMusicClient;
use am_auth::{resolve_user_session, KeyringStore, MemoryStore, UserSession, UserTokenStore, WebTokenProvider};

pub mod browse;
pub mod home_probe;
pub mod login;
pub mod profile_probe;
pub mod recent;

pub type Res<T> = Result<T, Box<dyn Error>>;

pub const NO_SESSION: &str = "No hay sesión: ejecuta `atemusic-spike login`";

/// Keyring del escritorio, o memoria (vacía) con `--no-keyring`.
pub fn make_store(no_keyring: bool) -> Box<dyn UserTokenStore> {
    if no_keyring {
        Box::new(MemoryStore::default())
    } else {
        Box::new(KeyringStore::new())
    }
}

/// Token de usuario (variable de entorno → keyring). Sin sesión: mensaje y salida con código 2.
pub fn require_session(store: &dyn UserTokenStore) -> UserSession {
    match resolve_user_session(store) {
        Ok(Some((session, _))) => session,
        Ok(None) => {
            eprintln!("{NO_SESSION}");
            std::process::exit(2);
        }
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(1);
        }
    }
}

pub fn build_http() -> Res<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (X11; Linux x86_64)")
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .build()?)
}

pub fn build_client(session: UserSession) -> Res<AppleMusicClient> {
    let http = build_http()?;
    let tokens = Arc::new(WebTokenProvider::new(http.clone()));
    Ok(AppleMusicClient::new(http, tokens, session))
}
