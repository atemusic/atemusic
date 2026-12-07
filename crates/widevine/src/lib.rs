//! Anfitrión del CDM Widevine instalado en el sistema (nunca se empaqueta).
pub mod cdm;
pub mod ffi;
pub mod host;
pub mod library;
pub mod locate;
pub mod manifest;
pub mod promises;
pub mod types;
pub mod vtables;

pub use cdm::{Cdm, CdmEvent};
pub use types::{is_pssh_box, wrap_pssh, Decryptor, EncryptedSample, EncryptionScheme};

pub use library::CdmLibrary;
pub use locate::{candidate_paths, locate_cdm, LocateError};
pub use manifest::{choose_interface, read_manifest, CdmManifest};

#[derive(Debug, thiserror::Error)]
pub enum WidevineError {
    #[error("could not load the CDM: {0}")]
    Load(String),
    #[error("missing symbol in the CDM: {0}")]
    MissingSymbol(String),
    #[error("CDM manifest.json not found near {0}")]
    ManifestNotFound(String),
    #[error("invalid manifest.json: {0}")]
    ManifestInvalid(String),
    #[error(transparent)]
    Locate(#[from] LocateError),
    #[error("unsupported CDM interface: {0}")]
    UnsupportedInterface(u32),
    #[error("{0}")]
    Cdm(String),
    #[error("timed out waiting for: {0}")]
    Timeout(String),
    #[error("the CDM rejected the promise (exception {exception}, code {system_code}): {message}")]
    Rejected { exception: u32, system_code: u32, message: String },
    #[error("the CDM requests provisioning ({} bytes)", .0.len())]
    NeedsProvisioning(Vec<u8>),
    #[error("the CDM requires a service certificate before generating the challenge")]
    NeedsServiceCertificate,
    #[error("the CDM has no key for this sample (did the license expire?)")]
    NoKey,
    #[error("decryption failed: {0}")]
    Decrypt(String),
    #[error("invalid subsamples: they add up to {sum} bytes but the sample has {len}")]
    InvalidSubsamples { sum: u64, len: usize },
    #[error("I/O: {0}")]
    Io(#[from] std::io::Error),
}
