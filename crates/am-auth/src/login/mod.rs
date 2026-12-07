//! Login con el navegador: servidor efímero en 127.0.0.1 que sirve una página con MusicKit JS
//! y recibe el Media-User-Token. Nunca se imprime el token.

use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use thiserror::Error;
use tiny_http::{Header, Method, Request, Response, Server};

const PAGE: &str = include_str!("page.html");
const SCRIPT: &str = include_str!("page.js");
/// CSP de la página de login (cada directiva es lo mínimo para `configure` + `authorize`):
/// - `default-src 'none'`: todo lo no listado queda bloqueado.
/// - `script-src 'self' https://js-cdn.music.apple.com`: /login.js propio y MusicKit JS; sin
///   `'unsafe-inline'` ni `'unsafe-eval'` (el JSON de configuración es `type=application/json`,
///   no se ejecuta).
/// - `worker-src blob:`: MusicKit crea Web Workers desde blobs.
/// - `connect-src 'self' https://*.apple.com https://*.mzstatic.com`: /callback propio y las APIs
///   de Apple (authorize, catálogo, configuración).
/// - `frame-src https://*.apple.com`: iframes de autorización de Apple (el popup de
///   `window.open` no está sujeto a CSP).
/// - `img-src 'self' https: data:`: imágenes de MusicKit (mzstatic) y data URIs.
/// - `style-src 'unsafe-inline'`: solo el `<style>` de la página y los estilos de los web
///   components de MusicKit; no permite ejecutar código.
/// - `base-uri 'none'`, `form-action 'none'`: sin `<base>` ni formularios.
const CSP: &str = "default-src 'none'; script-src 'self' https://js-cdn.music.apple.com; \
worker-src blob:; \
connect-src 'self' https://*.apple.com https://*.mzstatic.com; style-src 'unsafe-inline'; \
img-src 'self' https: data:; frame-src https://*.apple.com; base-uri 'none'; form-action 'none'";
const MAX_BODY: u64 = 16 * 1024;

#[derive(Debug, Error)]
pub enum LoginError {
    #[error("login timed out without receiving the token")]
    Timeout,
    #[error("login server error: {0}")]
    Server(String),
    #[error("could not open the browser: {0}")]
    Browser(String),
}

/// Textos de la página de login, ya traducidos por quien llama (`am-auth` no conoce idiomas).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoginTexts {
    /// Código de idioma del `<html lang>`.
    pub lang: String,
    pub title: String,
    pub connecting: String,
    pub button: String,
    pub failed: String,
    pub paste_hint: String,
    pub timeout: String,
    pub no_token: String,
    pub done: String,
}

impl Default for LoginTexts {
    fn default() -> Self {
        LoginTexts {
            lang: "en".into(),
            title: "atemusic: sign in".into(),
            connecting: "Connecting to Apple Music…".into(),
            button: "Sign in with Apple Music".into(),
            failed: "Couldn't sign in.".into(),
            paste_hint: "Close this tab, go back to atemusic and use the \"paste token\" option on the sign-in screen: copy the value of the media-user-token cookie from music.apple.com and paste it there.".into(),
            timeout: "Timed out".into(),
            no_token: "Apple Music returned no token.".into(),
            done: "You can close this tab now.".into(),
        }
    }
}

pub struct LoginFlow {
    port: u16,
    nonce: String,
    rx: Receiver<String>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
    deadline: Instant,
}

