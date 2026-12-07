//! Recorte de priming y relleno del codificador AAC según la edit list (`edts/elst`).

use crate::fmp4::InitInfo;

/// Convierte `v` unidades de un timescale a frames de `sample_rate`.
/// `None` si el timescale es 0 o el resultado no cabe en `u64`.
fn to_frames(v: u64, sample_rate: u128, timescale: u128) -> Option<u64> {
    let r = (v as u128).checked_mul(sample_rate)?.checked_div(timescale)?;
    u64::try_from(r).ok()
}

/// Devuelve `(frames de priming a descartar, frames válidos)` a partir de la edit list.
/// Sin `edit` no hay recorte: `(0, None)`. Si no se puede calcular el final (timescale
/// de película 0), se devuelve `None` en `valid` y no se recorta el final.
pub fn trim_params(init: &InitInfo) -> (u64, Option<u64>) {
    let Some(edit) = init.edit else {
        return (0, None);
    };
    let sr = u128::from(init.sample_rate);
    let media = u64::try_from(edit.media_time).unwrap_or(0);
    let priming = to_frames(media, sr, u128::from(init.timescale)).unwrap_or(0);
    let valid = to_frames(edit.segment_duration, sr, u128::from(init.movie_timescale));
    (priming, valid)
}

/// Descarta el priming al inicio del PCM y, si hay `valid`, todo lo que pase de ese número
/// de frames de salida. Los frames son interleaved con `channels` muestras por frame.
#[derive(Debug)]
pub struct Trimmer {
    skip: u64,
    valid: Option<u64>,
    emitted: u64,
    channels: usize,
}

impl Trimmer {
    pub fn new(priming: u64, valid: Option<u64>, channels: u16) -> Self {
        Trimmer { skip: priming, valid, emitted: 0, channels: usize::from(channels.max(1)) }
    }

    /// Devuelve el subslice de `pcm` que se debe reproducir.
    pub fn push<'a>(&mut self, pcm: &'a [f32]) -> &'a [f32] {
        let ch = self.channels;
        let frames = (pcm.len() / ch) as u64;
        let skip = self.skip.min(frames);
        self.skip -= skip;
        let mut avail = frames - skip;
        if let Some(v) = self.valid {
            avail = avail.min(v.saturating_sub(self.emitted));
        }
        self.emitted = self.emitted.saturating_add(avail);
        let start = skip as usize * ch;
        let end = start + avail as usize * ch;
        pcm.get(start..end).unwrap_or(&[])
    }
}
