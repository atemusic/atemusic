//! Inicio de sesión por navegador (`LoginFlow`). Nunca bloquea el hilo de GTK ni imprime tokens.
use std::sync::Arc;
use std::time::Duration;

use crate::user_error;
use am_auth::login::{open_in_browser, LoginFlow, LoginTexts};
use crate::tr::tr;
use am_auth::{DeveloperTokenProvider, UserTokenStore, WebTokenProvider};

pub enum LoginMsg {
    /// Enlace de login (visible y copiable por si el navegador no se abre).
    Url(String),
    /// Token obtenido y guardado en el almacén.
    Token(String),
    Error(String),
}

impl std::fmt::Debug for LoginMsg {
    /// Nunca se imprime el token.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LoginMsg::Url(_) => f.write_str("Url(..)"),
            LoginMsg::Token(_) => f.write_str("Token(..)"),
            LoginMsg::Error(e) => write!(f, "Error({e:?})"),
        }
    }
}

const LOGIN_TIMEOUT: Duration = Duration::from_secs(300);

/// Lanza el flujo en un hilo; informa por `tx` (envío bloqueante: el hilo no es el de GTK).
pub fn spawn_browser_login(store: Arc<dyn UserTokenStore>, tx: async_channel::Sender<LoginMsg>) {
    let spawned = std::thread::Builder::new().name("atemusic-login".into()).spawn({
        let tx = tx.clone();
        move || {
            let res = run(&store, &tx);
            if let Err(e) = res {
                let _ = tx.send_blocking(LoginMsg::Error(e));
            }
        }
    });
    if let Err(e) = spawned {
        let _ = tx.try_send(LoginMsg::Error(user_error::with_detail("login-start-failed", &e)));
    }
}

fn run(store: &Arc<dyn UserTokenStore>, tx: &async_channel::Sender<LoginMsg>) -> Result<(), String> {
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| user_error::with_detail("login-start-failed", &e))?;
    let provider = WebTokenProvider::new(am_api::http_client());
    let dev = rt.block_on(provider.token()).map_err(|e| user_error::with_detail("login-token-failed", &e))?;
    let flow = LoginFlow::start(&dev.jwt, LOGIN_TIMEOUT, &login_texts()).map_err(|e| user_error::login(&e))?;
    let url = flow.url();
    let _ = tx.send_blocking(LoginMsg::Url(url.clone()));
    // Si el navegador no se abre, el enlace sigue visible en el diálogo.
    let _ = open_in_browser(&url);
    let token = flow.wait().map_err(|e| user_error::login(&e))?;
    save(store.as_ref(), &token)?;
    let _ = tx.send_blocking(LoginMsg::Token(token));
    Ok(())
}

/// Textos de la página del navegador en el idioma activo.
fn login_texts() -> LoginTexts {
    LoginTexts {
        lang: i18n::current().code().into(),
        title: tr("login-page-title"),
        connecting: tr("login-page-connecting"),
        button: tr("login-page-button"),
        failed: tr("login-page-failed"),
        paste_hint: tr("login-page-paste-hint"),
        timeout: tr("login-page-timeout"),
        no_token: tr("login-page-no-token"),
        done: tr("login-page-done"),
    }
}

/// Guarda el token (síncrono: llamar fuera del hilo de GTK).
pub fn save(store: &dyn UserTokenStore, token: &str) -> Result<(), String> {
    store.save(token).map_err(|e| user_error::with_detail("login-save-failed", &e))
}

/// Guarda un token pegado en un hilo aparte y avisa por `tx`.
pub fn spawn_save(store: Arc<dyn UserTokenStore>, token: String, tx: async_channel::Sender<LoginMsg>) {
    let t2 = tx.clone();
    let r = std::thread::Builder::new().name("atemusic-save".into()).spawn(move || {
        let msg = match save(store.as_ref(), &token) {
            Ok(()) => LoginMsg::Token(token),
            Err(e) => LoginMsg::Error(e),
        };
        let _ = tx.send_blocking(msg);
    });
    if let Err(e) = r {
        let _ = t2.try_send(LoginMsg::Error(user_error::with_detail("login-start-failed", &e)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_does_not_print_token() {
        let s = format!("{:?} {:?}", LoginMsg::Token("sekreto".into()), LoginMsg::Url("http://x/sekreto".into()));
        assert!(!s.contains("sekreto"), "{s}");
    }
}
