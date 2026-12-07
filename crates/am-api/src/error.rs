use thiserror::Error;

#[derive(Debug, Error)]
pub enum ApiError {
    #[error("HTTP error: {0}")]
    Http(String),
    #[error("user token invalid or expired")]
    UserTokenInvalid,
    #[error("playlist is not editable")]
    NotEditable,
    #[error("Apple does not allow this operation")]
    NotSupported,
    #[error("too many requests (429)")]
    RateLimited,
    #[error("flavor 28:ctrp256 not available; flavors received: {available:?}")]
    FlavorUnavailable { available: Vec<String> },
    #[error("license denied (status {0})")]
    LicenseDenied(i64),
    #[error("host not allowed for sending Apple credentials: {0}")]
    ForeignHost(String),
    #[error("invalid response: {0}")]
    Parse(String),
    #[error(transparent)]
    Auth(#[from] am_auth::AuthError),
}

/// 401/403 → token de usuario inválido; 429 → rate limit.
pub fn map_status(status: u16) -> Option<ApiError> {
    match status {
        401 | 403 => Some(ApiError::UserTokenInvalid),
        429 => Some(ApiError::RateLimited),
        _ => None,
    }
}
