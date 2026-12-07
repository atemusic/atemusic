//! Traducción propia a Rust de los tipos y funciones exportadas de
//! `content_decryption_module.h` de Chromium (BSD). Las vtables C++ se
//! añaden en la Tarea 6.
//! Aviso de licencia de Chromium: ver `THIRD_PARTY_NOTICES.md`.
#![allow(non_camel_case_types)]

use std::os::raw::{c_char, c_int, c_void};

/// `cdm::Status`. No es `repr(C)`: el CDM devuelve un `u32` y se mapea con
/// [`Status::from_raw`], de modo que un discriminante inválido nunca es UB.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Success,
    NeedMoreData,
    NoKey,
    InitializationError,
    DecryptError,
    DecodeError,
    DeferredInitialization,
    Unknown(u32),
}

impl Status {
    pub fn from_raw(v: u32) -> Status {
        match v {
            0 => Status::Success,
            1 => Status::NeedMoreData,
            2 => Status::NoKey,
            3 => Status::InitializationError,
            4 => Status::DecryptError,
            5 => Status::DecodeError,
            6 => Status::DeferredInitialization,
            n => Status::Unknown(n),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_maps_chromium_values() {
        assert_eq!(Status::from_raw(0), Status::Success);
        assert_eq!(Status::from_raw(1), Status::NeedMoreData);
        assert_eq!(Status::from_raw(2), Status::NoKey);
        assert_eq!(Status::from_raw(3), Status::InitializationError);
        assert_eq!(Status::from_raw(4), Status::DecryptError);
        assert_eq!(Status::from_raw(5), Status::DecodeError);
        assert_eq!(Status::from_raw(6), Status::DeferredInitialization);
        assert_eq!(Status::from_raw(7), Status::Unknown(7));
        assert_eq!(Status::from_raw(u32::MAX), Status::Unknown(u32::MAX));
    }
}

/// `cdm::EncryptionScheme`
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EncryptionScheme {
    Unencrypted = 0,
    Cenc = 1,
    Cbcs = 2,
}

/// `cdm::SessionType`
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionType {
    Temporary = 0,
    PersistentLicense = 1,
}

/// `cdm::InitDataType`
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InitDataType {
    Cenc = 0,
    KeyIds = 1,
    WebM = 2,
}

/// `cdm::MessageType`
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageType {
    LicenseRequest = 0,
    LicenseRenewal = 1,
    LicenseRelease = 2,
    IndividualizationRequest = 3,
}

/// `cdm::SubsampleEntry`
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SubsampleEntry {
    pub clear_bytes: u32,
    pub cipher_bytes: u32,
}

/// `cdm::Pattern`
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pattern {
    pub crypt_byte_block: u32,
    pub skip_byte_block: u32,
}

pub const KEY_SYSTEM: &str = "com.widevine.alpha";

/// `void* (*GetCdmHostFunc)(int host_interface_version, void* user_data)`
pub type GetCdmHostFunc =
    unsafe extern "C" fn(host_interface_version: c_int, user_data: *mut c_void) -> *mut c_void;

pub type InitializeCdmModule_4 = unsafe extern "C" fn();
pub type DeinitializeCdmModule = unsafe extern "C" fn();
pub type CreateCdmInstance = unsafe extern "C" fn(
    cdm_interface_version: c_int,
    key_system: *const c_char,
    key_system_size: u32,
    get_cdm_host_func: GetCdmHostFunc,
    user_data: *mut c_void,
) -> *mut c_void;
pub type GetCdmVersion = unsafe extern "C" fn() -> *const c_char;
