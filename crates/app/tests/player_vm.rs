use std::time::Duration;

use app::vm::player::{fmt_time, PlayerVm, SeekDebounce};
use library::TrackMeta;
use player::engine::{Command, EngineError, EngineSnapshot, ErrorKind, Event, PlaybackState};

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn meta(id: &str) -> TrackMeta {
    TrackMeta { id: id.into(), title: format!("T{id}"), artist: "A".into(), album: "B".into(), duration: ms(1000), artwork: None }
}

fn loaded() -> PlayerVm {
    let mut vm = PlayerVm::default();
    vm.apply(&Event::QueueChanged(vec!["a".into(), "b".into(), "c".into()]));
    vm.apply(&Event::TrackChanged { index: 0, id: "a".into(), duration: ms(200_000), live: false });
    vm
}

#[test]
fn position_events_update_progress() {
    let mut vm = loaded();
    vm.apply(&Event::Position(ms(50_000)));
    assert_eq!(vm.position, ms(50_000));
    assert!((vm.progress() - 0.25).abs() < 1e-9);
    // Una posición mayor que la duración se acota.
    vm.apply(&Event::Position(ms(999_000)));
    assert!((vm.progress() - 1.0).abs() < 1e-9);
}

#[test]
fn seeked_resets_progress() {
    let mut vm = loaded();
    vm.apply(&Event::Position(ms(150_000)));
    vm.apply(&Event::Seeked(ms(20_000)));
    assert_eq!(vm.position, ms(20_000));
    assert!((vm.progress() - 0.1).abs() < 1e-9);
    // Un cambio de pista reinicia la posición.
    vm.apply(&Event::TrackChanged { index: 1, id: "b".into(), duration: ms(100_000), live: false });
    assert_eq!(vm.position, Duration::ZERO);
    assert_eq!(vm.progress(), 0.0);
}

#[test]
fn error_auth_requests_relogin() {
    let mut vm = loaded();
    vm.apply(&Event::Error(EngineError::new(ErrorKind::Network, None, "offline")));
    assert!(!vm.take_relogin());
    assert_eq!(vm.take_error().as_deref(), Some("La reproducción se ha interrumpido por un problema de red (offline)"));
    assert_eq!(vm.take_error(), None);
    vm.apply(&Event::Error(EngineError::new(ErrorKind::Auth, Some("a".into()), "token")));
    assert!(vm.take_relogin());
    assert!(!vm.take_relogin());
}

#[test]
fn seek_fraction_to_duration() {
    let vm = loaded();
    assert_eq!(vm.seek(0.5), Some(Command::Seek(ms(100_000))));
    assert_eq!(vm.seek(2.0), Some(Command::Seek(ms(200_000))));
    assert_eq!(vm.seek(-1.0), Some(Command::Seek(Duration::ZERO)));
    assert_eq!(vm.seek(f64::NAN), Some(Command::Seek(Duration::ZERO)));
    assert_eq!(PlayerVm::default().seek(0.5), None);
    assert_eq!(fmt_time(ms(65_000)), "1:05");
    assert_eq!(fmt_time(ms(3_725_000)), "1:02:05");
}

#[test]
fn queue_edit_intents_map_to_commands() {
    let vm = loaded();
    assert_eq!(vm.intent_toggle(), Command::TogglePause);
    assert_eq!(vm.next(), Command::Next);
    assert_eq!(vm.prev(), Command::Previous);
    assert_eq!(vm.volume(1.5), Command::SetVolume(1.0));
    assert_eq!(vm.volume(-0.2), Command::SetVolume(0.0));
    assert_eq!(vm.play_queue(vec!["x".into(), "y".into()], 1), Command::Load { queue: vec!["x".into(), "y".into()], start: 1 });
    assert_eq!(vm.enqueue(vec!["z".into()]), Command::Enqueue(vec!["z".into()]));
    assert_eq!(vm.play_next("n".into()), Command::PlayNext("n".into()));
    assert_eq!(vm.remove(2), Command::Remove(2));
    assert_eq!(vm.move_item(0, 2), Command::Move { from: 0, to: 2 });
    // Reproducir desde una posición de la cola actual recarga esa cola.
    assert_eq!(vm.play_at(1), Some(Command::Load { queue: vec!["a".into(), "b".into(), "c".into()], start: 1 }));
    assert_eq!(vm.play_at(9), None);
}

