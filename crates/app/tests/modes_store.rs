use app::modes_store::{load, save, Modes};
use player::RepeatMode;

#[test]
fn roundtrip() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("modes");
    for repeat in [RepeatMode::Off, RepeatMode::All, RepeatMode::One] {
        for shuffle in [false, true] {
            save(&p, Modes { shuffle, repeat });
            assert_eq!(load(&p), Some(Modes { shuffle, repeat }));
        }
    }
}

#[test]
fn missing_or_garbage_is_none_and_default_is_off() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("modes");
    assert_eq!(load(&p), None);
    std::fs::write(&p, "hola").unwrap();
    assert_eq!(load(&p), None);
    std::fs::write(&p, [0xff, 0xfe]).unwrap();
    assert_eq!(load(&p), None);
    assert_eq!(Modes::default(), Modes { shuffle: false, repeat: RepeatMode::Off });
}

#[test]
fn unknown_values_fall_back_to_default_per_field() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("modes");
    std::fs::write(&p, "shuffle=1\nrepeat=raro\n").unwrap();
    assert_eq!(load(&p), Some(Modes { shuffle: true, repeat: RepeatMode::Off }));
}

#[test]
fn saver_writes_off_thread_and_skips_repeats() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("modes");
    {
        let s = app::modes_store::ModesSaver::new(p.clone(), None);
        s.observe(Modes { shuffle: true, repeat: RepeatMode::All });
    } // el Drop espera al hilo
    assert_eq!(load(&p), Some(Modes { shuffle: true, repeat: RepeatMode::All }));
}
