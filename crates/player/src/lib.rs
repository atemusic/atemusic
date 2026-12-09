// Permite que los fakes (compartidos con los tests) usen la ruta `player::`.
#[cfg(feature = "test-support")]
extern crate self as player;
pub mod decode;
pub mod engine;
pub use engine::RepeatMode;
pub mod fmp4;
pub mod gapless;
pub mod hls;
pub mod output;
pub mod router;
pub mod sink;
pub mod source;
#[cfg(feature = "test-support")]
pub mod test_support;