#[test]
fn metadata_fills_now_playing_and_queue() {
    let mut vm = loaded();
    assert_eq!(vm.title(), "");
    assert_eq!(vm.take_unknown(["a", "b", "c"]), vec!["a".to_string(), "b".to_string(), "c".to_string()]);
    vm.set_meta(meta("a"));
    vm.set_meta(meta("b"));
    assert_eq!(vm.title(), "Ta");
    assert_eq!(vm.artist(), "A");
    let rows = vm.queue_rows();
    assert_eq!(rows.len(), 3);
    assert!(rows[0].current && !rows[1].current);
    assert_eq!(rows[1].title.as_deref(), Some("Tb"));
}

#[test]
fn state_volume_and_snapshot_sync() {
    let mut vm = loaded();
    vm.apply(&Event::State(PlaybackState::Playing));
    assert!(vm.is_playing());
    vm.apply(&Event::Volume(0.4));
    assert!((vm.volume - 0.4).abs() < 1e-6);
    vm.apply(&Event::EndOfQueue);
    assert_eq!(vm.state, PlaybackState::Stopped);
    assert_eq!(vm.position, Duration::ZERO);

    let snap = EngineSnapshot {
        state: PlaybackState::Paused,
        index: Some(1),
        queue: vec!["p".into(), "q".into()],
        queue_qids: vec![7, 8],
        current_qid: Some(8),
        position: ms(5_000),
        duration: ms(60_000),
        live: false,
        volume: 0.7,
        ..Default::default()
    };
    vm.apply_snapshot(&snap);
    assert_eq!(vm.current_id(), Some("q"));
    assert_eq!(vm.position, ms(5_000));
    assert_eq!(vm.queue_rows().len(), 1);
}

#[test]
fn queue_changed_keeps_current_track_after_edits() {
    let mut vm = loaded();
    vm.apply(&Event::TrackChanged { index: 1, id: "b".into(), duration: ms(1), live: false });
    // Se quita una pista anterior a la actual: el índice sigue a la pista, no al número.
    vm.apply(&Event::QueueChanged(vec!["b".into(), "c".into()]));
    assert_eq!(vm.current_id(), Some("b"));
    assert_eq!(vm.queue_rows().iter().position(|r| r.current), Some(0));
}

fn big_queue(n: usize) -> PlayerVm {
    let mut vm = PlayerVm::default();
    let ids: Vec<String> = (0..n).map(|i| format!("id{i}")).collect();
    vm.apply(&Event::QueueChanged(ids));
    vm.apply(&Event::TrackChanged { index: 0, id: "id0".into(), duration: ms(200_000), live: false });
    vm
}

#[test]
fn big_queue_requests_only_current_and_next() {
    let mut vm = big_queue(2000);
    let ids = vm.take_unknown(vm.current_and_next_ids());
    assert_eq!(ids, vec!["id0".to_string(), "id1".to_string()]);
    // Un nuevo QueueChanged de 2000 ids no vuelve a pedir lo que ya está en vuelo.
    vm.apply(&Event::QueueChanged((0..2000).map(|i| format!("id{i}")).collect()));
    assert!(vm.take_unknown(vm.current_and_next_ids()).is_empty());
}

#[test]
fn visible_rows_are_requested_once_and_repeats_are_deduplicated() {
    let mut vm = big_queue(2000);
    let first = vm.take_unknown(vm.ids_in(0..20));
    assert_eq!(first.len(), 20);
    // Mismo rango y ids repetidos: nada nuevo.
    assert!(vm.take_unknown(vm.ids_in(0..20)).is_empty());
    assert!(vm.take_unknown(["id3", "id3", "id4"]).is_empty());
    // Rango que se solapa: solo los nuevos, sin repetidos.
    let more = vm.take_unknown(vm.ids_in(10..30).into_iter().chain(["id25".to_string()]));
    assert_eq!(more.len(), 10);
    // Fuera de rango no revienta.
    assert!(vm.ids_in(1990..5000).len() == 10);
    assert!(vm.ids_in(3000..4000).is_empty());
}

#[test]
fn meta_for_ids_leaving_the_queue_is_pruned() {
    let mut vm = big_queue(50);
    let asked = vm.take_unknown(vm.ids_in(0..10));
    let got = asked.iter().map(|i| (i.clone(), meta(i))).collect();
    assert_eq!(vm.apply_meta(&asked, got).len(), 10);
    assert_eq!(vm.meta_len(), 10);
    // Quedan solo id5..id9 en la cola.
    vm.apply(&Event::QueueChanged((5..10).map(|i| format!("id{i}")).collect()));
    assert_eq!(vm.meta_len(), 5);
    // Una respuesta tardía de un id fuera de la cola se ignora y los ids sin datos se liberan.
    let late = vm.take_unknown(["id9", "id40"]);
    assert_eq!(late, vec!["id40".to_string()]);
    assert!(vm.apply_meta(&late, [("id40".to_string(), meta("id40"))].into()).is_empty());
    assert_eq!(vm.meta_len(), 5);
    assert_eq!(vm.take_unknown(["id40"]), vec!["id40".to_string()], "liberado tras la respuesta");
}

