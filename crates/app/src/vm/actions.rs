//! Acciones de reproducción compartidas por todas las listas (doble clic y menú contextual).
//! Puro (sin GTK): decide qué comando se envía, qué entradas tiene el menú y qué se avisa.
use am_api::{Album, LibraryAdd, Song};
use player::engine::Command;

use super::detail::is_library_playlist;
use super::library::{play_id, queue_from};
use crate::tr::{tr, tr_args, Arg};

/// Sobre qué elemento se actúa.
#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    Song(Song),
    Album { id: String, catalog_id: Option<String>, artist_id: Option<String>, artist_name: String },
    /// Playlist del catálogo (`pl.…`) o propia (`p.…`).
    Playlist { id: String },
    /// Artista del catálogo (solo ofrece «Crear emisora»).
    Artist { id: String },
    /// Station (`ra.…`) de Home o Recientes (solo ofrece «Reproducir emisora»).
    Station { id: String, name: String },
}

impl Target {
    pub fn album(a: &Album) -> Target {
        Target::Album {
            id: a.id.clone(),
            catalog_id: a.catalog_id.clone(),
            artist_id: a.artist_id.clone(),
            artist_name: a.artist_name.clone(),
        }
    }
}

/// Entradas del menú contextual.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    PlayNext,
    Enqueue,
    AddToLibrary,
    AddToPlaylist,
    GoToAlbum,
    GoToArtist,
    CreateStation,
    PlayStation,
}

impl Action {
    pub fn label(self) -> String {
        tr(match self {
            Action::PlayNext => "action-play-next",
            Action::Enqueue => "action-enqueue",
            Action::AddToLibrary => "action-add-to-library",
            Action::AddToPlaylist => "action-add-to-playlist",
            Action::GoToAlbum => "action-go-to-album",
            Action::GoToArtist => "action-go-to-artist",
            Action::CreateStation => "action-create-station",
            Action::PlayStation => "action-play-station",
        })
    }

    /// Nombre de la acción GIO (sin grupo).
    pub fn name(self) -> &'static str {
        match self {
            Action::PlayNext => "play-next",
            Action::Enqueue => "enqueue",
            Action::AddToLibrary => "add-to-library",
            Action::AddToPlaylist => "add-to-playlist",
            Action::GoToAlbum => "go-to-album",
            Action::GoToArtist => "go-to-artist",
            Action::CreateStation => "create-station",
            Action::PlayStation => "play-station",
        }
    }

    pub const ALL: [Action; 8] = [
        Action::PlayNext,
        Action::Enqueue,
        Action::AddToLibrary,
        Action::AddToPlaylist,
        Action::GoToAlbum,
        Action::GoToArtist,
        Action::CreateStation,
        Action::PlayStation,
    ];
}

/// Qué se añade a la biblioteca; `None` si no aplica (playlist propia, álbum ya de la biblioteca).
pub fn library_add(t: &Target) -> Option<LibraryAdd> {
    match t {
        // `i.…` es una canción que ya está en la biblioteca.
        Target::Song(s) if s.id.starts_with("i.") => None,
        Target::Song(s) => Some(LibraryAdd { songs: vec![play_id(s).to_owned()], ..Default::default() }),
        // `l.…` es un álbum que ya está en la biblioteca, aunque conozca su `catalog_id`.
        Target::Album { id, .. } if id.starts_with("l.") => None,
        Target::Album { id, catalog_id, .. } => {
            let add = catalog_id.clone().unwrap_or_else(|| id.clone());
            Some(LibraryAdd { albums: vec![add], ..Default::default() })
        }
        Target::Playlist { id } if is_library_playlist(id) => None,
        Target::Playlist { id } => Some(LibraryAdd { playlists: vec![id.clone()], ..Default::default() }),
        Target::Artist { .. } | Target::Station { .. } => None,
    }
}

/// Cómo localizar el álbum de un elemento.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AlbumLookup {
    /// Id conocido (de catálogo o `l.…` de biblioteca).
    Id(String),
    /// Solo nombres: se busca en el catálogo.
    Name { album: String, artist: String },
}

