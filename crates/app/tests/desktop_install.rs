use std::path::Path;

use app::desktop_install::{desktop_entry, install, uninstall};

const TEMPLATE: &str = "[Desktop Entry]\nName=atemusic\nComment[fr]=Lecteur Apple Music natif\nExec=atemusic\nIcon=io.github.atemusic.Atemusic\nTerminal=false\n";

fn line<'a>(s: &'a str, prefix: &str) -> &'a str {
    s.lines().find(|l| l.starts_with(prefix)).unwrap_or_else(|| panic!("falta {prefix}"))
}

#[test]
fn exec_cita_la_ruta_con_espacios() {
    let p = Path::new("/home/u/Descargas/Mis apps/atemusic-x86_64.AppImage");
    let out = desktop_entry(TEMPLATE, p);
    assert_eq!(line(&out, "Exec="), "Exec=\"/home/u/Descargas/Mis apps/atemusic-x86_64.AppImage\"");
    assert_eq!(line(&out, "TryExec="), "TryExec=/home/u/Descargas/Mis apps/atemusic-x86_64.AppImage");
}

#[test]
fn exec_conserva_percent_u_si_la_plantilla_lo_tiene() {
    let t = TEMPLATE.replace("Exec=atemusic", "Exec=atemusic %U");
    let out = desktop_entry(&t, Path::new("/a/b.AppImage"));
    assert_eq!(line(&out, "Exec="), "Exec=\"/a/b.AppImage\" %U");
}

#[test]
fn exec_escapa_caracteres_especiales() {
    let out = desktop_entry(TEMPLATE, Path::new("/a/$x\"y`z\\w.AppImage"));
    assert_eq!(line(&out, "Exec="), "Exec=\"/a/\\$x\\\"y\\`z\\\\w.AppImage\"");
}

#[test]
fn desktop_entry_conserva_el_resto_de_lineas() {
    let out = desktop_entry(TEMPLATE, Path::new("/a/b.AppImage"));
    assert!(out.lines().any(|l| l == "Name=atemusic"));
    assert!(out.lines().any(|l| l == "Comment[fr]=Lecteur Apple Music natif"));
    assert!(out.lines().any(|l| l == "Icon=io.github.atemusic.Atemusic"));
    assert_eq!(out.lines().filter(|l| l.starts_with("Exec=")).count(), 1);
}

const DESKTOP: &str = ".local/share/applications/io.github.atemusic.Atemusic.desktop";
const ICON: &str = ".local/share/icons/hicolor/scalable/apps/io.github.atemusic.Atemusic.svg";

#[test]
fn install_crea_ambos_ficheros_y_sobrescribe_con_la_ruta_nueva() {
    let home = tempfile::tempdir().unwrap();
    install(home.path(), Path::new("/uno/atemusic.AppImage")).unwrap();
    assert!(home.path().join(ICON).is_file());
    install(home.path(), Path::new("/dos/atemusic.AppImage")).unwrap();
    let d = std::fs::read_to_string(home.path().join(DESKTOP)).unwrap();
    assert_eq!(d.lines().filter(|l| l.starts_with("Exec=")).count(), 1);
    assert!(d.contains("Exec=\"/dos/atemusic.AppImage\""));
    assert!(!d.contains("/uno/"));
}

#[test]
fn uninstall_borra_y_es_idempotente() {
    let home = tempfile::tempdir().unwrap();
    install(home.path(), Path::new("/a/b.AppImage")).unwrap();
    uninstall(home.path()).unwrap();
    assert!(!home.path().join(DESKTOP).exists());
    assert!(!home.path().join(ICON).exists());
    uninstall(home.path()).unwrap();
}

#[test]
fn ensure_installed_instala_una_vez_y_respeta_uninstall() {
    use app::desktop_install::ensure_installed;
    let home = tempfile::tempdir().unwrap();
    let img = Path::new("/a/b.AppImage");
    assert!(ensure_installed(home.path(), img).unwrap());
    assert!(home.path().join(DESKTOP).is_file());
    assert!(!ensure_installed(home.path(), img).unwrap(), "ya instalado");
    assert!(ensure_installed(home.path(), Path::new("/c/d.AppImage")).unwrap(), "ruta movida");
    uninstall(home.path()).unwrap();
    assert!(!ensure_installed(home.path(), img).unwrap(), "tras --uninstall no reinstala");
    assert!(!home.path().join(DESKTOP).exists());
    install(home.path(), img).unwrap();
    uninstall(home.path()).unwrap();
}