#[test]
fn seek_debounce_emits_single_seek_with_last_value() {
    let vm = loaded();
    let mut d = SeekDebounce::new(ms(200));
    assert!(!d.is_pending());
    d.change(0.1, ms(0));
    d.change(0.3, ms(50));
    d.change(0.5, ms(120));
    assert!(d.is_pending());
    assert_eq!(d.poll(ms(250)), None, "aún dentro de la ventana desde el último cambio");
    let f = d.poll(ms(320)).expect("vence 200 ms tras el último cambio");
    assert_eq!(vm.seek(f), Some(Command::Seek(ms(100_000))));
    assert!(!d.is_pending());
    assert_eq!(d.poll(ms(900)), None);
}

#[test]
fn meta_row_updates_devuelve_filas_nuevas_solo_de_los_ids_con_metadatos() {
    let mut vm = loaded();
    let shown = vm.queue_rows();
    assert!(shown[1].title.is_none());
    vm.set_meta(meta("b"));
    let ups = vm.meta_row_updates(&shown, &["b".to_string()]);
    assert_eq!(ups.len(), 1);
    assert_eq!(ups[0].0, 1);
    assert_eq!(ups[0].1.title.as_deref(), Some("Tb"));
    // Un id sin relación no genera cambios.
    assert!(vm.meta_row_updates(&shown, &["zzz".to_string()]).is_empty());
}

#[test]
fn current_row_updates_solo_cambia_las_filas_con_marca_distinta() {
    let mut vm = loaded();
    let shown = vm.queue_rows();
    assert!(vm.current_row_updates(&shown).is_empty());
    vm.apply(&Event::TrackChanged { index: 1, id: "b".into(), duration: ms(1000), live: false });
    let ups = vm.current_row_updates(&shown);
    let idx: Vec<_> = ups.iter().map(|(i, r)| (*i, r.current)).collect();
    assert_eq!(idx, vec![(0, false), (1, true)]);
}

#[test]
fn volume_step_moves_one_percent() {
    let mut vm = PlayerVm::default();
    vm.volume = 0.72;
    assert_eq!(vm.volume_step(1), Command::SetVolume(0.73));
    assert_eq!(vm.volume_step(-1), Command::SetVolume(0.71));
}

#[test]
fn volume_step_clamps() {
    let mut vm = PlayerVm::default();
    vm.volume = 1.0;
    assert_eq!(vm.volume_step(1), Command::SetVolume(1.0));
    vm.volume = 0.0;
    assert_eq!(vm.volume_step(-1), Command::SetVolume(0.0));
}

#[test]
fn volume_step_rounds_first() {
    let mut vm = PlayerVm::default();
    vm.volume = 0.725; // el resultado debe ser múltiplo exacto de 1 %
    let Command::SetVolume(v) = vm.volume_step(-1) else { panic!() };
    assert!(((v * 100.0).round() - v * 100.0).abs() < 1e-4);
}

#[test]
fn volume_pct_and_nan() {
    let mut vm = PlayerVm::default();
    vm.volume = 0.72;
    assert_eq!(vm.volume_pct(), 72);
    vm.volume = f32::NAN;
    assert_eq!(vm.volume_pct(), 0);
}

#[test]
fn queue_rows_empieza_en_la_actual() {
    let mut vm = loaded();
    vm.apply(&Event::TrackChanged { index: 1, id: "b".into(), duration: ms(1), live: false });
    let rows = vm.queue_rows();
    assert_eq!(rows.iter().map(|r| (r.index, r.id.as_str(), r.current)).collect::<Vec<_>>(), vec![(1, "b", true), (2, "c", false)]);
}

#[test]
fn queue_rows_sin_indice_muestra_todo() {
    let mut vm = PlayerVm::default();
    vm.apply(&Event::QueueChanged(vec!["a".into(), "b".into(), "c".into()]));
    assert_eq!(vm.queue_rows().len(), 3);
}

#[test]
fn play_at_usa_indice_absoluto() {
    let mut vm = loaded();
    vm.apply(&Event::TrackChanged { index: 1, id: "b".into(), duration: ms(1), live: false });
    let row = &vm.queue_rows()[1]; // «c», posición 1 en la lista, índice 2 en la cola
    assert_eq!(vm.play_at(row.index), Some(Command::Load { queue: vec!["a".into(), "b".into(), "c".into()], start: 2 }));
}

