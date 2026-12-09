//! Aleatorio y repetir persistidos entre ejecuciones (fichero de texto `clave=valor`).
use std::path::Path;

use player::RepeatMode;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Modes {
    pub shuffle: bool,
    pub repeat: RepeatMode,
}

fn repeat_name(m: RepeatMode) -> &'static str {
    match m {
        RepeatMode::Off => "off",
        RepeatMode::All => "all",
        RepeatMode::One => "one",
    }
}

fn parse(text: &str) -> Modes {
    let mut m = Modes::default();
    for line in text.lines() {
        match line.trim().split_once('=') {
            Some(("shuffle", v)) => m.shuffle = v.trim() == "1",
            Some(("repeat", v)) => {
                m.repeat = match v.trim() {
                    "all" => RepeatMode::All,
                    "one" => RepeatMode::One,
                    _ => RepeatMode::Off,
                }
            }
            _ => {}
        }
    }
    m
}

/// Lee los modos guardados. Ausente o ilegible → `None`; un valor desconocido toma su defecto.
pub fn load(path: &Path) -> Option<Modes> {
    let text = std::fs::read_to_string(path).ok()?;
    text.lines().any(|l| l.trim().starts_with("shuffle=") || l.trim().starts_with("repeat=")).then(|| parse(&text))
}

/// Guarda los modos de forma atómica (temporal + rename). Los errores de E/S se ignoran.
pub fn save(path: &Path, m: Modes) {
    let _ = try_save(path, m);
}

fn try_save(path: &Path, m: Modes) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, format!("shuffle={}\nrepeat={}\n", u8::from(m.shuffle), repeat_name(m.repeat)))?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// Guarda los modos en un hilo propio (nunca en el de GTK), sin repetir el último valor.
pub struct ModesSaver {
    last: std::cell::Cell<Option<Modes>>,
    tx: Option<std::sync::mpsc::Sender<Modes>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl ModesSaver {
    /// `last`: valor ya guardado en disco (para no reescribirlo).
    pub fn new(path: std::path::PathBuf, last: Option<Modes>) -> Self {
        let (tx, rx) = std::sync::mpsc::channel::<Modes>();
        let thread = std::thread::Builder::new()
            .name("atemusic-modes".into())
            .spawn(move || {
                while let Ok(mut m) = rx.recv() {
                    while let Ok(n) = rx.try_recv() {
                        m = n;
                    }
                    save(&path, m);
                }
            })
            .ok();
        Self { last: std::cell::Cell::new(last), tx: thread.is_some().then_some(tx), thread }
    }

    /// Registra los modos del motor; escribe solo si difieren de los últimos guardados.
    pub fn observe(&self, m: Modes) {
        if self.last.get() == Some(m) {
            return;
        }
        self.last.set(Some(m));
        if let Some(tx) = &self.tx {
            let _ = tx.send(m);
        }
    }
}

impl Drop for ModesSaver {
    fn drop(&mut self) {
        self.tx.take();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
