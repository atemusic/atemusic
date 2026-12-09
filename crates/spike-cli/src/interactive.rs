//! Bucle interactivo: teclas, línea de estado y medición opcional.
use std::io::{IsTerminal, Write};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use crossterm::event::{self, Event as TermEvent, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use crossterm::terminal;
use player::engine::{Command, EngineHandle, Event, PlaybackState};

use crate::measure::Sampler;

const SEEK_STEP: Duration = Duration::from_secs(10);
const VOLUME_STEP: f32 = 0.1;
const SAMPLE_EVERY: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {
    TogglePause,
    Next,
    Previous,
    SeekBack,
    SeekForward,
    VolumeUp,
    VolumeDown,
    Quit,
}

pub fn key_to_action(k: KeyEvent) -> Option<Action> {
    if k.kind == KeyEventKind::Release {
        return None;
    }
    if k.modifiers.contains(KeyModifiers::CONTROL) && k.code == KeyCode::Char('c') {
        return Some(Action::Quit);
    }
    match k.code {
        KeyCode::Char(' ') => Some(Action::TogglePause),
        KeyCode::Char('n') => Some(Action::Next),
        KeyCode::Char('p') => Some(Action::Previous),
        KeyCode::Left => Some(Action::SeekBack),
        KeyCode::Right => Some(Action::SeekForward),
        KeyCode::Char('+') | KeyCode::Char('=') => Some(Action::VolumeUp),
        KeyCode::Char('-') => Some(Action::VolumeDown),
        KeyCode::Char('q') => Some(Action::Quit),
        _ => None,
    }
}

/// Estado mostrado en la línea de estado.
#[derive(Debug, Clone)]
pub struct View {
    pub queue_len: usize,
    pub index: usize,
    pub id: String,
    pub pos: Duration,
    pub duration: Duration,
    pub state: PlaybackState,
    pub volume: f32,
}

impl Default for View {
    fn default() -> Self {
        View {
            queue_len: 0,
            index: 0,
            id: String::new(),
            pos: Duration::ZERO,
            duration: Duration::ZERO,
            state: PlaybackState::Stopped,
            volume: 1.0,
        }
    }
}

fn mmss(d: Duration) -> String {
    let s = d.as_secs();
    format!("{:02}:{:02}", s / 60, s % 60)
}

pub fn status_line(v: &View) -> String {
    let st = match v.state {
        PlaybackState::Stopped => "Stopped",
        PlaybackState::Buffering => "Buffering",
        PlaybackState::Playing => "Playing",
        PlaybackState::Paused => "Paused",
    };
    format!(
        "[{}/{}] {}  {}/{}  {}  vol {}%",
        if v.queue_len == 0 { 0 } else { v.index + 1 },
        v.queue_len,
        v.id,
        mmss(v.pos),
        mmss(v.duration),
        st,
        (v.volume * 100.0).round() as i32
    )
}

pub fn seek_target(pos: Duration, forward: bool) -> Duration {
    if forward {
        pos + SEEK_STEP
    } else {
        pos.saturating_sub(SEEK_STEP)
    }
}

pub fn step_volume(v: f32, up: bool) -> f32 {
    let n = if up { v + VOLUME_STEP } else { v - VOLUME_STEP };
    ((n * 10.0).round() / 10.0).clamp(0.0, 1.0)
}

/// Deja la terminal como estaba al soltarse, también durante un pánico.
struct TermGuard;

impl TermGuard {
    fn enter() -> std::io::Result<TermGuard> {
        terminal::enable_raw_mode()?;
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let _ = terminal::disable_raw_mode();
            eprintln!();
            prev(info);
        }));
        Ok(TermGuard)
    }
}

impl Drop for TermGuard {
    fn drop(&mut self) {
        let _ = terminal::disable_raw_mode();
        let _ = writeln!(std::io::stdout());
    }
}

fn say(raw: bool, msg: &str) {
    let mut o = std::io::stdout();
    let nl = if raw { "\r\n" } else { "\n" };
    let _ = write!(o, "\r\x1b[2K{msg}{nl}");
    let _ = o.flush();
}

