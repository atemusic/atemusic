//! Vtables `#[repr(C)]` de `ContentDecryptionModule_10`, `Host_10`, `Buffer`,
//! `DecryptedBlock`, `FileIO` y `FileIOClient`, traducidas de
//! `content_decryption_module.h` (Chromium, BSD) en el orden exacto de
//! declaración. En x86_64 SysV, `this` es el primer argumento. Los destructores
//! virtuales (protegidos) ocupan los dos últimos huecos de cada vtable.
//! Aviso de licencia de Chromium: ver `THIRD_PARTY_NOTICES.md`.
use crate::ffi::{InitDataType, Pattern, SessionType, SubsampleEntry};
use std::os::raw::{c_char, c_void};

pub type This = *mut c_void;

/// `cdm::Policy`
#[repr(C)]
pub struct Policy {
    pub min_hdcp_version: u32,
}

/// `cdm::InputBuffer_2`
#[repr(C)]
pub struct InputBuffer2 {
    pub data: *const u8,
    pub data_size: u32,
    pub encryption_scheme: u32,
    pub key_id: *const u8,
    pub key_id_size: u32,
    pub iv: *const u8,
    pub iv_size: u32,
    pub subsamples: *const SubsampleEntry,
    pub num_subsamples: u32,
    pub pattern: Pattern,
    pub timestamp: i64,
}

/// `cdm::KeyInformation`
#[repr(C)]
pub struct KeyInformation {
    pub key_id: *const u8,
    pub key_id_size: u32,
    pub status: u32,
    pub system_code: u32,
}

/// `cdm::ContentDecryptionModule_10` (lado CDM: la llamamos nosotros).
#[repr(C)]
pub struct Cdm10VTable {
    pub initialize: unsafe extern "C" fn(This, bool, bool, bool),
    pub get_status_for_policy: unsafe extern "C" fn(This, u32, *const Policy),
    pub set_server_certificate: unsafe extern "C" fn(This, u32, *const u8, u32),
    pub create_session_and_generate_request:
        unsafe extern "C" fn(This, u32, SessionType, InitDataType, *const u8, u32),
    pub load_session: unsafe extern "C" fn(This, u32, SessionType, *const c_char, u32),
    pub update_session: unsafe extern "C" fn(This, u32, *const c_char, u32, *const u8, u32),
    pub close_session: unsafe extern "C" fn(This, u32, *const c_char, u32),
    pub remove_session: unsafe extern "C" fn(This, u32, *const c_char, u32),
    pub timer_expired: unsafe extern "C" fn(This, *mut c_void),
    pub decrypt: unsafe extern "C" fn(This, *const InputBuffer2, *mut c_void) -> u32,
    pub initialize_audio_decoder: unsafe extern "C" fn(This, *const c_void) -> u32,
    pub initialize_video_decoder: unsafe extern "C" fn(This, *const c_void) -> u32,
    pub deinitialize_decoder: unsafe extern "C" fn(This, u32),
    pub reset_decoder: unsafe extern "C" fn(This, u32),
    pub decrypt_and_decode_frame:
        unsafe extern "C" fn(This, *const InputBuffer2, *mut c_void) -> u32,
    pub decrypt_and_decode_samples:
        unsafe extern "C" fn(This, *const InputBuffer2, *mut c_void) -> u32,
    pub on_platform_challenge_response: unsafe extern "C" fn(This, *const c_void),
    pub on_query_output_protection_status: unsafe extern "C" fn(This, u32, u32, u32),
    pub on_storage_id: unsafe extern "C" fn(This, u32, *const u8, u32),
    pub destroy: unsafe extern "C" fn(This),
}

/// `cdm::Host_10` (lado anfitrión: nos llama el CDM).
#[repr(C)]
pub struct Host10VTable {
    pub allocate: unsafe extern "C" fn(This, u32) -> *mut c_void,
    pub set_timer: unsafe extern "C" fn(This, i64, *mut c_void),
    pub get_current_wall_time: unsafe extern "C" fn(This) -> f64,
    pub on_initialized: unsafe extern "C" fn(This, bool),
    pub on_resolve_key_status_promise: unsafe extern "C" fn(This, u32, u32),
    pub on_resolve_new_session_promise: unsafe extern "C" fn(This, u32, *const c_char, u32),
    pub on_resolve_promise: unsafe extern "C" fn(This, u32),
    pub on_reject_promise: unsafe extern "C" fn(This, u32, u32, u32, *const c_char, u32),
    pub on_session_message:
        unsafe extern "C" fn(This, *const c_char, u32, u32, *const c_char, u32),
    pub on_session_keys_change:
        unsafe extern "C" fn(This, *const c_char, u32, bool, *const KeyInformation, u32),
    pub on_expiration_change: unsafe extern "C" fn(This, *const c_char, u32, f64),
    pub on_session_closed: unsafe extern "C" fn(This, *const c_char, u32),
    pub send_platform_challenge: unsafe extern "C" fn(This, *const c_char, u32, *const c_char, u32),
    pub enable_output_protection: unsafe extern "C" fn(This, u32),
    pub query_output_protection_status: unsafe extern "C" fn(This),
    pub on_deferred_initialization_done: unsafe extern "C" fn(This, u32, u32),
    pub create_file_io: unsafe extern "C" fn(This, *mut c_void) -> *mut c_void,
    pub request_storage_id: unsafe extern "C" fn(This, u32),
    pub dtor_complete: usize,
    pub dtor_deleting: usize,
}

/// `cdm::Buffer`
#[repr(C)]
pub struct BufferVTable {
    pub destroy: unsafe extern "C" fn(This),
    pub capacity: unsafe extern "C" fn(This) -> u32,
    pub data: unsafe extern "C" fn(This) -> *mut u8,
    pub set_size: unsafe extern "C" fn(This, u32),
    pub size: unsafe extern "C" fn(This) -> u32,
    pub dtor_complete: usize,
    pub dtor_deleting: usize,
}

/// `cdm::DecryptedBlock`
#[repr(C)]
pub struct DecryptedBlockVTable {
    pub set_decrypted_buffer: unsafe extern "C" fn(This, *mut c_void),
    pub decrypted_buffer: unsafe extern "C" fn(This) -> *mut c_void,
    pub set_timestamp: unsafe extern "C" fn(This, i64),
    pub timestamp: unsafe extern "C" fn(This) -> i64,
    pub dtor_complete: usize,
    pub dtor_deleting: usize,
}

/// `cdm::FileIO`
#[repr(C)]
pub struct FileIoVTable {
    pub open: unsafe extern "C" fn(This, *const c_char, u32),
    pub read: unsafe extern "C" fn(This),
    pub write: unsafe extern "C" fn(This, *const u8, u32),
    pub close: unsafe extern "C" fn(This),
    pub dtor_complete: usize,
    pub dtor_deleting: usize,
}

/// `cdm::FileIOClient`
#[repr(C)]
pub struct FileIoClientVTable {
    pub on_open_complete: unsafe extern "C" fn(This, u32),
    pub on_read_complete: unsafe extern "C" fn(This, u32, *const u8, u32),
    pub on_write_complete: unsafe extern "C" fn(This, u32),
}

/// Todos los objetos C++ empiezan por el puntero a su vtable.
#[repr(C)]
pub struct CppObject<V> {
    pub vtable: *const V,
}
