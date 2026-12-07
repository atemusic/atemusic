use app::language_store::*;
use i18n::Lang;

#[test]
fn guardar_y_cargar_la_eleccion_manual() {
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("sub").join("language");
    save_manual(&f, Some(Lang::Ru));
    assert_eq!(load_manual(&f), Some(Lang::Ru));
    save_manual(&f, None);
    assert!(!f.exists());
    assert_eq!(load_manual(&f), None);
}

#[test]
fn contenido_corrupto_cuenta_como_automatico() {
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("language");
    assert_eq!(load_manual(&f), None); // ausente
    for (bytes, want) in [
        (&b"ES\n"[..], Some(Lang::Es)),
        (b"xx", None),
        (b"", None),
        (b"\xff\xfe\x00\x80", None),
    ] {
        std::fs::write(&f, bytes).unwrap();
        assert_eq!(load_manual(&f), want, "{bytes:?}");
    }
}

#[test]
fn etiqueta_de_la_cuenta() {
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("account-language");
    assert_eq!(load_account_tag(&f), None);
    save_account_tag(&f, "es-ES");
    assert_eq!(load_account_tag(&f).as_deref(), Some("es-ES"));
    std::fs::write(&f, " \n").unwrap();
    assert_eq!(load_account_tag(&f), None);
}

#[test]
fn rutas_bajo_el_directorio_de_datos() {
    let h = std::path::Path::new("/h");
    assert_eq!(language_file(h), h.join(".local/share/atemusic/language"));
    assert_eq!(account_language_file(h), h.join(".local/share/atemusic/account-language"));
}
