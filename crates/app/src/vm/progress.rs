//! Seguimiento (lógica pura) del progreso de escucha de episodios.
use std::time::{Duration, Instant};

use player::engine::{Event, PlaybackState};
use podcasts::model::{episode_of, Progress};
use podcasts::rules::resume_position;

/// Cada cuánto se guarda la posición mientras suena.
const SAVE_EVERY: Duration = Duration::from_secs(10);
/// Si al cambiar de pista faltaban menos de esto, se considera que acabó sola.
const ENDED_WITHIN: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, PartialEq)]
pub struct Save {
    pub episode_id: String,
    pub position: Duration,
    pub duration: Option<Duration>,
}

struct Current {
    episode_id: String,
    duration: Duration,
    /// `None` hasta el primer `Position`/`Seeked`: sin posición conocida no se guarda nada.
    position: Option<Duration>,
    last_save: Instant,
}

impl Current {
    fn save(&self) -> Option<Save> {
        Some(Save {
            episode_id: self.episode_id.clone(),
            position: self.position?,
            duration: Some(self.duration).filter(|d| !d.is_zero()),
        })
    }

    /// Guardado al dejar la pista: si acabó sola, la posición es su duración.
    fn save_on_leave(&self) -> Option<Save> {
        let mut s = self.save()?;
        if !self.duration.is_zero() && self.duration.saturating_sub(s.position) < ENDED_WITHIN {
            s.position = self.duration;
        }
        Some(s)
    }
}

#[derive(Default)]
pub struct ProgressTracker {
    current: Option<Current>,
}

impl ProgressTracker {
    pub fn on_event(&mut self, ev: &Event, now: Instant) -> Vec<Save> {
        match ev {
            Event::TrackChanged { id, duration, .. } => {
                let prev = self.current.take().and_then(|c| c.save_on_leave());
                self.current = episode_of(id).map(|ep| Current {
                    episode_id: ep.to_owned(),
                    duration: *duration,
                    position: None,
                    last_save: now,
                });
                prev.into_iter().collect()
            }
            Event::EndOfQueue => self.current.take().and_then(|c| c.save_on_leave()).into_iter().collect(),
            Event::Position(p) => match self.current.as_mut() {
                Some(c) => {
                    c.position = Some(*p);
                    if now.duration_since(c.last_save) >= SAVE_EVERY {
                        c.last_save = now;
                        c.save().into_iter().collect()
                    } else {
                        Vec::new()
                    }
                }
                None => Vec::new(),
            },
            Event::Seeked(p) => {
                if let Some(c) = self.current.as_mut() {
                    c.position = Some(*p);
                }
                Vec::new()
            }
            Event::State(PlaybackState::Paused) => match self.current.as_mut() {
                Some(c) => {
                    c.last_save = now;
                    c.save().into_iter().collect()
                }
                None => Vec::new(),
            },
            _ => Vec::new(),
        }
    }

    /// Último estado conocido de la pista actual, para guardar al cerrar.
    pub fn on_shutdown(&self) -> Option<Save> {
        self.current.as_ref().and_then(Current::save)
    }
}

/// Duración a la que hay que saltar al arrancar un episodio con ese progreso, si hace falta.
pub fn seek_target(p: &Progress) -> Option<Duration> {
    Some(resume_position(p)).filter(|d| !d.is_zero())
}

/// Decide si un `TrackChanged` de episodio necesita un `Seek` a la posición guardada.
/// `play_episode` carga con `LoadAt` (ya posicionado) y lo anota con `expect_positioned`;
/// el resto de arranques (continuación, cola, Next/Previous, Stop → Play) empiezan en 0.
#[derive(Default)]
pub struct ResumeGate {
    positioned: Option<String>,
}

impl ResumeGate {
    pub fn expect_positioned(&mut self, episode_id: &str) {
        self.positioned = Some(episode_id.to_owned());
    }

    /// Devuelve el id del episodio cuyo progreso hay que consultar, o `None`.
    pub fn on_track_changed(&mut self, track_id: &str) -> Option<String> {
        let ep = episode_of(track_id)?;
        let skip = self.positioned.take().as_deref() == Some(ep);
        (!skip).then(|| ep.to_owned())
    }
}