impl LoginFlow {
    pub fn start(dev_token: &str, timeout: Duration, texts: &LoginTexts) -> Result<LoginFlow, LoginError> {
        let nonce = random_nonce()?;
        let server = Server::http("127.0.0.1:0").map_err(|e| LoginError::Server(e.to_string()))?;
        let port = server
            .server_addr()
            .to_ip()
            .ok_or_else(|| LoginError::Server("no IP address".into()))?
            .port();
        let page = render_page(dev_token, &nonce, texts);
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let stop2 = stop.clone();
        let nonce2 = nonce.clone();
        let delivered = Arc::new(AtomicBool::new(false));
        let page = Arc::new(page);
        let handle = std::thread::spawn(move || {
            while !stop2.load(Ordering::Relaxed) {
                match server.recv_timeout(Duration::from_millis(25)) {
                    // Cada petición en su hilo: un cliente que anuncia un cuerpo y no lo envía
                    // solo bloquea su propio hilo, nunca el bucle de aceptación (ni wait/Drop).
                    Ok(Some(req)) => {
                        let (page, nonce, tx, delivered) =
                            (page.clone(), nonce2.clone(), tx.clone(), delivered.clone());
                        std::thread::spawn(move || {
                            handle_request(req, port, &page, &nonce, &tx, &delivered)
                        });
                    }
                    Ok(None) => {}
                    Err(_) => break,
                }
            }
            // `server` se suelta aquí: el puerto se cierra.
        });
        Ok(LoginFlow {
            port,
            nonce,
            rx,
            stop,
            handle: Some(handle),
            deadline: Instant::now() + timeout,
        })
    }

    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}/login?n={}", self.port, self.nonce)
    }

    /// Bloquea hasta recibir el token o hasta el timeout. En ambos casos cierra el servidor.
    pub fn wait(mut self) -> Result<String, LoginError> {
        let remaining = self.deadline.saturating_duration_since(Instant::now());
        let res = match self.rx.recv_timeout(remaining) {
            Ok(t) => Ok(t),
            Err(RecvTimeoutError::Timeout) => Err(LoginError::Timeout),
            Err(RecvTimeoutError::Disconnected) => {
                Err(LoginError::Server("the server ended unexpectedly".into()))
            }
        };
        self.shutdown();
        res
    }

    fn shutdown(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for LoginFlow {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn handle_request(
    mut req: Request,
    port: u16,
    page: &str,
    nonce: &str,
    tx: &mpsc::Sender<String>,
    delivered: &AtomicBool,
) {
    // Anti DNS-rebinding: solo se atiende `Host: 127.0.0.1:<puerto>`.
    let host_ok = req
        .headers()
        .iter()
        .find(|h| h.field.equiv("Host"))
        .is_some_and(|h| h.value.as_str() == format!("127.0.0.1:{port}"));
    if !host_ok {
        let _ = req.respond(Response::from_string("forbidden").with_status_code(403));
        return;
    }
    let url = req.url().to_string();
    let (path, query) = url.split_once('?').unwrap_or((url.as_str(), ""));
    let method = req.method().clone();
    let resp: (u16, &str, String) = match (&method, path) {
        (Method::Get, "/login") => {
            if query_nonce(query).is_some_and(|n| ct_eq(n, nonce)) {
                (200, "text/html; charset=utf-8", page.to_string())
            } else {
                (403, "text/plain", "forbidden".into())
            }
        }
        // Script estático (sin secretos) para que la CSP no necesite 'unsafe-inline'.
        (Method::Get, "/login.js") => (200, "text/javascript; charset=utf-8", SCRIPT.into()),
        (Method::Post, "/callback") => {
            let mut body = String::new();
            let _ = req.as_reader().take(MAX_BODY).read_to_string(&mut body);
            callback(&body, nonce, tx, delivered)
        }
        // Sin icono: 204 para que el navegador no registre un error de CSP/404.
        (Method::Get, "/favicon.ico") => (204, "text/plain", String::new()),
        _ => (404, "text/plain", "not found".into()),
    };
    let (status, ctype, body) = resp;
    let mut r = Response::from_string(body)
        .with_status_code(status)
        .with_header(header("Content-Type", ctype))
        .with_header(header("Cache-Control", "no-store"));
    if ctype.starts_with("text/html") {
        r = r.with_header(header("Content-Security-Policy", CSP));
    }
    let _ = req.respond(r);
}

fn callback(
    body: &str,
    nonce: &str,
    tx: &mpsc::Sender<String>,
    delivered: &AtomicBool,
) -> (u16, &'static str, String) {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(body) else {
        return (400, "text/plain", "bad request".into());
    };
    let ok_nonce = v["nonce"].as_str().is_some_and(|n| ct_eq(n, nonce));
    if !ok_nonce {
        return (403, "text/plain", "forbidden".into());
    }
    let token = v["token"].as_str().map(str::trim).unwrap_or("");
    if token.is_empty() {
        return (400, "text/plain", "empty token".into());
    }
    if delivered.swap(true, Ordering::SeqCst) {
        return (409, "text/plain", "already delivered".into());
    }
    let _ = tx.send(token.to_string());
    (200, "text/plain", "ok".into())
}

fn header(k: &str, v: &str) -> Header {
    Header::from_bytes(k.as_bytes(), v.as_bytes()).expect("cabecera válida")
}

fn query_nonce(q: &str) -> Option<&str> {
    q.split('&').find_map(|p| p.strip_prefix("n="))
}

/// Comparación en tiempo constante.
fn ct_eq(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}

/// 32 bytes aleatorios del sistema, en hex.
fn random_nonce() -> Result<String, LoginError> {
    let mut buf = [0u8; 32];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut buf))
        .map_err(|e| LoginError::Server(format!("no randomness: {e}")))?;
    Ok(buf.iter().map(|b| format!("{b:02x}")).collect())
}

/// Escapa texto para HTML (contenido y atributos).
fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

/// JSON seguro para incrustar en `<script type="application/json">`.
fn render_page(dev_token: &str, nonce: &str, t: &LoginTexts) -> String {
    let cfg = serde_json::json!({
        "developerToken": dev_token,
        "nonce": nonce,
        "texts": {
            "connecting": t.connecting, "button": t.button, "failed": t.failed,
            "pasteHint": t.paste_hint, "timeout": t.timeout, "noToken": t.no_token, "done": t.done,
        },
    })
    .to_string();
    let cfg = cfg.replace('<', "\\u003c").replace('>', "\\u003e").replace('&', "\\u0026");
    PAGE.replace("__LANG__", &html_escape(&t.lang))
        .replace("__TITLE__", &html_escape(&t.title))
        .replace("__CFG__", &cfg)
}

/// Abre la URL en el navegador del sistema.
pub fn open_in_browser(url: &str) -> Result<(), LoginError> {
    open::that(url).map_err(|e| LoginError::Browser(e.to_string()))
}

/// Acepta el valor de la cookie tal cual, `media-user-token=<valor>` o una cabecera Cookie completa.
pub fn parse_pasted_token(input: &str) -> Option<String> {
    let clean = |s: &str| {
        s.trim()
            .trim_matches(|c| c == '"' || c == '\'')
            .trim()
            .to_string()
    };
    let key = "media-user-token=";
    let value = match input.find(key) {
        Some(i) => {
            let rest = &input[i + key.len()..];
            clean(rest.split(';').next().unwrap_or(""))
        }
        None => clean(input),
    };
    (!value.is_empty()).then_some(value)
}
