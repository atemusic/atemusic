//! Contrato de la salida de audio que usa el motor.

use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use crate::output::OutputError;

/// Fallo de `AudioSink::write` con el progreso parcial.
#[derive(Debug)]
pub struct WriteError {
    /// Frames (no muestras) encolados antes del fallo.
    pub written_frames: usize,
    pub error: OutputError,
}

impl std::fmt::Display for WriteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.error.fmt(f)
    }
}

impl std::error::Error for WriteError {}

pub trait AudioSink: Send {
    /// Prepara la salida para `sample_rate`/`channels`. Si cambian, recrea el stream;
    /// si no, equivale a un `flush`.
    fn configure(&mut self, sample_rate: u32, channels: u16) -> Result<(), OutputError>;
    /// Encola PCM f32 entrelazado. Bloquea mientras el buffer esté lleno, pero como
    /// mucho 2 s sin que avance `played_frames`; después devuelve `OutputError::Stalled`.
    /// En caso de error informa de los frames que sí se encolaron (`WriteError::written_frames`)
    /// para que quien llama no los repita al reintentar.
    fn write(&mut self, pcm: &[f32]) -> Result<(), WriteError>;
    /// Descarta lo pendiente y pone `played_frames` a 0.
    fn flush(&mut self);
    fn pause(&mut self);
    fn resume(&mut self);
    fn set_volume(&mut self, v: f32);
    /// Frames realmente consumidos por PipeWire desde el último `configure` o `flush`.
    fn played_frames(&self) -> u64;
    /// Recibe un flag que, al activarse, debe sacar a `write` de cualquier espera
    /// devolviendo `OutputError::Interrupted`. Lo llama el motor al arrancar.
    fn set_interrupt(&mut self, _flag: Arc<AtomicBool>) {}
}
