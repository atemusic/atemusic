//! View-model de las páginas de detalle (álbum, playlist, artista).
use am_api::{Album, ApiError, Artist, Artwork, LibraryAdd, LibraryPlaylist, Playlist, Song};
use player::engine::Command;

use crate::tr::{tr, tr_args, Arg};

use super::library::{play_all, play_id, LoadVm};

/// Qué se abre. Es lo que usan la búsqueda y la barra lateral para llegar al detalle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DetailRef {
    Album(String),
    /// Playlist del catálogo (`pl.…`) o propia (`p.…`): se distingue por el prefijo.
    Playlist(String),
    Artist(String),
}

impl DetailRef {
    /// Ids de navegación: `album:<id>`, `playlist:<id>`, `artist:<id>`.
    pub fn parse(route: &str) -> Option<DetailRef> {
        let (kind, id) = route.split_once(':')?;
        if id.is_empty() {
            return None;
        }
        match kind {
            "album" => Some(DetailRef::Album(id.into())),
            "playlist" => Some(DetailRef::Playlist(id.into())),
            "artist" => Some(DetailRef::Artist(id.into())),
            _ => None,
        }
    }

    pub fn route(&self) -> String {
        match self {
            DetailRef::Album(id) => format!("album:{id}"),
            DetailRef::Playlist(id) => format!("playlist:{id}"),
            DetailRef::Artist(id) => format!("artist:{id}"),
        }
    }
}

/// Las playlists propias de la biblioteca tienen ids `p.…`.
pub fn is_library_playlist(id: &str) -> bool {
    id.starts_with("p.")
}

/// Cuerpo de un detalle: canciones (álbum, playlist) o álbumes (artista).
#[derive(Debug, Clone, PartialEq)]
pub enum DetailBody {
    Songs(Vec<Song>),
    Albums(Vec<Album>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct DetailData {
    pub title: String,
    pub subtitle: String,
    pub artwork: Option<Artwork>,
    /// Qué añade «Añadir a la biblioteca»; `None` si no aplica (playlist propia, artista).
    pub library_add: Option<LibraryAdd>,
    pub body: DetailBody,
}

pub type DetailVm = LoadVm<DetailData>;

impl DetailData {
    pub fn songs(&self) -> &[Song] {
        match &self.body {
            DetailBody::Songs(s) => s,
            DetailBody::Albums(_) => &[],
        }
    }

    /// Ids (reproducibles) para «Añadir a playlist…».
    pub fn song_ids(&self) -> Vec<String> {
        self.songs().iter().filter(|s| s.playable).map(|s| play_id(s).to_owned()).collect()
    }

    /// Comando de «Reproducir».
    pub fn play_command(&self) -> Option<Command> {
        play_all(self.songs())
    }

    pub fn can_play(&self) -> bool {
        self.songs().iter().any(|s| s.playable)
    }
}

impl From<(Album, Vec<Song>)> for DetailData {
    fn from((a, songs): (Album, Vec<Song>)) -> Self {
        let n = if a.track_count > 0 { a.track_count as usize } else { songs.len() };
        // Un álbum de la biblioteca (`l.…`) solo se puede añadir por su id de catálogo; sin él,
        // ya está en la biblioteca y no hay nada que añadir.
        let add_id = match &a.catalog_id {
            Some(c) => Some(c.clone()),
            None if a.id.starts_with("l.") => None,
            None => Some(a.id.clone()),
        };
        DetailData {
            subtitle: format!("{} · {}", a.artist_name, tr_args("detail-songs", &[("count", Arg::Num(n as i64))])),
            title: a.name,
            artwork: a.artwork,
            library_add: add_id.map(|id| LibraryAdd { albums: vec![id], ..Default::default() }),
            body: DetailBody::Songs(songs),
        }
    }
}

impl From<(Playlist, Vec<Song>)> for DetailData {
    fn from((p, songs): (Playlist, Vec<Song>)) -> Self {
        DetailData {
            subtitle: p.curator_name.or(p.description).unwrap_or_default(),
            title: p.name,
            artwork: p.artwork,
            library_add: Some(LibraryAdd { playlists: vec![p.id], ..Default::default() }),
            body: DetailBody::Songs(songs),
        }
    }
}

impl From<(LibraryPlaylist, Vec<Song>)> for DetailData {
    fn from((p, songs): (LibraryPlaylist, Vec<Song>)) -> Self {
        DetailData {
            subtitle: tr_args("detail-songs", &[("count", Arg::Num(songs.len() as i64))]),
            title: p.name,
            artwork: p.artwork,
            library_add: None,
            body: DetailBody::Songs(songs),
        }
    }
}

impl From<(Artist, Vec<Album>)> for DetailData {
    fn from((a, albums): (Artist, Vec<Album>)) -> Self {
        DetailData {
            subtitle: tr_args("detail-albums", &[("count", Arg::Num(albums.len() as i64))]),
            title: a.name,
            artwork: a.artwork,
            library_add: None,
            body: DetailBody::Albums(albums),
        }
    }
}

/// Texto del toast de «Añadir a la biblioteca».
pub fn add_to_library_message(result: &Result<(), ApiError>) -> String {
    match result {
        Ok(()) => tr("detail-added-to-library"),
        Err(ApiError::UserTokenInvalid) => tr("error-session-expired"),
        Err(e) => tr_args("detail-add-failed", &[("detail", Arg::Str(&crate::user_error::api(e)))]),
    }
}
