use std::time::Duration;

use app::vm::player::PlayerVm;
use library::TrackMeta;
use player::engine::{EngineSnapshot, Event, PlaybackState};
use radio::model::track_id;

fn live_vm() -> PlayerVm {
    let id = track_id("s1");
    let mut vm = PlayerVm::default();
    vm.apply(&Event::QueueChanged(vec![id.clone()]));
    vm.apply(&Event::TrackChanged { index: 0, id: id.clone(), duration: Duration::ZERO, live: true });
    vm.set_meta(TrackMeta { id, title: "Radio Uno".into(), artist: "Radio Uno".into(), album: "Radio".into(), duration: Duration::ZERO, artwork: None });
    vm
}

#[test]
fn player_vm_live_shows_en_directo_and_no_seek() {
    let mut vm = live_vm();
    assert!(vm.is_live());
    assert_eq!(vm.time_text(), "En directo");
    assert!(!vm.can_seek());
    assert!(vm.seek(0.5).is_none());
    vm.apply(&Event::Position(Duration::from_secs(30)));
    assert_eq!(vm.time_text(), "En directo");
    assert_eq!(vm.progress(), 0.0);
}

#[test]
fn player_vm_not_live_keeps_times() {
    let mut vm = PlayerVm::default();
    vm.apply(&Event::QueueChanged(vec!["a".into()]));
    vm.apply(&Event::TrackChanged { index: 0, id: "a".into(), duration: Duration::from_secs(200), live: false });
    vm.apply(&Event::Position(Duration::from_secs(65)));
    assert!(vm.can_seek());
    assert_eq!(vm.time_text(), "1:05 / 3:20");
}

#[test]
fn player_vm_stream_title_overrides_and_resets() {
    let mut vm = live_vm();
    let id = track_id("s1");
    vm.apply(&Event::StreamTitle { id: "radio:otra".into(), title: "Ajeno".into() });
    assert_eq!(vm.title(), "Radio Uno");
    vm.apply(&Event::StreamTitle { id: id.clone(), title: "Artista - Canción".into() });
    assert_eq!(vm.title(), "Artista - Canción");
    assert_eq!(vm.artist(), "Radio Uno");
    vm.apply(&Event::TrackChanged { index: 0, id, duration: Duration::ZERO, live: true });
    assert_eq!(vm.title(), "Radio Uno");
}

#[test]
fn player_vm_snapshot_sets_live() {
    let mut vm = PlayerVm::default();
    let s = EngineSnapshot {
        state: PlaybackState::Playing,
        index: Some(0),
        queue: vec![track_id("s1")],
        live: true,
        ..Default::default()
    };
    vm.apply_snapshot(&s);
    assert!(vm.is_live());
}

#[test]
fn queue_row_marks_radio_as_live() {
    let vm = live_vm();
    let rows = vm.queue_rows();
    assert!(rows[0].live);
}

#[test]
fn radio_format_error_shows_formato_no_soportado() {
    use player::engine::{EngineError, ErrorKind};
    let mut vm = PlayerVm::default();
    vm.apply(&Event::Error(EngineError::new(ErrorKind::Format, Some(track_id("s1")), "unsupported format")));
    assert_eq!(vm.take_error().as_deref(), Some("Formato no soportado"));
    // Otras pistas conservan el mensaje del motor.
    vm.apply(&Event::Error(EngineError::new(ErrorKind::Format, Some("123".into()), "unsupported format")));
    assert_eq!(vm.take_error().as_deref(), Some("La reproducción ha fallado (unsupported format)"));
}

#[test]
fn radio_errors_are_spanish_texts() {
    use player::engine::{EngineError, ErrorKind};
    let mut vm = PlayerVm::default();
    let mut shown = |kind, msg: &str| {
        vm.apply(&Event::Error(EngineError::new(kind, Some(track_id("s1")), msg)));
        vm.take_error().unwrap()
    };
    assert_eq!(shown(ErrorKind::Network, "error sending request for url (http://x)"), "Se cortó la emisora");
    assert_eq!(shown(ErrorKind::Unavailable, "HTTP 404"), "La emisora no está disponible");
    assert_eq!(shown(ErrorKind::Format, "segment 3 already consumed"), "Formato no soportado");
    // Fuera de radio sale el mensaje genérico con el detalle técnico.
    vm.apply(&Event::Error(EngineError::new(ErrorKind::Network, Some("123".into()), "dropped")));
    assert_eq!(vm.take_error().as_deref(), Some("La reproducción se ha interrumpido por un problema de red (dropped)"));
}

mod page {
    use app::views::sidebar::{ID_STATIONS, SECTIONS};
    use app::vm::radio::{card_subtitle, error_text};
    use radio::model::{Station, StationSource};
    use radio::RadioError;

    fn st(codec: Option<&str>, bitrate: Option<u32>, country: Option<&str>) -> Station {
        Station {
            id: "a".into(),
            name: "A".into(),
            url: "http://x.test/s".into(),
            homepage: None,
            favicon_url: None,
            codec: codec.map(Into::into),
            bitrate,
            country: country.map(Into::into),
            source: StationSource::Url,
            favorite: false,
            added_at: 0,
        }
    }

    #[test]
    fn stations_entry_follows_podcasts() {
        assert_eq!(SECTIONS[2].entries[1].id, ID_STATIONS);
    }

    #[test]
    fn card_subtitle_codec_or_country() {
        assert_eq!(card_subtitle(&st(Some("MP3"), Some(128), Some("España"))), "MP3 128");
        assert_eq!(card_subtitle(&st(Some("AAC"), None, Some("España"))), "AAC");
        assert_eq!(card_subtitle(&st(None, Some(128), Some("España"))), "España");
        assert_eq!(card_subtitle(&st(None, None, None)), "");
    }

    #[test]
    fn radio_error_texts() {
        assert_eq!(error_text(&RadioError::Unsupported), "Formato no soportado");
        assert_eq!(error_text(&RadioError::NotAudio), "La URL no es una emisora de audio");
        assert_eq!(error_text(&RadioError::Offline), "Sin conexión");
        assert_eq!(error_text(&RadioError::Status(500)), "No se pudo añadir la emisora");
        assert_eq!(error_text(&RadioError::Http("x".into())), "No se pudo añadir la emisora");
    }
}

#[test]
fn queue_row_of_current_station_shows_stream_title() {
    let mut vm = live_vm();
    let id = track_id("s1");
    assert_eq!(vm.queue_rows()[0].title.as_deref(), Some("Radio Uno"));
    vm.apply(&Event::StreamTitle { id: id.clone(), title: "Artista - Canción".into() });
    let row = &vm.queue_rows()[0];
    assert_eq!(row.title.as_deref(), Some("Artista - Canción"));
    assert_eq!(row.artist.as_deref(), Some("Radio Uno"));
    vm.apply(&Event::TrackChanged { index: 0, id, duration: Duration::ZERO, live: true });
    assert_eq!(vm.queue_rows()[0].title.as_deref(), Some("Radio Uno"));
}
