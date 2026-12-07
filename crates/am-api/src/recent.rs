//! «Recently Added» y «Recently Played». **Provisional**: endpoints y formas de la documentación
//! pública de Apple Music API, pendientes de verificar con la cuenta real
//! (`atemusic-spike recent added|played`).
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::client::AppleMusicClient;
use crate::error::ApiError;
use crate::models::{parse_album, parse_playlist, Album, Artwork, Playlist};
use crate::stations::{parse_station, Station};

/// Páginas máximas que se siguen (los recientes son una lista corta; evita recorrer la biblioteca).
const MAX_RECENT_PAGES: usize = 4;

/// Elemento de una lista de recientes. Canciones y demás tipos se descartan; de las estaciones
/// solo se descartan las radios en directo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum RecentItem {
    Album(Album),
    Playlist(Playlist),
    Station(Station),
}

impl RecentItem {
    pub fn id(&self) -> &str {
        match self {
            RecentItem::Album(a) => &a.id,
            RecentItem::Playlist(p) => &p.id,
            RecentItem::Station(s) => &s.id,
        }
    }

    pub fn artwork(&self) -> Option<&Artwork> {
        match self {
            RecentItem::Album(a) => a.artwork.as_ref(),
            RecentItem::Playlist(p) => p.artwork.as_ref(),
            RecentItem::Station(s) => s.artwork.as_ref(),
        }
    }
}

/// Convierte un elemento de `data[]` según su `type` (`albums`, `library-albums`, `playlists`,
/// `library-playlists`, `stations`); el resto da `None`. Las stations en directo se descartan.
pub(crate) fn parse_recent_item(v: &Value) -> Option<RecentItem> {
    match v.get("type").and_then(Value::as_str)? {
        "albums" | "library-albums" => Some(RecentItem::Album(parse_album(v))),
        "playlists" | "library-playlists" => Some(RecentItem::Playlist(parse_playlist(v))),
        "stations" => parse_station(v).filter(|s| !s.is_live).map(RecentItem::Station),
        _ => None,
    }
}

/// Elementos útiles de una página `{data:[…]}`.
pub(crate) fn parse_recent_page(page: &Value) -> Vec<RecentItem> {
    page.get("data")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(parse_recent_item).collect())
        .unwrap_or_default()
}

impl AppleMusicClient {
    /// `GET /me/library/recently-added`: álbumes y playlists añadidos a la biblioteca.
    pub async fn recently_added(&self) -> Result<Vec<RecentItem>, ApiError> {
        self.recent_pages("/me/library/recently-added?limit=25").await
    }

    /// `GET /me/recent/played`: álbumes, playlists y stations (no en directo) reproducidos.
    pub async fn recently_played(&self) -> Result<Vec<RecentItem>, ApiError> {
        self.recent_pages("/me/recent/played").await
    }

    /// GET crudo sobre la API (ruta relativa a la base, con query) para el spike de endpoints.
    /// Con `ATEMUSIC_DEBUG_API=1` el estado y el cuerpo se trazan ya redactados.
    pub async fn probe_get(&self, path: &str) -> Result<Value, ApiError> {
        self.get_json(self.api_url(path)?.as_str()).await
    }

    async fn recent_pages(&self, first: &str) -> Result<Vec<RecentItem>, ApiError> {
        let first = self.api_url(first)?.to_string();
        self.paginate_url_max(first, MAX_RECENT_PAGES, parse_recent_page).await
    }
}
