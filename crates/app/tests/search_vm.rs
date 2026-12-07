use std::time::{Duration, Instant};

use am_api::{SearchResults, Song};
use app::vm::search::{SearchState, SearchVm, DEBOUNCE};

fn song(id: &str, playable: bool) -> Song {
    Song {
        id: id.into(),
        name: format!("n{id}"),
        artist_name: "a".into(),
        album_name: "b".into(),
        duration_ms: 1000,
        track_number: None,
        artwork: None,
        playable,
        catalog_id: None,
        artist_id: None,
        album_id: None,
    }
}

fn results(ids: &[&str]) -> SearchResults {
    SearchResults { songs: ids.iter().map(|i| song(i, true)).collect(), ..Default::default() }
}

#[test]
fn search_debounce_and_drop_stale() {
    let mut vm = SearchVm::default();
    let t0 = Instant::now();
    assert_eq!(DEBOUNCE, Duration::from_millis(300));
    assert!(vm.on_input("be", t0).is_none());
    // El texto cambia: reinicia la espera.
    assert!(vm.on_input("bea", t0 + Duration::from_millis(200)).is_none());
    assert!(vm.on_input("bea", t0 + Duration::from_millis(400)).is_none());
    let q1 = vm.on_input("bea", t0 + Duration::from_millis(500)).expect("tras 300 ms sin cambios");
    assert_eq!(vm.term(), "bea");
    // No se repite la misma consulta.
    assert!(vm.on_input("bea", t0 + Duration::from_millis(900)).is_none());
    // Una consulta nueva deja obsoleta a la anterior.
    assert!(vm.on_input("beat", t0 + Duration::from_secs(1)).is_none());
    let q2 = vm.on_input("beat", t0 + Duration::from_millis(1300)).unwrap();
    assert_ne!(q1, q2);
    vm.on_results(q1, results(&["old"]));
    assert!(matches!(vm.state(), SearchState::Loading));
    vm.on_results(q2, results(&["new"]));
    match vm.state() {
        SearchState::Results(r) => assert_eq!(r.songs[0].id, "new"),
        s => panic!("{s:?}"),
    }
    // Un fallo obsoleto tampoco cuenta.
    vm.on_failed(q1, "x".into(), false);
    assert!(matches!(vm.state(), SearchState::Results(_)));
}

#[test]
fn empty_input_clears_results() {
    let mut vm = SearchVm::default();
    let t0 = Instant::now();
    vm.on_input("a", t0);
    let q = vm.on_input("a", t0 + DEBOUNCE).unwrap();
    vm.on_results(q, results(&["1"]));
    assert!(vm.on_input("   ", t0 + Duration::from_secs(1)).is_none());
    assert!(matches!(vm.state(), SearchState::Empty));
    // Una respuesta tardía de la consulta anterior no resucita los resultados.
    vm.on_results(q, results(&["1"]));
    assert!(matches!(vm.state(), SearchState::Empty));
}

#[test]
fn search_error_shows_message() {
    let mut vm = SearchVm::default();
    let t0 = Instant::now();
    vm.on_input("a", t0);
    let q = vm.on_input("a", t0 + DEBOUNCE).unwrap();
    vm.on_failed(q, "offline".into(), false);
    assert_eq!(vm.state(), &SearchState::Error("Algo ha fallado (offline)".into()));
    // Con resultados ya mostrados (caché), un fallo del refresco no los borra.
    vm.on_input("b", t0 + Duration::from_secs(1));
    let q = vm.on_input("b", t0 + Duration::from_secs(2)).unwrap();
    vm.on_results(q, results(&["1"]));
    vm.on_failed(q, "x".into(), false);
    assert!(matches!(vm.state(), SearchState::Results(_)));
}

