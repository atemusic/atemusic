//! Tipos públicos de alto nivel: muestras cifradas, descifrador y utilidades PSSH.
use crate::WidevineError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EncryptionScheme {
    Cenc,
    Cbcs,
}

#[derive(Debug, Clone)]
pub struct EncryptedSample<'a> {
    pub data: &'a [u8],
    pub key_id: [u8; 16],
    pub iv: &'a [u8],
    /// (bytes en claro, bytes cifrados) por subsample.
    pub subsamples: &'a [(u16, u32)],
    pub scheme: EncryptionScheme,
    /// (crypt_byte_block, skip_byte_block) para cbcs.
    pub pattern: Option<(u8, u8)>,
}

pub trait Decryptor: Send {
    fn decrypt(&mut self, s: &EncryptedSample) -> Result<Vec<u8>, WidevineError>;
}

pub const WIDEVINE_SYSTEM_ID: [u8; 16] = [
    0xed, 0xef, 0x8b, 0xa9, 0x79, 0xd6, 0x4a, 0xce, 0xa3, 0xc8, 0x27, 0xdc, 0xd5, 0x1d, 0x21, 0xed,
];

/// Envuelve `data` en una caja `pssh` versión 0.
pub fn wrap_pssh(system_id: [u8; 16], data: &[u8]) -> Vec<u8> {
    let size = 8 + 4 + 16 + 4 + data.len();
    let mut v = Vec::with_capacity(size);
    v.extend_from_slice(&(size as u32).to_be_bytes());
    v.extend_from_slice(b"pssh");
    v.extend_from_slice(&[0, 0, 0, 0]);
    v.extend_from_slice(&system_id);
    v.extend_from_slice(&(data.len() as u32).to_be_bytes());
    v.extend_from_slice(data);
    v
}

pub fn is_pssh_box(b: &[u8]) -> bool {
    b.len() >= 32 && &b[4..8] == b"pssh" && {
        let size = u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize;
        size >= 32 && size <= b.len()
    }
}