/// Álbum de `t`; `None` si no aplica (playlist, artista, emisora) o la canción no dice su álbum.
pub fn album_lookup(t: &Target) -> Option<AlbumLookup> {
    match t {
        Target::Song(s) => match s.album_id.as_deref() {
            Some(id) if !id.is_empty() => Some(AlbumLookup::Id(id.to_owned())),
            _ if !s.album_name.trim().is_empty() => {
                Some(AlbumLookup::Name { album: s.album_name.trim().to_owned(), artist: s.artist_name.trim().to_owned() })
            }
            _ => None,
        },
        Target::Album { id, .. } => Some(AlbumLookup::Id(id.clone())),
        Target::Playlist { .. } | Target::Artist { .. } | Target::Station { .. } => None,
    }
}

/// Cómo localizar al artista de un elemento.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArtistLookup {
    /// Id de catálogo conocido.
    Id(String),
    /// Solo el nombre (biblioteca o id ausente): se busca en el catálogo.
    Name(String),
}

/// Artista de `t`; `None` si no aplica (playlist) o no hay ni id ni nombre.
pub fn artist_lookup(t: &Target) -> Option<ArtistLookup> {
    let (id, name) = match t {
        Target::Song(s) => (s.artist_id.as_deref(), s.artist_name.as_str()),
        Target::Album { artist_id, artist_name, .. } => (artist_id.as_deref(), artist_name.as_str()),
        Target::Playlist { .. } | Target::Artist { .. } | Target::Station { .. } => return None,
    };
    match (id, name.trim()) {
        (Some(id), _) if !id.is_empty() => Some(ArtistLookup::Id(id.to_owned())),
        (_, name) if !name.is_empty() => Some(ArtistLookup::Name(name.to_owned())),
        _ => None,
    }
}

/// De dónde sale la emisora de un elemento.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StationSource {
    Song(String),
    Artist(String),
}

/// Origen de la emisora de `t`. Un álbum devuelve `None`: la vista resuelve su primera canción
/// reproducible y usa `StationSource::Song`.
pub fn station_source(t: &Target) -> Option<StationSource> {
    match t {
        Target::Song(s) => Some(StationSource::Song(play_id(s).to_owned())),
        Target::Artist { id } => Some(StationSource::Artist(id.clone())),
        Target::Album { .. } | Target::Playlist { .. } | Target::Station { .. } => None,
    }
}

/// Entradas del menú de `t`, en orden. «Añadir a la biblioteca» e «Ir al artista» se omiten si no aplican.
/// Un artista solo ofrece «Crear emisora»; una playlist no la ofrece.
pub fn menu_items(t: &Target) -> Vec<Action> {
    menu_items_except(t, &[])
}

/// Como [`menu_items`] sin las acciones de `hidden` (p. ej. «Ir al álbum» dentro de ese álbum).
pub fn menu_items_except(t: &Target, hidden: &[Action]) -> Vec<Action> {
    if matches!(t, Target::Artist { .. }) {
        return vec![Action::CreateStation];
    }
    if matches!(t, Target::Station { .. }) {
        return vec![Action::PlayStation];
    }
    Action::ALL
        .into_iter()
        .filter(|a| !hidden.contains(a))
        .filter(|a| match a {
            Action::AddToLibrary => library_add(t).is_some(),
            Action::GoToAlbum => album_lookup(t).is_some(),
            Action::GoToArtist => artist_lookup(t).is_some(),
            Action::CreateStation => !matches!(t, Target::Playlist { .. }),
            Action::PlayStation => false,
            _ => true,
        })
        .collect()
}

pub fn no_station_songs_message() -> String {
    tr("action-station-empty")
}

pub fn no_station_message() -> String {
    tr("action-station-not-found")
}

pub fn album_not_found_message() -> String {
    tr("action-album-not-found")
}

pub fn artist_not_found_message() -> String {
    tr("action-artist-not-found")
}

/// Ids reproducibles de `songs` (con `catalog_id` si existe).
pub fn playable_ids(songs: &[Song]) -> Vec<String> {
    songs.iter().filter(|s| s.playable).map(|s| play_id(s).to_owned()).collect()
}

/// Doble clic sobre la canción `index` de la lista `songs`: sustituye la cola por la lista y
/// empieza en esa canción. Para una canción suelta (búsqueda) se pasa una lista de una.
pub fn double_click_song(songs: &[Song], index: usize) -> Option<Command> {
    queue_from(songs, index).map(|(queue, start)| Command::Load { queue, start })
}

/// Doble clic sobre un álbum o una playlist (ya resueltas sus canciones): todas, desde la primera.
pub fn double_click_container(songs: &[Song]) -> Option<Command> {
    let queue = playable_ids(songs);
    (!queue.is_empty()).then_some(Command::Load { queue, start: 0 })
}

