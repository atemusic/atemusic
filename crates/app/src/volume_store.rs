//! Volumen persistido entre ejecuciones (fichero de texto plano).
use std::path::Path;

/// Lee el volumen guardado. Ausente, ilegible, no numérico o no finito → `None`; el resto se limita a 0..=1.
pub fn load(path: &Path) -> Option<f32> {
    let v: f32 = std::fs::read_to_string(path).ok()?.trim().parse().ok()?;
    v.is_finite().then(|| v.clamp(0.0, 1.0))
}

/// Guarda el volumen de forma atómica (temporal + rename). Los errores de E/S se ignoran.
pub fn save(path: &Path, v: f32) {
    let _ = try_save(path, v);
}

fn try_save(path: &Path, v: f32) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, v.to_string())?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// Guarda el volumen en un hilo propio (nunca en el de GTK), sin repetir el último valor y
/// fusionando ráfagas (arrastre del slider) en una sola escritura del valor más reciente.
pub struct VolumeSaver {
    last: std::cell::Cell<Option<f32>>,
    tx: Option<std::sync::mpsc::Sender<f32>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl VolumeSaver {
    /// `last`: valor ya guardado en disco (para no reescribirlo).
    pub fn new(path: std::path::PathBuf, last: Option<f32>) -> Self {
        let (tx, rx) = std::sync::mpsc::channel::<f32>();
        let thread = std::thread::Builder::new()
            .name("atemusic-volume".into())
            .spawn(move || {
                while let Ok(mut v) = rx.recv() {
                    while let Ok(n) = rx.try_recv() {
                        v = n;
                    }
                    save(&path, v);
                }
            })
            .ok();
        Self { last: std::cell::Cell::new(last), tx: thread.is_some().then_some(tx), thread }
    }

    /// Registra el volumen del motor; escribe solo si difiere del último guardado.
    pub fn observe(&self, v: f32) {
        if !v.is_finite() || self.last.get() == Some(v) {
            return;
        }
        self.last.set(Some(v));
        if let Some(tx) = &self.tx {
            let _ = tx.send(v);
        }
    }
}

impl Drop for VolumeSaver {
    fn drop(&mut self) {
        self.tx.take();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
