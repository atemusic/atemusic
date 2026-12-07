use crate::model::{Episode, Progress};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    All,
    Unplayed,
}

/// Escuchado: `pos ≥ 95 %` de la duración, o quedan menos de 60 s.
pub fn is_played_at(pos: Duration, duration: Duration) -> bool {
    pos.as_millis() * 100 >= duration.as_millis() * 95
        || duration.saturating_sub(pos) < Duration::from_secs(60)
}

/// Desde dónde se retoma: 0 si ya está escuchado.
pub fn resume_position(p: &Progress) -> Duration {
    if p.played {
        Duration::ZERO
    } else {
        p.position
    }
}

pub fn visible(
    eps: &[Episode],
    f: Filter,
    p: impl Fn(&str) -> Progress,
) -> Vec<&Episode> {
    eps.iter()
        .filter(|e| f == Filter::All || !p(&e.id).played)
        .collect()
}
