//! Modelos tipados de la Apple Music API. Parseo tolerante: lo que falta toma un valor por defecto.
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Artwork {
    pub url: String,
    pub width: u32,
    pub height: u32,
}

impl Artwork {
    /// Sustituye `{w}` y `{h}` por `px`.
    pub fn url_for(&self, px: u32) -> String {
        let px = px.to_string();
        self.url.replace("{w}", &px).replace("{h}", &px)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Song {
    pub id: String,
    pub name: String,
    pub artist_name: String,
    pub album_name: String,
    pub duration_ms: u64,
    pub track_number: Option<u32>,
    pub artwork: Option<Artwork>,
    /// `true` si la canción trae `playParams`.
    pub playable: bool,
    /// `playParams.catalogId`: id de catálogo de una canción de la biblioteca (`i.…`).
    /// Es lo que se reproduce; si falta, se usa `id`.
    pub catalog_id: Option<String>,
    /// Id de catálogo del primer artista (`relationships/artists`, con `include=artists`).
    #[serde(default)]
    pub artist_id: Option<String>,
    /// Id de catálogo del álbum (`relationships/albums`, con `include=albums`).
    #[serde(default)]
    pub album_id: Option<String>,
}

/// Playlist de la biblioteca del usuario (`p.…`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LibraryPlaylist {
    pub id: String,
    pub name: String,
    pub can_edit: bool,
    pub artwork: Option<Artwork>,
    pub catalog_id: Option<String>,
}

/// Ids a añadir a la biblioteca, por tipo.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LibraryAdd {
    pub songs: Vec<String>,
    pub albums: Vec<String>,
    pub playlists: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Album {
    pub id: String,
    pub name: String,
    pub artist_name: String,
    pub track_count: u32,
    pub artwork: Option<Artwork>,
    pub release_date: Option<String>,
    /// `playParams.catalogId`: id de catálogo de un álbum de la biblioteca (`l.…`).
    #[serde(default)]
    pub catalog_id: Option<String>,
    /// Id de catálogo del primer artista (`relationships/artists`, con `include=artists`).
    #[serde(default)]
    pub artist_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Artist {
    pub id: String,
    pub name: String,
    pub artwork: Option<Artwork>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Playlist {
    pub id: String,
    pub name: String,
    pub curator_name: Option<String>,
    pub description: Option<String>,
    pub artwork: Option<Artwork>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SearchResults {
    pub songs: Vec<Song>,
    pub albums: Vec<Album>,
    pub artists: Vec<Artist>,
    pub playlists: Vec<Playlist>,
}

fn s(v: &Value, ptr: &str) -> String {
    v.pointer(ptr).and_then(Value::as_str).unwrap_or_default().to_string()
}
fn opt_s(v: &Value, ptr: &str) -> Option<String> {
    v.pointer(ptr).and_then(Value::as_str).map(String::from)
}
fn num(v: &Value, ptr: &str) -> Option<u64> {
    v.pointer(ptr).and_then(Value::as_u64)
}

pub(crate) fn artwork(v: &Value) -> Option<Artwork> {
    let a = v.pointer("/attributes/artwork")?;
    Some(Artwork {
        url: a.get("url")?.as_str()?.to_string(),
        width: num(a, "/width").unwrap_or(0) as u32,
        height: num(a, "/height").unwrap_or(0) as u32,
    })
}

pub(crate) fn parse_song(v: &Value) -> Song {
    Song {
        id: s(v, "/id"),
        name: s(v, "/attributes/name"),
        artist_name: s(v, "/attributes/artistName"),
        album_name: s(v, "/attributes/albumName"),
        duration_ms: num(v, "/attributes/durationInMillis").unwrap_or(0),
        track_number: num(v, "/attributes/trackNumber").map(|n| n as u32),
        artwork: artwork(v),
        playable: v.pointer("/attributes/playParams").is_some_and(|p| !p.is_null()),
        catalog_id: opt_s(v, "/attributes/playParams/catalogId"),
        artist_id: opt_s(v, "/relationships/artists/data/0/id"),
        album_id: opt_s(v, "/relationships/albums/data/0/id"),
    }
}

pub(crate) fn parse_album(v: &Value) -> Album {
    Album {
        id: s(v, "/id"),
        name: s(v, "/attributes/name"),
        artist_name: s(v, "/attributes/artistName"),
        track_count: num(v, "/attributes/trackCount").unwrap_or(0) as u32,
        artwork: artwork(v),
        release_date: opt_s(v, "/attributes/releaseDate"),
        catalog_id: opt_s(v, "/attributes/playParams/catalogId"),
        artist_id: opt_s(v, "/relationships/artists/data/0/id"),
    }
}

pub(crate) fn parse_artist(v: &Value) -> Artist {
    Artist { id: s(v, "/id"), name: s(v, "/attributes/name"), artwork: artwork(v) }
}

pub(crate) fn parse_playlist(v: &Value) -> Playlist {
    Playlist {
        id: s(v, "/id"),
        name: s(v, "/attributes/name"),
        curator_name: opt_s(v, "/attributes/curatorName"),
        // En la API pública es `{standard, short}`; en la biblioteca puede ser un texto.
        description: opt_s(v, "/attributes/description/standard")
            .or_else(|| opt_s(v, "/attributes/description")),
        artwork: artwork(v),
    }
}

/// Elementos de `data[]` de un nodo (`{data:[…]}`), parseados con `f`.
pub(crate) fn data_items<T>(node: Option<&Value>, f: impl Fn(&Value) -> T) -> Vec<T> {
    node.and_then(|n| n.get("data"))
        .and_then(Value::as_array)
        .map(|a| a.iter().map(f).collect())
        .unwrap_or_default()
}

pub(crate) fn parse_search(v: &Value) -> SearchResults {
    let r = v.get("results");
    SearchResults {
        songs: data_items(r.and_then(|r| r.get("songs")), parse_song),
        albums: data_items(r.and_then(|r| r.get("albums")), parse_album),
        artists: data_items(r.and_then(|r| r.get("artists")), parse_artist),
        playlists: data_items(r.and_then(|r| r.get("playlists")), parse_playlist),
    }
}

pub(crate) fn parse_library_playlist(v: &Value) -> LibraryPlaylist {
    LibraryPlaylist {
        id: s(v, "/id"),
        name: s(v, "/attributes/name"),
        can_edit: v.pointer("/attributes/canEdit").and_then(Value::as_bool).unwrap_or(false),
        artwork: artwork(v),
        catalog_id: opt_s(v, "/attributes/playParams/globalId"),
    }
}
