//! Perfil del usuario (nombre, handle y avatar) para el pie de la barra lateral.
//! Verificado con la cuenta real: `GET {amp}/me/social/profile` → `data[0].attributes`.
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::client::AppleMusicClient;
use crate::error::ApiError;
use crate::models::Artwork;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UserProfile {
    pub name: String,
    pub handle: Option<String>,
    pub artwork: Option<Artwork>,
}

fn parse_artwork(a: &Value) -> Option<Artwork> {
    Some(Artwork {
        url: a.get("url")?.as_str()?.to_string(),
        width: a.get("width").and_then(Value::as_u64).unwrap_or(0) as u32,
        height: a.get("height").and_then(Value::as_u64).unwrap_or(0) as u32,
    })
}

/// Perfil de `{data:[{attributes:{name, handle, artwork}}]}`; `None` sin datos o sin nombre.
pub fn parse_social_profile(page: &Value) -> Option<UserProfile> {
    let attrs = page.pointer("/data/0/attributes")?;
    let name = attrs.get("name").and_then(Value::as_str)?.trim();
    if name.is_empty() {
        return None;
    }
    let handle = attrs.get("handle").and_then(Value::as_str).map(str::trim).filter(|h| !h.is_empty()).map(String::from);
    Some(UserProfile { name: name.to_string(), handle, artwork: attrs.get("artwork").and_then(parse_artwork) })
}

impl AppleMusicClient {
    /// `GET {amp}/me/social/profile`. Sin perfil (404 o sin datos): `None`. Si el perfil no trae
    /// carátula, se intenta `avatarArtwork` de `/me/account` (un fallo ahí se ignora).
    pub async fn social_profile(&self) -> Result<Option<UserProfile>, ApiError> {
        let url = format!("{}/me/social/profile", self.amp_base());
        let Some(page) = self.get_json_optional(&url).await? else { return Ok(None) };
        let Some(mut profile) = parse_social_profile(&page) else { return Ok(None) };
        if profile.artwork.is_none() {
            let url = format!("{}/me/account", self.amp_base());
            if let Ok(Some(acc)) = self.get_json_optional(&url).await {
                profile.artwork = acc.pointer("/data/0/attributes/avatarArtwork").and_then(parse_artwork);
            }
        }
        Ok(Some(profile))
    }
}