#[test]
fn failed_search_can_be_retried_with_same_text() {
    let mut vm = SearchVm::default();
    let t0 = Instant::now();
    vm.on_input("a", t0);
    let q = vm.on_input("a", t0 + DEBOUNCE).unwrap();
    assert!(vm.on_failed(q, "red".into(), false).is_none());
    assert!(matches!(vm.state(), SearchState::Error(_)));
    let q2 = vm.retry().expect("reintento inmediato");
    assert_ne!(q, q2);
    assert!(matches!(vm.state(), SearchState::Loading));
    assert_eq!(vm.term(), "a");
    // Sin fallo no hay nada que reintentar.
    assert!(vm.retry().is_none());
    // También se reintenta al volver a escribir el mismo texto tras el debounce.
    vm.on_failed(q2, "red".into(), false);
    vm.on_input("b", t0 + Duration::from_secs(5));
    vm.on_input("a", t0 + Duration::from_secs(6));
    assert!(vm.on_input("a", t0 + Duration::from_secs(7)).is_some());
}

#[test]
fn failure_with_cached_results_toasts_and_auth_requests_relogin() {
    let mut vm = SearchVm::default();
    let t0 = Instant::now();
    vm.on_input("a", t0);
    let q = vm.on_input("a", t0 + DEBOUNCE).unwrap();
    vm.on_results(q, results(&["1"]));
    assert!(vm.on_failed(q, "x".into(), false).is_some(), "toast con resultados en caché");
    assert!(!vm.take_relogin());
    assert!(vm.on_failed(q, "x".into(), true).is_none());
    assert!(vm.take_relogin());
    assert!(!vm.take_relogin());
}

mod sections {
    use std::collections::HashSet;

    use am_api::{Album, Artist, Playlist, SearchResults};
    use app::vm::search::{sections, SectionItems, SectionKind, SearchState, SearchVm, MAX_PER_SECTION};

    use super::{song, Duration, Instant};

    fn full(n: usize) -> SearchResults {
        SearchResults {
            songs: (0..n).map(|i| song(&i.to_string(), true)).collect(),
            artists: (0..n).map(|i| Artist { id: i.to_string(), name: "x".into(), artwork: None }).collect(),
            albums: (0..n)
                .map(|i| Album {
                    id: i.to_string(),
                    name: "x".into(),
                    artist_name: "y".into(),
                    track_count: 1,
                    artwork: None,
                    release_date: None,
                    catalog_id: None,
                    artist_id: None,
                })
                .collect(),
            playlists: (0..n)
                .map(|i| Playlist { id: i.to_string(), name: "x".into(), curator_name: None, description: None, artwork: None })
                .collect(),
        }
    }

    fn len(s: &SectionItems) -> usize {
        match s {
            SectionItems::Songs(v) => v.len(),
            SectionItems::Artists(v) => v.len(),
            SectionItems::Albums(v) => v.len(),
            SectionItems::Playlists(v) => v.len(),
            SectionItems::Podcasts(v) => v.len(),
            SectionItems::Radios(v) => v.len(),
        }
    }

    #[test]
    fn order_is_songs_artists_albums_playlists() {
        let kinds: Vec<_> = sections(&full(3), &HashSet::new()).iter().map(|s| s.kind).collect();
        assert_eq!(kinds, [SectionKind::Songs, SectionKind::Artists, SectionKind::Albums, SectionKind::Playlists]);
    }

    #[test]
    fn caps_at_ten_with_has_more() {
        assert_eq!(MAX_PER_SECTION, 10);
        for s in sections(&full(25), &HashSet::new()) {
            assert_eq!(len(&s.items), 10);
            assert!(s.has_more && !s.expanded);
        }
        for s in sections(&full(10), &HashSet::new()) {
            assert_eq!(len(&s.items), 10);
            assert!(!s.has_more);
        }
    }

    #[test]
    fn empty_sections_are_omitted_and_expanded_shows_all() {
        let mut r = full(0);
        r.songs = full(15).songs;
        let exp: HashSet<_> = [SectionKind::Songs].into();
        let s = sections(&r, &exp);
        assert_eq!(s.len(), 1);
        assert_eq!(len(&s[0].items), 15);
        assert!(s[0].has_more && s[0].expanded);
    }

