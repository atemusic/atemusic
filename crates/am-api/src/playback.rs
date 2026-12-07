use serde_json::Value;

use crate::error::ApiError;

pub const FLAVOR: &str = "28:ctrp256";

#[derive(Debug, Clone)]
pub struct PlaybackInfo {
    pub hls_url: String,
    pub cert_url: Option<String>,
    pub duration_ms: Option<u64>,
}

pub fn parse_web_playback(json: &str) -> Result<PlaybackInfo, ApiError> {
    let v: Value = serde_json::from_str(json).map_err(|e| ApiError::Parse(e.to_string()))?;
    if let Some(ft) = v.get("failureType").and_then(Value::as_str) {
        let msg = v.get("customerMessage").and_then(Value::as_str).unwrap_or("");
        return Err(match ft {
            "2002" => ApiError::UserTokenInvalid,
            _ => ApiError::Parse(format!("Apple rejected the request (failureType {ft}): {msg}")),
        });
    }
    let song = v
        .pointer("/songList/0")
        .ok_or_else(|| ApiError::Parse("missing songList[0]".into()))?;
    let assets = song
        .get("assets")
        .and_then(Value::as_array)
        .ok_or_else(|| ApiError::Parse("missing songList[0].assets".into()))?;
    let chosen = assets
        .iter()
        .find(|a| a.get("flavor").and_then(Value::as_str) == Some(FLAVOR));
    let hls_url = chosen.and_then(|a| a.get("URL").and_then(Value::as_str));
    let Some(hls_url) = hls_url else {
        let available = assets
            .iter()
            .filter_map(|a| a.get("flavor").and_then(Value::as_str).map(String::from))
            .collect();
        return Err(ApiError::FlavorUnavailable { available });
    };
    // `widevine-cert-url` es el service certificate de Widevine; `hls-key-cert-url` es de FairPlay.
    let cert_url = song
        .get("widevine-cert-url")
        .and_then(Value::as_str)
        .map(String::from);
    // La duración real está en el metadata del asset elegido (no en songList[0]).
    let duration_ms = chosen
        .and_then(|a| a.pointer("/metadata/duration"))
        .and_then(Value::as_u64);
    Ok(PlaybackInfo { hls_url: hls_url.into(), cert_url, duration_ms })
}

#[cfg(test)]
mod failure_tests {
    use super::*;

    #[test]
    fn session_ended_maps_to_user_token_invalid() {
        let j = r#"{"failureType":"2002","customerMessage":"Your session has ended. Sign in again."}"#;
        assert!(matches!(parse_web_playback(j), Err(ApiError::UserTokenInvalid)));
    }

    #[test]
    fn other_failure_type_reports_message() {
        let j = r#"{"failureType":"9999","customerMessage":"boom"}"#;
        let e = parse_web_playback(j).unwrap_err().to_string();
        assert!(e.contains("9999") && e.contains("boom"), "{e}");
    }
}
