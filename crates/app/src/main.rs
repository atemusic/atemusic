use std::path::Path;
use std::time::{Duration, Instant};

use app::app::{App, Args, APP_ID};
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

fn main() {
    let argv: Vec<String> = std::env::args().collect();
    let no_keyring = argv.iter().any(|a| a == "--no-keyring");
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
    // GTK no debe ver nuestras opciones.
    let relm = RelmApp::new(APP_ID).with_args(vec![argv.first().cloned().unwrap_or_else(|| "atemusic".into())]);
    relm.run::<App>(Args { no_keyring });
}
