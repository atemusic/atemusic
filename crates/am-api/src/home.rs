//! Home: recomendaciones personales (`/me/recommendations`).
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::client::AppleMusicClient;
use crate::error::ApiError;
use crate::recent::{parse_recent_item, RecentItem};

/// Título de reserva cuando la recomendación no trae ninguno.
pub const FALLBACK_TITLE: &str = "Para ti";

/// Sección horizontal de la Home.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HomeSection {
    pub title: String,
    pub items: Vec<RecentItem>,
}

/// Título de una `personal-recommendation`: `attributes.title` como objeto
/// (`stringForDisplay`) o como cadena; `None` si falta o está vacío.
pub fn recommendation_title(rec: &Value) -> Option<String> {
    let t = rec.pointer("/attributes/title")?;
    let text = t.as_str().or_else(|| t.get("stringForDisplay").and_then(Value::as_str))?.trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// Secciones de una página `{data:[…]}`: sin título → «Para ti»; sin elementos útiles → descartada.
pub fn parse_recommendations(page: &Value) -> Vec<HomeSection> {
    let recs = page.get("data").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    recs.iter()
        .filter_map(|rec| {
            let items: Vec<RecentItem> = rec
                .pointer("/relationships/contents/data")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(parse_recent_item).collect())
                .unwrap_or_default();
            (!items.is_empty())
                .then(|| HomeSection { title: recommendation_title(rec).unwrap_or_else(|| FALLBACK_TITLE.into()), items })
        })
        .collect()
}

impl AppleMusicClient {
    /// `GET {amp}/me/recommendations`: recomendaciones personales de la Home.
    pub async fn recommendations(&self) -> Result<Vec<HomeSection>, ApiError> {
        let url = format!("{}/me/recommendations", self.amp_base());
        Ok(parse_recommendations(&self.get_json(&url).await?))
    }
}