/// Comando de «a continuación» o «al final». Con la cola vacía, «al final» empieza a reproducir.
pub fn queue_command(action: Action, songs: &[Song], queue_empty: bool) -> Option<Command> {
    let ids = playable_ids(songs);
    if ids.is_empty() {
        return None;
    }
    match action {
        Action::PlayNext => Some(Command::PlayNextMany(ids)),
        Action::Enqueue if queue_empty => Some(Command::Load { queue: ids, start: 0 }),
        Action::Enqueue => Some(Command::Enqueue(ids)),
        Action::AddToLibrary | Action::AddToPlaylist | Action::GoToAlbum | Action::GoToArtist | Action::CreateStation | Action::PlayStation => None,
    }
}

/// Toast de confirmación de «a continuación» / «al final».
pub fn queued_message(action: Action, n: usize) -> String {
    let id = match action {
        Action::PlayNext => "action-queued-next",
        _ => "action-queued-end",
    };
    tr_args(id, &[("count", Arg::Num(n as i64))])
}

pub fn no_playable_message() -> String {
    tr("action-no-playable")
}

pub fn load_failed_message(err: &str) -> String {
    tr_args("action-load-failed", &[("detail", Arg::Str(err))])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(id: &str, catalog: Option<&str>, playable: bool) -> Song {
        Song {
            id: id.into(),
            name: id.into(),
            artist_name: "a".into(),
            album_name: "b".into(),
            duration_ms: 1000,
            track_number: None,
            artwork: None,
            playable,
            catalog_id: catalog.map(String::from),
            artist_id: None,
            album_id: None,
        }
    }

    fn list() -> Vec<Song> {
        vec![song("1", None, true), song("i.2", Some("c.2"), true), song("3", None, false), song("4", None, true)]
    }

    fn load(ids: &[&str], start: usize) -> Option<Command> {
        Some(Command::Load { queue: ids.iter().map(|s| s.to_string()).collect(), start })
    }

    // Fila: doble clic sobre álbum o playlist.
    #[test]
    fn double_click_container_replaces_queue_from_first() {
        assert_eq!(double_click_container(&list()), load(&["1", "c.2", "4"], 0));
        assert_eq!(double_click_container(&[song("x", None, false)]), None);
        assert_eq!(double_click_container(&[]), None);
    }

    // Fila: doble clic sobre canción de álbum, playlist o biblioteca.
    #[test]
    fn double_click_song_in_list_starts_at_that_song() {
        assert_eq!(double_click_song(&list(), 1), load(&["1", "c.2", "4"], 1));
        assert_eq!(double_click_song(&list(), 3), load(&["1", "c.2", "4"], 2));
        assert_eq!(double_click_song(&list(), 2), None, "no reproducible");
    }

    // Fila: doble clic sobre canción de la búsqueda (lista de una).
    #[test]
    fn double_click_search_song_is_only_that_song() {
        let s = song("9", Some("c.9"), true);
        assert_eq!(double_click_song(std::slice::from_ref(&s), 0), load(&["c.9"], 0));
    }

    // Fila: «Reproducir a continuación» (canción, álbum, playlist → bloque en orden).
    #[test]
    fn play_next_inserts_block_in_order() {
        assert_eq!(
            queue_command(Action::PlayNext, &list(), false),
            Some(Command::PlayNextMany(vec!["1".into(), "c.2".into(), "4".into()]))
        );
        // Con cola vacía el motor lo convierte en Load: se envía igual.
        assert!(matches!(queue_command(Action::PlayNext, &list(), true), Some(Command::PlayNextMany(_))));
        assert_eq!(queue_command(Action::PlayNext, &[song("x", None, false)], false), None);
    }

    // Fila: «Añadir al final de la cola».
    #[test]
    fn enqueue_appends_or_starts_when_queue_empty() {
        assert_eq!(queue_command(Action::Enqueue, &list(), false), Some(Command::Enqueue(vec!["1".into(), "c.2".into(), "4".into()])));
        assert_eq!(queue_command(Action::Enqueue, &list(), true), load(&["1", "c.2", "4"], 0));
        assert_eq!(queue_command(Action::AddToLibrary, &list(), false), None);
    }

    // Fila: «Añadir a la biblioteca».
    #[test]
    fn library_add_per_target() {
        let s = song("123", Some("c.1"), true);
        assert_eq!(library_add(&Target::Song(s)).unwrap().songs, ["c.1"]);
        assert_eq!(library_add(&Target::Song(song("i.1", Some("c.1"), true))), None, "ya en la biblioteca");
        assert_eq!(library_add(&Target::Album { id: "l.5".into(), catalog_id: Some("9".into()), artist_id: None, artist_name: "x".into() }), None, "ya en la biblioteca");
        assert_eq!(library_add(&Target::Album { id: "88".into(), catalog_id: Some("9".into()), artist_id: None, artist_name: "x".into() }).unwrap().albums, ["9"]);
        assert_eq!(library_add(&Target::Album { id: "77".into(), catalog_id: None, artist_id: None, artist_name: "x".into() }).unwrap().albums, ["77"]);
        assert_eq!(library_add(&Target::Album { id: "l.5".into(), catalog_id: None, artist_id: None, artist_name: "x".into() }), None, "ya en la biblioteca");
        assert_eq!(library_add(&Target::Playlist { id: "pl.u".into() }).unwrap().playlists, ["pl.u"]);
        assert_eq!(library_add(&Target::Playlist { id: "p.mine".into() }), None, "propia");
    }

    // Fila: menú contextual y «…» ofrecen las mismas entradas, en orden.
    #[test]
    fn menu_has_seven_entries_and_hides_library_add_when_not_applicable() {
        let song = Target::Song(song("1", None, true));
        assert_eq!(
            menu_items(&song),
            [
                Action::PlayNext,
                Action::Enqueue,
                Action::AddToLibrary,
                Action::AddToPlaylist,
                Action::GoToAlbum,
                Action::GoToArtist,
                Action::CreateStation
            ]
        );
        assert_eq!(menu_items(&Target::Playlist { id: "p.1".into() }), [Action::PlayNext, Action::Enqueue, Action::AddToPlaylist]);
        let names: Vec<_> = Action::ALL.iter().map(|a| a.name()).collect();
        assert_eq!(names, ["play-next", "enqueue", "add-to-library", "add-to-playlist", "go-to-album", "go-to-artist", "create-station", "play-station"]);
    }

    // «Ir al artista»: canciones y álbumes sí, playlists no; sin artista no se ofrece.
    #[test]
    fn go_to_artist_only_for_songs_and_albums_with_artist() {
        let album = |id: &str, aid: Option<&str>, name: &str| Target::Album {
            id: id.into(),
            catalog_id: None,
            artist_id: aid.map(String::from),
            artist_name: name.into(),
        };
        assert!(menu_items(&album("1", Some("9"), "x")).contains(&Action::GoToArtist));
        assert!(menu_items(&Target::Song(song("1", None, true))).contains(&Action::GoToArtist));
        assert!(!menu_items(&Target::Playlist { id: "pl.1".into() }).contains(&Action::GoToArtist));
        assert!(!menu_items(&album("1", None, "")).contains(&Action::GoToArtist));
    }

    // «Ir al álbum»: canciones con id o nombre de álbum y álbumes; no playlists, artistas ni emisoras.
    #[test]
    fn album_lookup_per_target() {
        let mut s = song("1", None, true);
        assert_eq!(album_lookup(&Target::Song(s.clone())), Some(AlbumLookup::Name { album: "b".into(), artist: "a".into() }));
        s.album_id = Some("55".into());
        assert_eq!(album_lookup(&Target::Song(s.clone())), Some(AlbumLookup::Id("55".into())));
        s.album_id = None;
        s.album_name = "  ".into();
        assert_eq!(album_lookup(&Target::Song(s)), None, "sin id ni nombre de álbum");
        let album = Target::Album { id: "l.3".into(), catalog_id: None, artist_id: None, artist_name: "x".into() };
        assert_eq!(album_lookup(&album), Some(AlbumLookup::Id("l.3".into())));
        assert_eq!(album_lookup(&Target::Playlist { id: "pl.1".into() }), None);
        assert_eq!(album_lookup(&Target::Artist { id: "9".into() }), None);
        assert_eq!(album_lookup(&Target::Station { id: "ra.1".into(), name: "X".into() }), None);
    }

    #[test]
    fn go_to_album_sits_before_go_to_artist_and_can_be_hidden() {
        let items = menu_items(&Target::Song(song("1", None, true)));
        let (al, ar) = (items.iter().position(|a| *a == Action::GoToAlbum), items.iter().position(|a| *a == Action::GoToArtist));
        assert_eq!(al.map(|i| i + 1), ar);
        assert_eq!(Action::GoToAlbum.name(), "go-to-album");
        assert_eq!(Action::GoToAlbum.label(), "Ir al álbum");
        assert!(!menu_items(&Target::Playlist { id: "pl.1".into() }).contains(&Action::GoToAlbum));
        let t = Target::Song(song("1", None, true));
        assert!(!menu_items_except(&t, &[Action::GoToAlbum]).contains(&Action::GoToAlbum));
        assert!(menu_items_except(&t, &[Action::GoToAlbum]).contains(&Action::GoToArtist));
        assert_eq!(album_not_found_message(), "No se encontró el álbum");
    }

    #[test]
    fn artist_lookup_prefers_id_then_name() {
        let mut s = song("1", None, true);
        s.artist_id = Some("77".into());
        assert_eq!(artist_lookup(&Target::Song(s.clone())), Some(ArtistLookup::Id("77".into())));
        s.artist_id = None;
        assert_eq!(artist_lookup(&Target::Song(s)), Some(ArtistLookup::Name("a".into())));
        let lib = Target::Album { id: "l.1".into(), catalog_id: None, artist_id: None, artist_name: "Foo".into() };
        assert_eq!(artist_lookup(&lib), Some(ArtistLookup::Name("Foo".into())));
        assert_eq!(artist_lookup(&Target::Playlist { id: "p.1".into() }), None);
    }

    // Fila: toast de confirmación.
    #[test]
    fn confirmation_messages() {
        assert_eq!(queued_message(Action::Enqueue, 1), "1 canción añadida a la cola");
        assert_eq!(queued_message(Action::Enqueue, 12), "12 canciones añadidas a la cola");
        assert_eq!(queued_message(Action::PlayNext, 3), "3 canciones se reproducirán a continuación");
        assert!(load_failed_message("red").contains("red"));
    }

    #[test]
    fn create_station_in_menu_for_song_album_artist_not_playlist() {
        let album = Target::Album { id: "1".into(), catalog_id: None, artist_id: None, artist_name: "x".into() };
        assert!(menu_items(&Target::Song(song("1", None, true))).contains(&Action::CreateStation));
        assert!(menu_items(&album).contains(&Action::CreateStation));
        assert!(menu_items(&Target::Artist { id: "9".into() }).contains(&Action::CreateStation));
        assert!(!menu_items(&Target::Playlist { id: "pl.1".into() }).contains(&Action::CreateStation));
        assert!(!menu_items(&Target::Playlist { id: "p.1".into() }).contains(&Action::CreateStation));
    }

    #[test]
    fn station_target_menu_is_only_play_station() {
        assert_eq!(menu_items(&Target::Station { id: "ra.1".into(), name: "X".into() }), [Action::PlayStation]);
        assert_eq!(Action::PlayStation.name(), "play-station");
        assert_eq!(library_add(&Target::Station { id: "ra.1".into(), name: "X".into() }), None);
        assert_eq!(artist_lookup(&Target::Station { id: "ra.1".into(), name: "X".into() }), None);
        assert_eq!(station_source(&Target::Station { id: "ra.1".into(), name: "X".into() }), None);
    }

    #[test]
    fn artist_target_menu_is_only_create_station() {
        assert_eq!(menu_items(&Target::Artist { id: "9".into() }), [Action::CreateStation]);
    }

    #[test]
    fn station_source_for_song_and_artist() {
        assert_eq!(station_source(&Target::Song(song("i.1", Some("c.1"), true))), Some(StationSource::Song("c.1".into())));
        assert_eq!(station_source(&Target::Song(song("5", None, true))), Some(StationSource::Song("5".into())));
        assert_eq!(station_source(&Target::Artist { id: "9".into() }), Some(StationSource::Artist("9".into())));
        let album = Target::Album { id: "1".into(), catalog_id: None, artist_id: None, artist_name: "x".into() };
        assert_eq!(station_source(&album), None);
        assert_eq!(station_source(&Target::Playlist { id: "pl.1".into() }), None);
    }

    #[test]
    fn no_station_message_is_neutral() {
        assert_eq!(no_station_message(), "No se encontró la emisora");
    }

}