    #[test]
    fn vm_toggles_and_resets_expansion_on_new_term() {
        let mut vm = SearchVm::default();
        let t0 = Instant::now();
        vm.on_input("a", t0);
        let q = vm.on_input("a", t0 + Duration::from_millis(400)).unwrap();
        vm.on_results(q, full(15));
        assert_eq!(len(&vm.sections()[0].items), 10);
        vm.toggle_section(SectionKind::Songs);
        assert_eq!(len(&vm.sections()[0].items), 15);
        vm.toggle_section(SectionKind::Songs);
        assert_eq!(len(&vm.sections()[0].items), 10);
        vm.toggle_section(SectionKind::Songs);
        vm.on_input("ab", t0 + Duration::from_secs(1));
        let q = vm.on_input("ab", t0 + Duration::from_millis(1400)).unwrap();
        vm.on_results(q, full(15));
        assert_eq!(len(&vm.sections()[0].items), 10);
        assert!(matches!(vm.state(), SearchState::Results(_)));
    }
}

mod top_results {
    use am_api::{Album, Artist, SearchResults};
    use app::vm::search::{top_results, TopItem};

    use super::song;

    fn artist(n: &str) -> Artist {
        Artist { id: n.into(), name: n.into(), artwork: None }
    }

    #[test]
    fn exact_name_first_then_rank_interleaved_max_six() {
        let mut s = song("1", true);
        s.name = "Queen".into();
        let r = SearchResults {
            songs: vec![song("2", true), s, song("3", true)],
            artists: vec![artist("Queen Tribute"), artist("queen")],
            albums: vec![Album {
                id: "a".into(),
                name: "Other".into(),
                artist_name: "y".into(),
                track_count: 1,
                artwork: None,
                release_date: None,
                catalog_id: None,
                artist_id: None,
            }],
            playlists: vec![],
        };
        let top = top_results(&r, " Queen ");
        assert_eq!(top.len(), 6);
        assert!(matches!(&top[0], TopItem::Artist(a) if a.name == "queen"));
        assert!(matches!(&top[1], TopItem::Song(x) if x.name == "Queen"));
        assert!(matches!(&top[2], TopItem::Artist(a) if a.name == "Queen Tribute"));
        assert!(matches!(&top[3], TopItem::Album(_)));
    }

    #[test]
    fn several_exact_matches_keep_rank_then_type_order() {
        let named = |id: &str| {
            let mut s = song(id, true);
            s.name = "Muse".into();
            s
        };
        let album = |id: &str| Album {
            id: id.into(),
            name: "MUSE".into(),
            artist_name: "y".into(),
            track_count: 1,
            artwork: None,
            release_date: None,
            catalog_id: None,
            artist_id: None,
        };
        let r = SearchResults {
            songs: vec![named("s0"), named("s1")],
            artists: vec![artist("Muse"), artist("muse")],
            albums: vec![album("a0")],
            playlists: vec![],
        };
        let top = top_results(&r, "muse");
        let ids: Vec<String> = top
            .iter()
            .map(|t| match t {
                TopItem::Artist(a) => format!("artist:{}", a.id),
                TopItem::Album(a) => format!("album:{}", a.id),
                TopItem::Song(s) => format!("song:{}", s.id),
                TopItem::Playlist(p) => format!("pl:{}", p.id),
            })
            .collect();
        // Mejor puesto primero; dentro de cada puesto: artista, álbum, canción.
        assert_eq!(ids, ["artist:Muse", "album:a0", "song:s0", "artist:muse", "song:s1"]);
    }

    #[test]
    fn empty_results_give_empty_top() {
        assert!(top_results(&SearchResults::default(), "x").is_empty());
    }
}

mod podcasts_and_radios {
    use std::time::Instant;

    use am_api::SearchResults;
    use app::vm::search::{QueryId, SectionItems, SectionKind, SearchVm, DEBOUNCE};
    use podcasts::SearchHit;
    use radio::model::{Station, StationSource};

    use super::song;

    fn hit(n: usize) -> SearchHit {
        SearchHit {
            collection_id: n as u64,
            title: format!("p{n}"),
            author: "a".into(),
            artwork_url: None,
            feed_url: format!("https://x/{n}"),
        }
    }

    fn station(n: usize) -> Station {
        Station {
            id: n.to_string(),
            name: format!("r{n}"),
            url: format!("https://r/{n}"),
            homepage: None,
            favicon_url: None,
            codec: Some("MP3".into()),
            bitrate: Some(128),
            country: None,
            source: StationSource::RadioBrowser,
            favorite: false,
            added_at: 0,
        }
    }

