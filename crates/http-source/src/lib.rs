//! Fuentes de audio por HTTP para el motor: audio normal (ADTS-AAC, MP3, M4A) leído por rangos.

pub mod icy;
mod live;
mod plain;
pub mod playlist;
mod range;
pub mod resolve;

pub use live::{LiveSource, LIVE_SEGMENT, RECONNECTS};
pub use plain::{PlainSource, ResolvedAudio, UrlResolver, CHUNK, SEGMENT};
