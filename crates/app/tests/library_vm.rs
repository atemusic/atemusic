use am_api::{Album, ApiError, Artwork, LibraryPlaylist, Song};
use app::vm::detail::{DetailBody, DetailData, DetailRef};
use app::vm::library::{shuffle_all, play_all, play_id, queue_from, ListVm, LoadState};
use app::vm::playlist_picker::{outcome_message, PickerError, PickerRequest, PickerVm};
use library::Update;
use player::engine::Command;

fn song(id: &str, catalog: Option<&str>, playable: bool) -> Song {
    Song {
        id: id.into(),
        name: format!("n{id}"),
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

fn pl(id: &str, can_edit: bool) -> LibraryPlaylist {
    LibraryPlaylist { id: id.into(), name: format!("pl {id}"), can_edit, artwork: None, catalog_id: None }
}

#[test]
fn stale_shown_when_refresh_fails() {
    let mut vm = ListVm::from_query(Some(vec![1, 2]));
    let toast = vm.on_update(Update::Failed { message: "red".into(), auth: false });
    assert_eq!(vm.state(), &LoadState::Shown { items: vec![1, 2], stale: true });
    assert!(vm.is_stale());
    assert!(toast.unwrap().contains("Sin conexión"));
    // Sin caché: error, y «Actualizar» vuelve a cargar.
    let mut vm: ListVm<i32> = ListVm::from_query(None);
    assert_eq!(vm.state(), &LoadState::Loading);
    assert!(vm.on_update(Update::Failed { message: "red".into(), auth: false }).is_some());
    assert_eq!(vm.state(), &LoadState::Error("Algo ha fallado (red)".into()));
    vm.begin_refresh();
    assert_eq!(vm.state(), &LoadState::Loading);
}

#[test]
fn fresh_replaces_cached() {
    let mut vm = ListVm::from_query(Some(vec![1]));
    assert_eq!(vm.state(), &LoadState::Shown { items: vec![1], stale: false });
    assert!(vm.on_update(Update::Fresh(vec![7, 8, 9])).is_none());
    assert_eq!(vm.state(), &LoadState::Shown { items: vec![7, 8, 9], stale: false });
    // Un refresco correcto limpia el aviso de datos viejos.
    vm.on_update(Update::Failed { message: "x".into(), auth: false });
    assert!(vm.is_stale());
    vm.on_update(Update::Fresh(vec![1]));
    assert!(!vm.is_stale());
}

#[test]
fn library_song_plays_catalog_id() {
    let songs = vec![song("i.1", Some("c.1"), true), song("i.2", None, true), song("i.3", Some("c.3"), false), song("i.4", Some("c.4"), true)];
    assert_eq!(play_id(&songs[0]), "c.1");
    assert_eq!(play_id(&songs[1]), "i.2");
    let (ids, start) = queue_from(&songs, 3).unwrap();
    assert_eq!(ids, vec!["c.1", "i.2", "c.4"]);
    assert_eq!(start, 2, "la no reproducible se descarta y el índice se ajusta");
    assert!(queue_from(&songs, 2).is_none());
    assert_eq!(play_all(&songs), Some(Command::Load { queue: ids, start: 0 }));
}

#[test]
fn picker_lists_only_editable() {
    let vm = PickerVm::new(vec!["c.1".into()], Some(vec![pl("p.1", true), pl("p.2", false), pl("p.3", true)]));
    let ids: Vec<_> = vm.editable().into_iter().map(|p| p.id).collect();
    assert_eq!(ids, vec!["p.1", "p.3"]);
    assert!(matches!(vm.choose("p.1"), Ok(PickerRequest::Add { .. })));
    assert_eq!(vm.choose("p.2"), Err(PickerError::NotEditable));
    assert_eq!(vm.choose("p.9"), Err(PickerError::NotEditable));
    assert_eq!(PickerVm::new(vec![], Some(vec![pl("p.1", true)])).choose("p.1"), Err(PickerError::NothingToAdd));
}

#[test]
fn create_playlist_then_add_flow() {
    let mut vm = PickerVm::new(vec!["c.1".into(), "c.2".into()], None);
    // Sin lista aún se puede crear una nueva.
    assert_eq!(vm.create("  ", "x"), Err(PickerError::EmptyName));
    let req = vm.create(" Mix ", "  ").unwrap();
    assert_eq!(req, PickerRequest::Create { name: "Mix".into(), description: None, ids: vec!["c.1".into(), "c.2".into()] });
    let ok = outcome_message(&req, &Ok(()));
    assert!(ok.contains("Mix"), "{ok}");
    // Después aparece en la lista y se le puede añadir otra selección.
    vm.playlists.on_update(Update::Fresh(vec![pl("p.9", true)]));
    let add = vm.choose("p.9").unwrap();
    assert!(outcome_message(&add, &Ok(())).contains("pl p.9"));
    assert!(outcome_message(&add, &Err(ApiError::NotEditable)).contains("no se puede editar"));
    let d = vm.create("N", "desc").unwrap();
    assert!(matches!(d, PickerRequest::Create { description: Some(ref s), .. } if s == "desc"));
}

#[test]
fn detail_refs_round_trip_and_data() {
    for r in [DetailRef::Album("1".into()), DetailRef::Playlist("p.2".into()), DetailRef::Artist("3".into())] {
        assert_eq!(DetailRef::parse(&r.route()), Some(r));
    }
    assert_eq!(DetailRef::parse("search"), None);
    let album = Album {
        id: "al.1".into(),
        name: "A".into(),
        artist_name: "X".into(),
        track_count: 2,
        artwork: Some(Artwork { url: "u/{w}x{h}".into(), width: 1, height: 1 }),
        release_date: None,
        catalog_id: None,
        artist_id: None,
    };
    let d = DetailData::from((album, vec![song("1", None, true), song("2", None, false)]));
    assert_eq!(d.library_add.as_ref().unwrap().albums, vec!["al.1"]);
    assert_eq!(d.song_ids(), vec!["1"]);
    assert!(d.can_play() && matches!(d.body, DetailBody::Songs(_)));
    let d = DetailData::from((pl("p.1", true), vec![]));
    assert!(d.library_add.is_none() && !d.can_play());
}

#[test]
fn auth_failure_requests_relogin_once() {
    let mut vm = ListVm::from_query(Some(vec![1]));
    let toast = vm.on_update(Update::Failed { message: "x".into(), auth: true });
    assert!(toast.is_none(), "el aviso es el diálogo de login");
    assert!(vm.take_relogin());
    assert!(!vm.take_relogin());
    // Un fallo de red normal no pide login.
    vm.on_update(Update::Failed { message: "x".into(), auth: false });
    assert!(!vm.take_relogin());
}

#[test]
fn split_update_keeps_only_the_count() {
    let (u, items) = app::vm::library::split_update(Update::Fresh(vec![1, 2, 3]));
    assert_eq!(u, Update::Fresh(3));
    assert_eq!(items, Some(vec![1, 2, 3]));
    let (u, items) = app::vm::library::split_update::<i32>(Update::Failed { message: "m".into(), auth: true });
    assert_eq!(u, Update::Failed { message: "m".into(), auth: true });
    assert!(items.is_none());
}

#[test]
fn library_album_adds_by_catalog_id() {
    let mk = |id: &str, cat: Option<&str>| Album {
        id: id.into(),
        name: "A".into(),
        artist_name: "X".into(),
        track_count: 1,
        artwork: None,
        release_date: None,
        catalog_id: cat.map(String::from),
        artist_id: None,
    };
    let d = DetailData::from((mk("l.1", Some("1234")), vec![]));
    assert_eq!(d.library_add.unwrap().albums, vec!["1234"]);
    assert!(DetailData::from((mk("l.1", None), vec![])).library_add.is_none(), "ya está en la biblioteca");
    let d = DetailData::from((mk("99", None), vec![]));
    assert_eq!(d.library_add.unwrap().albums, vec!["99"]);
}

#[test]
fn art_px_follows_widget_size_and_scale() {
    use app::vm::library::art_px;
    assert_eq!(art_px(150, 1), 160);
    assert_eq!(art_px(40, 1), 48);
    assert_eq!(art_px(48, 1), 48);
    assert_eq!(art_px(150, 2), 304);
    assert_eq!(art_px(128, 1), 128);
    assert_eq!(art_px(0, 0), 16);
}

#[test]
fn shuffle_all_sets_mode_then_loads_random_playable_start() {
    let songs = vec![song("i.1", Some("c.1"), true), song("i.3", Some("c.3"), false), song("i.4", Some("c.4"), true), song("i.5", None, true)];
    let ids: Vec<String> = vec!["c.1".into(), "c.4".into(), "i.5".into()];
    // `pick` indexa las reproducibles (módulo su número).
    assert_eq!(shuffle_all(&songs, 1), Some(vec![Command::SetShuffle(true), Command::Load { queue: ids.clone(), start: 1 }]));
    assert_eq!(shuffle_all(&songs, 5), Some(vec![Command::SetShuffle(true), Command::Load { queue: ids, start: 2 }]));
    assert_eq!(shuffle_all(&[song("x", None, false)], 0), None);
    assert_eq!(shuffle_all(&[], 0), None);
}