#[test]
fn meta_row_updates_con_lista_recortada() {
    let mut vm = loaded();
    vm.apply(&Event::TrackChanged { index: 1, id: "b".into(), duration: ms(1), live: false });
    let shown = vm.queue_rows(); // [b, c]
    vm.set_meta(meta("c"));
    let ups = vm.meta_row_updates(&shown, &["c".to_string()]);
    assert_eq!(ups.len(), 1);
    assert_eq!((ups[0].0, ups[0].1.index, ups[0].1.title.as_deref()), (1, 2, Some("Tc")));
}

#[test]
fn current_row_updates_con_lista_recortada() {
    let mut vm = loaded();
    vm.apply(&Event::TrackChanged { index: 1, id: "b".into(), duration: ms(1), live: false });
    let shown = vm.queue_rows(); // [b*, c]
    assert!(vm.current_row_updates(&shown).is_empty());
}

#[test]
fn trim_avanzar_uno() {
    let mut vm = loaded();
    let shown = vm.queue_rows(); // [a*, b, c]
    vm.apply(&Event::TrackChanged { index: 1, id: "b".into(), duration: ms(1), live: false });
    assert_eq!(vm.rows_to_trim(&shown), Some(1));
}

#[test]
fn trim_avanzar_varios() {
    let mut vm = loaded();
    let shown = vm.queue_rows();
    vm.apply(&Event::TrackChanged { index: 2, id: "c".into(), duration: ms(1), live: false });
    assert_eq!(vm.rows_to_trim(&shown), Some(2));
}

#[test]
fn trim_retroceder_pide_refresco() {
    let mut vm = loaded();
    vm.apply(&Event::TrackChanged { index: 2, id: "c".into(), duration: ms(1), live: false });
    let shown = vm.queue_rows(); // [c]
    vm.apply(&Event::TrackChanged { index: 1, id: "b".into(), duration: ms(1), live: false });
    assert_eq!(vm.rows_to_trim(&shown), None);
    assert_eq!(vm.rows_to_trim(&[]), None);
}

#[test]
fn fin_de_cola_deja_la_ultima() {
    let mut vm = loaded();
    vm.apply(&Event::TrackChanged { index: 2, id: "c".into(), duration: ms(1), live: false });
    vm.apply(&Event::EndOfQueue);
    let rows = vm.queue_rows();
    assert_eq!(rows.len(), 1);
    assert!(rows[0].current && rows[0].id == "c");
}

#[test]
fn remaining_after_current_counts_songs_ahead() {
    let mut vm = PlayerVm::default();
    assert_eq!(vm.remaining_after_current(), 0);
    vm.apply(&Event::QueueChanged(vec!["a".into(), "b".into(), "c".into()]));
    assert_eq!(vm.remaining_after_current(), 3, "sin pista actual: toda la cola");
    vm.apply(&Event::TrackChanged { index: 0, id: "a".into(), duration: ms(1), live: false });
    assert_eq!(vm.remaining_after_current(), 2);
    vm.apply(&Event::TrackChanged { index: 2, id: "c".into(), duration: ms(1), live: false });
    assert_eq!(vm.remaining_after_current(), 0);
}

#[test]
fn repeat_cycles_off_all_one_off() {
    use app::vm::player::next_repeat;
    use player::RepeatMode::*;
    assert_eq!(next_repeat(Off), All);
    assert_eq!(next_repeat(All), One);
    assert_eq!(next_repeat(One), Off);
}

#[test]
fn modes_events_and_snapshot_are_stored() {
    use player::RepeatMode;
    let mut vm = PlayerVm::default();
    assert!(!vm.shuffle);
    assert_eq!(vm.repeat, RepeatMode::Off);
    vm.apply(&Event::Shuffle(true));
    vm.apply(&Event::Repeat(RepeatMode::One));
    assert!(vm.shuffle);
    assert_eq!(vm.repeat, RepeatMode::One);
    let snap = EngineSnapshot { shuffle: false, repeat: RepeatMode::All, ..Default::default() };
    vm.apply_snapshot(&snap);
    assert!(!vm.shuffle);
    assert_eq!(vm.repeat, RepeatMode::All);
}

#[test]
fn mode_intents() {
    use player::RepeatMode;
    let mut vm = PlayerVm::default();
    assert_eq!(vm.intent_toggle_shuffle(), Command::SetShuffle(true));
    assert_eq!(vm.intent_cycle_repeat(), Command::SetRepeat(RepeatMode::All));
    vm.apply(&Event::Shuffle(true));
    vm.apply(&Event::Repeat(RepeatMode::One));
    assert_eq!(vm.intent_toggle_shuffle(), Command::SetShuffle(false));
    assert_eq!(vm.intent_cycle_repeat(), Command::SetRepeat(RepeatMode::Off));
}