pub fn run(
    handle: EngineHandle,
    events: Receiver<Event>,
    ids: Vec<String>,
    measure: Option<u64>,
    csv: Option<&std::path::Path>,
    on_event: &mut dyn FnMut(&Event),
) -> Result<(), Box<dyn std::error::Error>> {
    let tty = std::io::stdin().is_terminal();
    let _guard = if tty { Some(TermGuard::enter()?) } else { None };
    let mut sampler = measure.map(|_| Sampler::new(csv));
    let started = Instant::now();
    let mut next_sample = started;
    let mut view = View::default();
    let has_queue = !ids.is_empty();
    if has_queue {
        handle.send(Command::Load { queue: ids, start: 0 });
    }
    let mut last_draw = Instant::now() - Duration::from_secs(1);

    'outer: loop {
        // Teclas.
        if tty {
            while event::poll(Duration::from_millis(100))? {
                if let TermEvent::Key(k) = event::read()? {
                    match key_to_action(k) {
                        Some(Action::Quit) => break 'outer,
                        Some(Action::TogglePause) => handle.send(Command::TogglePause),
                        Some(Action::Next) => handle.send(Command::Next),
                        Some(Action::Previous) => handle.send(Command::Previous),
                        Some(Action::SeekBack) => handle.send(Command::Seek(seek_target(view.pos, false))),
                        Some(Action::SeekForward) => handle.send(Command::Seek(seek_target(view.pos, true))),
                        Some(a @ (Action::VolumeUp | Action::VolumeDown)) => {
                            view.volume = step_volume(view.volume, a == Action::VolumeUp);
                            handle.send(Command::SetVolume(view.volume));
                        }
                        None => {}
                    }
                }
            }
        } else {
            std::thread::sleep(Duration::from_millis(100));
        }
        // Eventos del motor.
        while let Ok(ev) = events.try_recv() {
            on_event(&ev);
            match ev {
                Event::TrackChanged { index, id, duration, .. } => {
                    view.index = index;
                    view.id = id;
                    view.duration = duration;
                    view.pos = Duration::ZERO;
                }
                Event::Position(p) => view.pos = p,
                Event::State(s) => view.state = s,
                Event::QueueChanged(q) => view.queue_len = q.len(),
                Event::Error(e) => {
                    say(tty, &format!("error {:?} ({}): {}", e.kind, e.id.unwrap_or_else(|| "-".into()), e.message));
                }
                Event::Volume(v) => view.volume = v,
                Event::Seeked(_) => {}
                Event::StreamTitle { .. } | Event::Shuffle(_) | Event::Repeat(_) => {}
                Event::EndOfQueue => {
                    say(tty, "fin de la cola");
                    break 'outer;
                }
            }
        }
        // Medición.
        if let (Some(s), Some(total)) = (sampler.as_mut(), measure) {
            if Instant::now() >= next_sample {
                s.sample();
                next_sample += SAMPLE_EVERY;
            }
            if started.elapsed() >= Duration::from_secs(total) {
                break 'outer;
            }
        }
        // Línea de estado.
        if tty && last_draw.elapsed() >= Duration::from_millis(250) {
            let mut o = std::io::stdout();
            let _ = write!(o, "\r\x1b[2K{}", status_line(&view));
            let _ = o.flush();
            last_draw = Instant::now();
        }
    }
    // Espera al motor y a los `release` pendientes (cierran las sesiones del CDM).
    handle.shutdown_and_join();
    if let Some(mut s) = sampler {
        s.sample();
        drop(_guard);
        println!("{}", s.summary());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn k(c: KeyCode) -> KeyEvent {
        KeyEvent::new(c, KeyModifiers::NONE)
    }

    #[test]
    fn keys_map() {
        assert_eq!(key_to_action(k(KeyCode::Char(' '))), Some(Action::TogglePause));
        assert_eq!(key_to_action(k(KeyCode::Char('n'))), Some(Action::Next));
        assert_eq!(key_to_action(k(KeyCode::Char('p'))), Some(Action::Previous));
        assert_eq!(key_to_action(k(KeyCode::Left)), Some(Action::SeekBack));
        assert_eq!(key_to_action(k(KeyCode::Right)), Some(Action::SeekForward));
        assert_eq!(key_to_action(k(KeyCode::Char('+'))), Some(Action::VolumeUp));
        assert_eq!(key_to_action(k(KeyCode::Char('-'))), Some(Action::VolumeDown));
        assert_eq!(key_to_action(k(KeyCode::Char('q'))), Some(Action::Quit));
        assert_eq!(key_to_action(k(KeyCode::Char('x'))), None);
    }

    #[test]
    fn ctrl_c_quits() {
        let e = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert_eq!(key_to_action(e), Some(Action::Quit));
    }

    #[test]
    fn status() {
        let v = View {
            queue_len: 4,
            index: 1,
            id: "299".into(),
            pos: Duration::from_secs(83),
            duration: Duration::from_secs(218),
            state: PlaybackState::Playing,
            volume: 0.8,
        };
        assert_eq!(status_line(&v), "[2/4] 299  01:23/03:38  Playing  vol 80%");
    }

    #[test]
    fn seek_and_volume_bounds() {
        assert_eq!(seek_target(Duration::from_secs(4), false), Duration::ZERO);
        assert_eq!(seek_target(Duration::from_secs(4), true), Duration::from_secs(14));
        assert_eq!(step_volume(1.0, true), 1.0);
        assert_eq!(step_volume(0.05, false), 0.0);
        assert_eq!(step_volume(0.7, true), 0.8);
    }
}
