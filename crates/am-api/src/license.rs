use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};

use crate::error::ApiError;

#[derive(Debug, Clone)]
pub struct LicenseRequest {
    pub challenge: Vec<u8>,
    pub key_uri: String,
    pub adam_id: String,
}

pub fn license_body(req: &LicenseRequest) -> Value {
    json!({
        "challenge": STANDARD.encode(&req.challenge),
        "key-system": "com.widevine.alpha",
        "uri": req.key_uri,
        "adamId": req.adam_id,
        "isLibrary": false,
        "user-initiated": true,
    })
}

pub fn parse_license(json: &str) -> Result<Vec<u8>, ApiError> {
    let v: Value = serde_json::from_str(json).map_err(|e| ApiError::Parse(e.to_string()))?;
    let status = v.get("status").and_then(Value::as_i64).unwrap_or(0);
    if status != 0 {
        return Err(ApiError::LicenseDenied(status));
    }
    let lic = v
        .get("license")
        .and_then(Value::as_str)
        .ok_or_else(|| ApiError::Parse("missing license".into()))?;
    STANDARD.decode(lic).map_err(|e| ApiError::Parse(e.to_string()))
}

/// Extrae el service certificate: JSON `{"certificate":"<b64>"}` o bytes binarios tal cual.
pub fn parse_certificate(raw: &[u8]) -> Result<Vec<u8>, ApiError> {
    if raw.first() == Some(&b'{') {
        let v: Value = serde_json::from_slice(raw).map_err(|e| ApiError::Parse(e.to_string()))?;
        let b64 = v
            .get("certificate")
            .and_then(Value::as_str)
            .ok_or_else(|| ApiError::Parse("missing certificate".into()))?;
        return STANDARD.decode(b64).map_err(|e| ApiError::Parse(e.to_string()));
    }
    Ok(raw.to_vec())
}

#[cfg(test)]
mod cert_tests {
    use super::*;

    #[test]
    fn certificate_json_and_binary() {
        assert_eq!(parse_certificate(br#"{"status":0,"certificate":"AQID"}"#).unwrap(), vec![1, 2, 3]);
        assert_eq!(parse_certificate(&[8, 3, 4]).unwrap(), vec![8, 3, 4]);
        assert!(parse_certificate(br#"{"status":1}"#).is_err());
    }
}
