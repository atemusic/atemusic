use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use regex::Regex;

use crate::AuthError;

/// Primer JWT que aparezca en el texto. La cabecera real empieza por `eyJ`
/// (`{"typ":"JWT",…}` → `eyJ0eXAi…`), no siempre por `eyJh` (`{"alg":…}`).
pub fn extract_jwt(js: &str) -> Option<String> {
    let re = Regex::new(r"eyJ[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+").ok()?;
    re.find(js).map(|m| m.as_str().to_string())
}

/// Lee el campo `exp` (Unix, segundos) del payload de un JWT.
pub fn jwt_exp(jwt: &str) -> Result<i64, AuthError> {
    let mut parts = jwt.split('.');
    let _header = parts.next().ok_or(AuthError::BadJwt)?;
    let payload = parts.next().ok_or(AuthError::BadJwt)?;
    if parts.next().is_none() {
        return Err(AuthError::BadJwt);
    }
    let bytes = URL_SAFE_NO_PAD
        .decode(payload)
        .map_err(|_| AuthError::BadJwt)?;
    let value: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|_| AuthError::BadJwt)?;
    value
        .get("exp")
        .and_then(serde_json::Value::as_i64)
        .ok_or(AuthError::BadJwt)
}