    fn query(vm: &mut SearchVm, text: &str, t0: Instant) -> QueryId {
        vm.on_input(text, t0);
        vm.on_input(text, t0 + DEBOUNCE).unwrap()
    }

    fn songs(n: usize) -> SearchResults {
        SearchResults { songs: (0..n).map(|i| song(&i.to_string(), true)).collect(), ..Default::default() }
    }

    fn kinds(vm: &SearchVm) -> Vec<SectionKind> {
        vm.sections().iter().map(|s| s.kind).collect()
    }

    #[test]
    fn sections_order_includes_podcasts_and_radios_last() {
        let mut vm = SearchVm::default();
        let q = query(&mut vm, "a", Instant::now());
        vm.on_results(q, songs(2));
        vm.on_radios(q, Ok(vec![station(1)]));
        vm.on_podcasts(q, Ok(vec![hit(1), hit(2)]));
        assert_eq!(kinds(&vm), [SectionKind::Songs, SectionKind::Podcasts, SectionKind::Radios]);
        // Mismo recorte y «Ver todas» que el resto.
        vm.on_podcasts(q, Ok((0..15).map(hit).collect()));
        let s = &vm.sections()[1];
        assert!(matches!(&s.items, SectionItems::Podcasts(v) if v.len() == 10));
        assert!(s.has_more);
        vm.toggle_section(SectionKind::Podcasts);
        assert!(matches!(&vm.sections()[1].items, SectionItems::Podcasts(v) if v.len() == 15));
    }

    #[test]
    fn stale_podcast_results_are_ignored() {
        let mut vm = SearchVm::default();
        let t0 = Instant::now();
        let q1 = query(&mut vm, "a", t0);
        let q2 = query(&mut vm, "ab", t0 + std::time::Duration::from_secs(1));
        vm.on_podcasts(q1, Ok(vec![hit(1)]));
        vm.on_radios(q1, Ok(vec![station(1)]));
        assert!(vm.sections().is_empty());
        vm.on_podcasts(q2, Ok(vec![hit(2)]));
        assert_eq!(kinds(&vm), [SectionKind::Podcasts]);
        // Una consulta nueva borra lo de la anterior.
        let _q3 = query(&mut vm, "abc", t0 + std::time::Duration::from_secs(2));
        assert!(vm.sections().is_empty());
    }

    #[test]
    fn failed_radio_section_hides_only_itself() {
        let mut vm = SearchVm::default();
        let q = query(&mut vm, "a", Instant::now());
        vm.on_results(q, songs(1));
        vm.on_podcasts(q, Ok(vec![hit(1)]));
        vm.on_radios(q, Err("boom".into()));
        assert_eq!(kinds(&vm), [SectionKind::Songs, SectionKind::Podcasts]);
        assert!(!vm.no_results());
    }

    #[test]
    fn no_results_only_when_all_three_empty() {
        let mut vm = SearchVm::default();
        let q = query(&mut vm, "a", Instant::now());
        assert!(!vm.no_results());
        vm.on_results(q, SearchResults::default());
        vm.on_podcasts(q, Ok(vec![]));
        assert!(!vm.no_results(), "faltan las radios");
        vm.on_radios(q, Ok(vec![]));
        assert!(vm.no_results());
        // Con algo en una sola sección ya no es «sin resultados».
        vm.on_radios(q, Ok(vec![station(1)]));
        assert!(!vm.no_results());
    }
}

#[test]
fn row_flags_are_shared_and_updated_in_place() {
    use app::vm::search::RowFlags;
    let flags = RowFlags::default();
    // Sin dato, la fila no está marcada.
    let cell = flags.cell("a");
    assert!(!cell.get());
    // Sembrar un valor actualiza la celda que ya tienen las filas enlazadas.
    flags.seed("a", true);
    assert!(cell.get());
    // Alternar desde la fila se ve en el siguiente menú (misma celda).
    flags.cell("a").set(false);
    assert!(!cell.get());
    // Una búsqueda nueva vuelve a sembrar con el valor real.
    flags.seed("a", true);
    assert!(flags.cell("a").get());
    assert!(!flags.cell("b").get());
}
