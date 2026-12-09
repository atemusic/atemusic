//! Conversiones puras entre el estado del motor y los tipos de MPRIS.

use crate::TrackInfo;
use player::engine::{EngineSnapshot, PlaybackState, RepeatMode};
use zbus::zvariant::{ObjectPath, OwnedValue, Value};

pub const NO_TRACK: &str = "/org/mpris/MediaPlayer2/TrackList/NoTrack";

pub fn playback_status(s: PlaybackState) -> &'static str {
    match s {
        PlaybackState::Playing | PlaybackState::Buffering => "Playing",
        PlaybackState::Paused => "Paused",
        PlaybackState::Stopped => "Stopped",
    }
}

/// `LoopStatus` de MPRIS para un modo de repetición.
pub fn loop_status(m: RepeatMode) -> &'static str {
    match m {
        RepeatMode::Off => "None",
        RepeatMode::All => "Playlist",
        RepeatMode::One => "Track",
    }
}

/// Inversa de `loop_status`; los valores desconocidos dan `None`.
pub fn parse_loop_status(s: &str) -> Option<RepeatMode> {
    match s {
        "None" => Some(RepeatMode::Off),
        "Playlist" => Some(RepeatMode::All),
        "Track" => Some(RepeatMode::One),
        _ => None,
    }
}

/// `/org/atemusic/track/<qid>`: el id estable de la entrada de la cola, de modo que
/// una canción repetida tiene ids distintos y mover entradas no cambia el de la actual.
pub fn track_path(qid: u64) -> String {
    format!("/org/atemusic/track/{qid}")
}

/// Ruta de la pista actual, si la hay.
pub fn current_track_path(s: &EngineSnapshot) -> Option<String> {
    s.index?;
    s.current_qid.map(track_path)
}

pub fn micros(d: std::time::Duration) -> i64 {
    i64::try_from(d.as_micros()).unwrap_or(i64::MAX)
}

fn val<'a>(v: impl Into<Value<'a>>) -> OwnedValue {
    // Solo falla con descriptores de fichero; aquí no hay ninguno.
    OwnedValue::try_from(v.into()).expect("valor sin fds")
}

pub fn metadata(snapshot: &EngineSnapshot, meta: Option<&TrackInfo>) -> Vec<(String, OwnedValue)> {
    let mut out = Vec::new();
    let Some(path) = current_track_path(snapshot) else {
        out.push(("mpris:trackid".into(), val(ObjectPath::try_from(NO_TRACK).expect("ruta válida"))));
        return out;
    };
    out.push(("mpris:trackid".into(), val(ObjectPath::try_from(path).expect("ruta saneada"))));
    // En directo no hay duración: se omite `mpris:length`.
    if !snapshot.live {
        out.push(("mpris:length".into(), val(micros(snapshot.duration))));
    }
    if let Some(m) = meta {
        out.push(("xesam:title".into(), val(m.title.clone())));
        out.push(("xesam:artist".into(), val(vec![m.artist.clone()])));
        out.push(("xesam:album".into(), val(m.album.clone())));
        if let Some(u) = &m.art_url {
            out.push(("mpris:artUrl".into(), val(u.clone())));
        }
    }
    out
}

/// `CanSeek`: hay cola y la pista no es un directo.
pub fn can_seek(s: &EngineSnapshot) -> bool {
    !s.queue.is_empty() && !s.live
}

/// El título del stream (ICY) pasa a ser el título; el artista sigue siendo el de la fuente
/// (el nombre de la emisora).
pub fn with_stream_title(mut info: TrackInfo, title: &str) -> TrackInfo {
    info.title = title.to_owned();
    info
}

/// Destino absoluto de un `Seek` relativo, con mínimo 0. No se acota por arriba:
/// pasarse del final lo resuelve el motor (siguiente pista).
pub fn seek_target(pos_us: i64, offset_us: i64, _len_us: i64) -> i64 {
    pos_us.saturating_add(offset_us).max(0)
}
