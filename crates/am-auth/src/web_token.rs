use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use regex::Regex;

use crate::jwt::{extract_jwt, jwt_exp};
use crate::{AuthError, DevToken, DeveloperTokenProvider};

const BROWSE_URL: &str = "https://music.apple.com/us/browse";
const ORIGIN: &str = "https://music.apple.com";
/// Margen antes de `exp` para refrescar el token.
const REFRESH_MARGIN_S: i64 = 60;

/// Obtiene el developer token de la propia web de Apple Music (provisional, opción B).
pub struct WebTokenProvider {
    http: reqwest::Client,
    cache: Mutex<Option<DevToken>>,
}

impl WebTokenProvider {
    pub fn new(http: reqwest::Client) -> Self {
        WebTokenProvider {
            http,
            cache: Mutex::new(None),
        }
    }

    async fn fetch(&self) -> Result<DevToken, AuthError> {
        let html = self.get_text(BROWSE_URL).await?;
        let script = find_index_script(&html).ok_or(AuthError::TokenNotFound)?;
        let js = self.get_text(&format!("{ORIGIN}{script}")).await?;
        let jwt = extract_jwt(&js).ok_or(AuthError::TokenNotFound)?;
        let expires_at = jwt_exp(&jwt)?;
        Ok(DevToken { jwt, expires_at })
    }

    async fn get_text(&self, url: &str) -> Result<String, AuthError> {
        let resp = self
            .http
            .get(url)
            .send()
            .await
            .map_err(|e| AuthError::Http(e.to_string()))?;
        let resp = resp
            .error_for_status()
            .map_err(|e| AuthError::Http(e.to_string()))?;
        resp.text().await.map_err(|e| AuthError::Http(e.to_string()))
    }
}

#[async_trait]
impl DeveloperTokenProvider for WebTokenProvider {
    async fn token(&self) -> Result<DevToken, AuthError> {
        let now = now_unix();
        if let Some(t) = self.cache.lock().unwrap().as_ref() {
            if t.expires_at - REFRESH_MARGIN_S > now {
                return Ok(t.clone());
            }
        }
        let fresh = self.fetch().await?;
        *self.cache.lock().unwrap() = Some(fresh.clone());
        Ok(fresh)
    }

    async fn invalidate(&self) {
        *self.cache.lock().unwrap() = None;
    }
}

/// Ruta del script principal `/assets/index…js` referenciado en el HTML.
pub fn find_index_script(html: &str) -> Option<String> {
    let re = Regex::new(r#"src="(/assets/index[^"\s]+\.js)""#).ok()?;
    re.captures(html)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string())
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
