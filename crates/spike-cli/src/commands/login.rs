//! `login` y `logout`.
use std::sync::Arc;
use std::time::Duration;

use am_auth::login::{open_in_browser, parse_pasted_token, LoginFlow};
use am_auth::{redact, DeveloperTokenProvider, UserTokenStore, WebTokenProvider};

use super::{build_http, Res};

const LOGIN_TIMEOUT: Duration = Duration::from_secs(5 * 60);

pub fn login(store: &dyn UserTokenStore, paste: bool) -> Res<()> {
    let token = if paste { read_pasted()? } else { browser_login()? };
    store.save(&token)?;
    println!("Sesión guardada (token {}).", redact(&token));
    Ok(())
}

fn read_pasted() -> Res<String> {
    eprintln!("Pega el valor de la cookie media-user-token (no se mostrará) y pulsa Intro:");
    let line = rpassword::read_password()?;
    parse_pasted_token(&line).ok_or_else(|| "no se recibió ningún token".into())
}

fn browser_login() -> Res<String> {
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    let dev = rt.block_on(async {
        let provider: Arc<dyn DeveloperTokenProvider> = Arc::new(WebTokenProvider::new(build_http()?));
        provider.token().await.map_err(|e| Box::new(e) as Box<dyn std::error::Error>)
    })?;
    drop(rt);
    let flow = LoginFlow::start(&dev.jwt, LOGIN_TIMEOUT, &Default::default())?;
    let url = flow.url();
    println!("Abriendo el navegador. Si no se abre, visita:\n  {url}");
    if let Err(e) = open_in_browser(&url) {
        eprintln!("aviso: {e}");
    }
    println!("Esperando el inicio de sesión (máx. 5 min)...");
    Ok(flow.wait()?)
}

pub fn logout(store: &dyn UserTokenStore) -> Res<()> {
    store.clear()?;
    println!("Sesión cerrada.");
    Ok(())
}
