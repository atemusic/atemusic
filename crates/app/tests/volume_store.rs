use app::volume_store::{load, save};

#[test]
fn roundtrip() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("volume");
    save(&p, 0.1);
    assert_eq!(load(&p), Some(0.1));
}

#[test]
fn missing_file_is_none() {
    let d = tempfile::tempdir().unwrap();
    assert_eq!(load(&d.path().join("volume")), None);
}

#[test]
fn garbage_is_none() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("volume");
    std::fs::write(&p, "hola").unwrap();
    assert_eq!(load(&p), None);
    std::fs::write(&p, [0xff, 0xfe]).unwrap();
    assert_eq!(load(&p), None);
}

#[test]
fn nan_and_inf_are_none() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("volume");
    std::fs::write(&p, "NaN").unwrap();
    assert_eq!(load(&p), None);
    std::fs::write(&p, "inf").unwrap();
    assert_eq!(load(&p), None);
}

#[test]
fn out_of_range_is_clamped() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("volume");
    std::fs::write(&p, "3.5\n").unwrap();
    assert_eq!(load(&p), Some(1.0));
    std::fs::write(&p, "-2").unwrap();
    assert_eq!(load(&p), Some(0.0));
}

#[test]
fn save_creates_parent_dir_and_leaves_no_temp() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("a/b/volume");
    save(&p, 0.5);
    assert_eq!(load(&p), Some(0.5));
    assert_eq!(std::fs::read_dir(p.parent().unwrap()).unwrap().count(), 1);
}

#[test]
fn saver_writes_last_value_and_skips_unchanged() {
    use app::volume_store::VolumeSaver;
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("volume");
    save(&p, 0.3);
    let mtime = std::fs::metadata(&p).unwrap().modified().unwrap();
    {
        let s = VolumeSaver::new(p.clone(), load(&p));
        s.observe(0.3); // igual al guardado: no escribe
    } // drop: espera al hilo
    assert_eq!(std::fs::metadata(&p).unwrap().modified().unwrap(), mtime);
    {
        let s = VolumeSaver::new(p.clone(), load(&p));
        for v in [0.9, 0.8, 0.2] {
            s.observe(v);
        }
    }
    assert_eq!(load(&p), Some(0.2));
}
