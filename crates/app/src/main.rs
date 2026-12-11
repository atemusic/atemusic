use std::path::Path;
use std::time::{Duration, Instant};

use app::app::{App, Args, APP_ID};
use app::desktop_install;
use app::tr::{tr, tr_args, Arg};
use app::measure::Sampler;
use relm4::RelmApp;

/// `--measure N`: muestrea RSS y CPU cada segundo durante N segundos, escribe
/// `measure.csv` en el directorio de trabajo, imprime el resumen y termina el proceso.
fn start_measure(secs: u64) {
    std::thread::spawn(move || {
        let mut sampler = Sampler::new(Some(Path::new("measure.csv")));
        let end = Instant::now() + Duration::from_secs(secs);
        while Instant::now() < end {
            std::thread::sleep(Duration::from_secs(1));
            sampler.sample();
        }
        print!("{}", sampler.summary());
        std::process::exit(0);
    });
}

/// `--install`: solo dentro de una AppImage (`$APPIMAGE`). Devuelve el código de salida.
fn run_install() -> i32 {
    let Some(appimage) = std::env::var_os("APPIMAGE").filter(|v| !v.is_empty()) else {
        eprintln!("{}", tr("install-not-appimage"));
        return 2;
    };
    let Some(home) = std::env::var_os("HOME") else {
        eprintln!("{}", tr_args("install-failed", &[("detail", Arg::Str("HOME"))]));
        return 1;
    };
    let home = Path::new(&home);
    match desktop_install::install(home, Path::new(&appimage)) {
        Ok(()) => {
            refresh_caches(home);
            println!("{}", tr("install-done"));
            0
        }
        Err(e) => {
            eprintln!("{}", tr_args("install-failed", &[("detail", Arg::Str(&e.to_string()))]));
            1
        }
    }
}

/// `--uninstall`: quita la entrada del menú y el icono.
fn run_uninstall() -> i32 {
    let Some(home) = std::env::var_os("HOME") else {
        eprintln!("{}", tr_args("install-failed", &[("detail", Arg::Str("HOME"))]));
        return 1;
    };
    match desktop_install::uninstall(Path::new(&home)) {
        Ok(()) => {
            println!("{}", tr("uninstall-done"));
            0
        }
        Err(e) => {
            eprintln!("{}", tr_args("install-failed", &[("detail", Arg::Str(&e.to_string()))]));
            1
        }
    }
}

/// Primer arranque desde la AppImage: crea la entrada de menú y el icono (ver `desktop_install::ensure_installed`).
/// Solo si es la AppImage propia (build de CI y ejecutable dentro del `$APPDIR` montado); los fallos se ignoran.
fn auto_install() {
    let (Some(appimage), Some(home)) = (std::env::var_os("APPIMAGE"), std::env::var_os("HOME")) else { return };
    let appdir = std::env::var_os("APPDIR").map(std::path::PathBuf::from);
    let Ok(exe) = std::env::current_exe() else { return };
    let has_tag = app::build_info::current().tag.is_some();
    if !app::views::update::is_own_appimage(Path::new(&appimage), appdir.as_deref(), &exe, has_tag) {
        return;
    }
    if let Ok(true) = desktop_install::ensure_installed(Path::new(&home), Path::new(&appimage)) {
        refresh_caches(Path::new(&home));
    }
}

/// Refresca las cachés del menú y de iconos del usuario si las herramientas existen; sus errores no importan.
/// Una `icon-theme.cache` vieja haría que GTK/GNOME no vieran los iconos nuevos (rueda dentada).
fn refresh_caches(home: &Path) {
    let _ = std::process::Command::new("update-desktop-database")
        .arg(home.join(".local/share/applications"))
        .status();
    let theme = home.join(".local/share/icons/hicolor");
    if theme.join("icon-theme.cache").exists() {
        let _ = std::process::Command::new("gtk-update-icon-cache").args(["-q", "-t", "-f"]).arg(&theme).status();
    }
}

fn main() {
    let argv: Vec<String> = std::env::args().collect();
    let no_keyring = argv.iter().any(|a| a == "--no-keyring");
    // El renderer se fija antes de cualquier hilo (--measure lanza uno) y de GTK.
    if let Some(h) = std::env::var_os("HOME") {
        app::renderer_store::apply_at_startup(Path::new(&h));
    }
    if let Some(i) = argv.iter().position(|a| a == "--measure") {
        match argv.get(i + 1).and_then(|v| v.parse::<u64>().ok()) {
            Some(secs) if secs > 0 => start_measure(secs),
            _ => {
                eprintln!("uso: atemusic --measure <SEGUNDOS>");
                std::process::exit(2);
            }
        }
    }
    // El idioma se decide al arrancar el proceso, antes de construir la ventana.
    let lang = std::env::var_os("HOME")
        .map(|h| app::language_store::startup_language(Path::new(&h)))
        .unwrap_or(i18n::Lang::En);
    i18n::init(lang);
    if argv.iter().any(|a| a == "--install") {
        std::process::exit(run_install());
    }
    if argv.iter().any(|a| a == "--uninstall") {
        std::process::exit(run_uninstall());
    }
    auto_install();
    // GTK no debe ver nuestras opciones.
    let relm = RelmApp::new(APP_ID).with_args(vec![argv.first().cloned().unwrap_or_else(|| "atemusic".into())]);
    relm.run::<App>(Args { no_keyring });
    // Actualización instalada: la app ya se cerró con normalidad; se arranca la versión nueva.
    if let Some(appimage) = app::update::take_relaunch() {
        let err = app::update::exec_relaunch(&appimage);
        eprintln!("no se pudo relanzar {}: {err}", appimage.display());
        std::process::exit(1);
    }
}
