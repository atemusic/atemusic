//! Fakes de pruebas (fuente y sink) para otros crates; solo con la feature `test-support`.

#[path = "../tests/support/fakes.rs"]
pub mod fakes;

/// `frames` frames MP3 silenciosos (MPEG-1 Layer III, 128 kbps, 44,1 kHz, estéreo):
/// 417 bytes y 1152 muestras por frame.
pub fn silent_mp3(frames: usize) -> Vec<u8> {
    let mut one = vec![0u8; 417];
    one[..4].copy_from_slice(&[0xFF, 0xFB, 0x90, 0x00]);
    one.repeat(frames)
}
