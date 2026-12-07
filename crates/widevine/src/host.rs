//! Implementación en Rust de `Host_10`, `Buffer`, `DecryptedBlock` y `FileIO`.
use crate::vtables::*;
use std::os::raw::{c_char, c_void};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;

pub enum HostEvent {
    SetTimer { delay_ms: i64, context: usize },
    Initialized(bool),
    NewSession { promise: u32, session: String },
    Resolved(u32),
    Rejected { promise: u32, exception: u32, system_code: u32, message: String },
    Message { session: String, kind: u32, data: Vec<u8> },
    KeysChange { session: String, keys: Vec<(Vec<u8>, u32)> },
    SessionClosed(String),
    QueryOutputProtection,
    RequestStorageId(u32),
}

pub enum Msg {
    Host(HostEvent),
    Deferred(Box<dyn FnOnce() + Send>),
    Cmd(crate::cdm::Command),
}

fn trace(s: impl FnOnce() -> String) {
    use std::sync::OnceLock;
    static ON: OnceLock<bool> = OnceLock::new();
    if *ON.get_or_init(|| std::env::var_os("ATEMUSIC_WIDEVINE_TRACE").is_some()) {
        eprintln!("[widevine host] {}", s());
    }
}

#[repr(C)]
pub struct HostObj {
    vtable: *const Host10VTable,
    tx: Sender<Msg>,
    storage_dir: PathBuf,
}

unsafe impl Send for HostObj {}

impl HostObj {
    pub fn new(tx: Sender<Msg>, storage_dir: PathBuf) -> Box<HostObj> {
        Box::new(HostObj { vtable: &HOST_VTABLE, tx, storage_dir })
    }
    fn send(&self, e: HostEvent) {
        let _ = self.tx.send(Msg::Host(e));
    }
}

unsafe fn host<'a>(this: This) -> &'a HostObj {
    &*(this as *const HostObj)
}

unsafe fn str_of(p: *const c_char, n: u32) -> String {
    if p.is_null() || n == 0 {
        return String::new();
    }
    String::from_utf8_lossy(std::slice::from_raw_parts(p as *const u8, n as usize)).into_owned()
}
unsafe fn bytes_of(p: *const c_char, n: u32) -> Vec<u8> {
    if p.is_null() || n == 0 {
        return Vec::new();
    }
    std::slice::from_raw_parts(p as *const u8, n as usize).to_vec()
}

// ---- Buffer ----
#[repr(C)]
pub struct BufferObj {
    vtable: *const BufferVTable,
    pub data: Vec<u8>,
    size: u32,
}
static BUFFER_VTABLE: BufferVTable = BufferVTable {
    destroy: buf_destroy,
    capacity: buf_capacity,
    data: buf_data,
    set_size: buf_set_size,
    size: buf_size,
    dtor_complete: 0,
    dtor_deleting: 0,
};
unsafe extern "C" fn buf_destroy(this: This) {
    drop(Box::from_raw(this as *mut BufferObj));
}
unsafe extern "C" fn buf_capacity(this: This) -> u32 {
    (*(this as *mut BufferObj)).data.len() as u32
}
unsafe extern "C" fn buf_data(this: This) -> *mut u8 {
    (*(this as *mut BufferObj)).data.as_mut_ptr()
}
unsafe extern "C" fn buf_set_size(this: This, n: u32) {
    (*(this as *mut BufferObj)).size = n;
}
unsafe extern "C" fn buf_size(this: This) -> u32 {
    (*(this as *mut BufferObj)).size
}
impl BufferObj {
    /// Copia el contenido útil y libera el buffer.
    pub unsafe fn take(p: *mut c_void) -> Vec<u8> {
        let b = Box::from_raw(p as *mut BufferObj);
        let n = (b.size as usize).min(b.data.len());
        b.data[..n].to_vec()
    }
}

// ---- DecryptedBlock ----
#[repr(C)]
pub struct DecryptedBlockObj {
    vtable: *const DecryptedBlockVTable,
    pub buffer: *mut c_void,
    timestamp: i64,
}
static DB_VTABLE: DecryptedBlockVTable = DecryptedBlockVTable {
    set_decrypted_buffer: db_set_buffer,
    decrypted_buffer: db_buffer,
    set_timestamp: db_set_ts,
    timestamp: db_ts,
    dtor_complete: 0,
    dtor_deleting: 0,
};
impl DecryptedBlockObj {
    pub fn new() -> DecryptedBlockObj {
        DecryptedBlockObj { vtable: &DB_VTABLE, buffer: std::ptr::null_mut(), timestamp: 0 }
    }
}
unsafe extern "C" fn db_set_buffer(this: This, b: *mut c_void) {
    (*(this as *mut DecryptedBlockObj)).buffer = b;
}
unsafe extern "C" fn db_buffer(this: This) -> *mut c_void {
    (*(this as *mut DecryptedBlockObj)).buffer
}
unsafe extern "C" fn db_set_ts(this: This, t: i64) {
    (*(this as *mut DecryptedBlockObj)).timestamp = t;
}
unsafe extern "C" fn db_ts(this: This) -> i64 {
    (*(this as *mut DecryptedBlockObj)).timestamp
}

// ---- Host ----
static HOST_VTABLE: Host10VTable = Host10VTable {
    allocate: h_allocate,
    set_timer: h_set_timer,
    get_current_wall_time: h_wall_time,
    on_initialized: h_on_initialized,
    on_resolve_key_status_promise: h_resolve_key_status,
    on_resolve_new_session_promise: h_resolve_new_session,
    on_resolve_promise: h_resolve_promise,
    on_reject_promise: h_reject_promise,
    on_session_message: h_session_message,
    on_session_keys_change: h_keys_change,
    on_expiration_change: h_expiration_change,
    on_session_closed: h_session_closed,
    send_platform_challenge: h_platform_challenge,
    enable_output_protection: h_enable_output_protection,
    query_output_protection_status: h_query_output_protection,
    on_deferred_initialization_done: h_deferred_init_done,
    create_file_io: h_create_file_io,
    request_storage_id: h_request_storage_id,
    dtor_complete: 0,
    dtor_deleting: 0,
};

unsafe extern "C" fn h_allocate(_t: This, cap: u32) -> *mut c_void {
    trace(|| format!("Allocate({cap})"));
    Box::into_raw(Box::new(BufferObj {
        vtable: &BUFFER_VTABLE,
        data: vec![0u8; cap as usize],
        size: 0,
    })) as *mut c_void
}
unsafe extern "C" fn h_set_timer(t: This, delay_ms: i64, ctx: *mut c_void) {
    trace(|| format!("SetTimer({delay_ms})"));
    host(t).send(HostEvent::SetTimer { delay_ms, context: ctx as usize });
}
unsafe extern "C" fn h_wall_time(_t: This) -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}
unsafe extern "C" fn h_on_initialized(t: This, ok: bool) {
    trace(|| format!("OnInitialized({ok})"));
    host(t).send(HostEvent::Initialized(ok));
}
unsafe extern "C" fn h_resolve_key_status(t: This, promise: u32, _status: u32) {
    host(t).send(HostEvent::Resolved(promise));
}
unsafe extern "C" fn h_resolve_new_session(t: This, promise: u32, s: *const c_char, n: u32) {
    let session = str_of(s, n);
    trace(|| format!("OnResolveNewSessionPromise({promise}, {session})"));
    host(t).send(HostEvent::NewSession { promise, session });
}
unsafe extern "C" fn h_resolve_promise(t: This, promise: u32) {
    trace(|| format!("OnResolvePromise({promise})"));
    host(t).send(HostEvent::Resolved(promise));
}
unsafe extern "C" fn h_reject_promise(
    t: This,
    promise: u32,
    exception: u32,
    system_code: u32,
    msg: *const c_char,
    n: u32,
) {
    let message = str_of(msg, n);
    trace(|| format!("OnRejectPromise({promise}, exc={exception}, code={system_code}, {message})"));
    host(t).send(HostEvent::Rejected { promise, exception, system_code, message });
}
unsafe extern "C" fn h_session_message(
    t: This,
    s: *const c_char,
    sn: u32,
    kind: u32,
    m: *const c_char,
    mn: u32,
) {
    let session = str_of(s, sn);
    let data = bytes_of(m, mn);
    trace(|| format!("OnSessionMessage({session}, type={kind}, {} bytes)", data.len()));
    host(t).send(HostEvent::Message { session, kind, data });
}
unsafe extern "C" fn h_keys_change(
    t: This,
    s: *const c_char,
    sn: u32,
    _more: bool,
    keys: *const KeyInformation,
    count: u32,
) {
    let session = str_of(s, sn);
    let mut v = Vec::new();
    let count = if keys.is_null() { 0 } else { count };
    for i in 0..count as usize {
        let k = &*keys.add(i);
        v.push((bytes_of(k.key_id as *const c_char, k.key_id_size), k.status));
    }
    trace(|| format!("OnSessionKeysChange({session}, {} keys)", v.len()));
    host(t).send(HostEvent::KeysChange { session, keys: v });
}
unsafe extern "C" fn h_expiration_change(_t: This, _s: *const c_char, _n: u32, _e: f64) {}
unsafe extern "C" fn h_session_closed(t: This, s: *const c_char, n: u32) {
    host(t).send(HostEvent::SessionClosed(str_of(s, n)));
}
unsafe extern "C" fn h_platform_challenge(
    _t: This,
    _s: *const c_char,
    _sn: u32,
    _c: *const c_char,
    _cn: u32,
) {
    trace(|| "SendPlatformChallenge (ignorado)".into());
}
unsafe extern "C" fn h_enable_output_protection(_t: This, _m: u32) {}
unsafe extern "C" fn h_query_output_protection(t: This) {
    trace(|| "QueryOutputProtectionStatus".into());
    host(t).send(HostEvent::QueryOutputProtection);
}
unsafe extern "C" fn h_deferred_init_done(_t: This, _s: u32, _st: u32) {}
unsafe extern "C" fn h_request_storage_id(t: This, v: u32) {
    trace(|| format!("RequestStorageId({v})"));
    host(t).send(HostEvent::RequestStorageId(v));
}

// ---- FileIO ----
#[repr(C)]
struct FileIoObj {
    vtable: *const FileIoVTable,
    client: *mut c_void,
    path: Option<PathBuf>,
    dir: PathBuf,
    tx: Sender<Msg>,
    /// Lo marca `Close()`; los callbacks diferidos lo comprueban antes de
    /// tocar `client`, que el CDM puede haber liberado.
    closed: Arc<AtomicBool>,
}
static FILEIO_VTABLE: FileIoVTable = FileIoVTable {
    open: f_open,
    read: f_read,
    write: f_write,
    close: f_close,
    dtor_complete: 0,
    dtor_deleting: 0,
};

struct SendPtr(*mut c_void);
unsafe impl Send for SendPtr {}
impl SendPtr {
    fn get(&self) -> *mut c_void {
        self.0
    }
}

unsafe fn client_vt(client: *mut c_void) -> &'static FileIoClientVTable {
    &**(client as *const *const FileIoClientVTable)
}

unsafe extern "C" fn h_create_file_io(t: This, client: *mut c_void) -> *mut c_void {
    trace(|| "CreateFileIO".into());
    let h = host(t);
    Box::into_raw(Box::new(FileIoObj {
        vtable: &FILEIO_VTABLE,
        client,
        path: None,
        dir: h.storage_dir.clone(),
        tx: h.tx.clone(),
        closed: Arc::new(AtomicBool::new(false)),
    })) as *mut c_void
}

const IO_SUCCESS: u32 = 0;
const IO_ERROR: u32 = 2;

/// Sanea el nombre de fichero pedido por el CDM. Devuelve `None` si es vacío,
/// `.` o `..` (no deben salir de `storage_dir`).
pub(crate) fn sanitize_file_name(raw: &str) -> Option<String> {
    let safe: String = raw
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' { c } else { '_' })
        .collect();
    match safe.as_str() {
        "" | "." | ".." => None,
        _ => Some(safe),
    }
}

/// Encola un callback sobre `client` que solo se ejecuta si el FileIO sigue abierto.
fn defer_client(
    tx: &Sender<Msg>,
    closed: &Arc<AtomicBool>,
    client: *mut c_void,
    f: impl FnOnce(*mut c_void) + Send + 'static,
) {
    let client = SendPtr(client);
    let closed = closed.clone();
    let _ = tx.send(Msg::Deferred(Box::new(move || {
        if closed.load(Ordering::Acquire) {
            return;
        }
        f(client.get());
    })));
}

unsafe extern "C" fn f_open(this: This, name: *const c_char, n: u32) {
    let io = &mut *(this as *mut FileIoObj);
    let raw = str_of(name, n);
    trace(|| format!("FileIO.Open({raw})"));
    let status = match sanitize_file_name(&raw) {
        Some(safe) => {
            let _ = std::fs::create_dir_all(&io.dir);
            io.path = Some(io.dir.join(safe));
            IO_SUCCESS
        }
        None => {
            io.path = None;
            IO_ERROR
        }
    };
    defer_client(&io.tx, &io.closed, io.client, move |c| unsafe {
        (client_vt(c).on_open_complete)(c, status);
    });
}
unsafe extern "C" fn f_read(this: This) {
    let io = &*(this as *mut FileIoObj);
    let data = io.path.as_ref().and_then(|p| std::fs::read(p).ok()).unwrap_or_default();
    trace(|| format!("FileIO.Read -> {} bytes", data.len()));
    defer_client(&io.tx, &io.closed, io.client, move |c| unsafe {
        (client_vt(c).on_read_complete)(c, IO_SUCCESS, data.as_ptr(), data.len() as u32);
    });
}
unsafe extern "C" fn f_write(this: This, data: *const u8, n: u32) {
    let io = &*(this as *mut FileIoObj);
    let buf = if n == 0 || data.is_null() { Vec::new() } else { std::slice::from_raw_parts(data, n as usize).to_vec() };
    trace(|| format!("FileIO.Write {} bytes", buf.len()));
    let status = match io.path.as_ref().map(|p| std::fs::write(p, &buf)) {
        Some(Ok(())) => IO_SUCCESS,
        _ => IO_ERROR,
    };
    defer_client(&io.tx, &io.closed, io.client, move |c| unsafe {
        (client_vt(c).on_write_complete)(c, status);
    });
}
unsafe extern "C" fn f_close(this: This) {
    trace(|| "FileIO.Close".into());
    let io = Box::from_raw(this as *mut FileIoObj);
    io.closed.store(true, Ordering::Release);
    drop(io);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    #[test]
    fn rejects_dangerous_file_names() {
        assert_eq!(sanitize_file_name(""), None);
        assert_eq!(sanitize_file_name("."), None);
        assert_eq!(sanitize_file_name(".."), None);
        assert_eq!(sanitize_file_name("../x").as_deref(), Some(".._x"));
        assert_eq!(sanitize_file_name("a/b").as_deref(), Some("a_b"));
        assert_eq!(sanitize_file_name("ok-1_.dat").as_deref(), Some("ok-1_.dat"));
    }

    #[test]
    fn deferred_callback_skipped_after_close() {
        let (tx, rx) = channel();
        let closed = Arc::new(AtomicBool::new(false));
        let called = Arc::new(AtomicBool::new(false));
        for _ in 0..2 {
            let c = called.clone();
            defer_client(&tx, &closed, std::ptr::null_mut(), move |_| c.store(true, Ordering::SeqCst));
        }
        // El primero se ejecuta abierto; luego se cierra y el segundo no debe correr.
        if let Ok(Msg::Deferred(f)) = rx.recv() {
            f();
        }
        assert!(called.load(Ordering::SeqCst));
        called.store(false, Ordering::SeqCst);
        closed.store(true, Ordering::Release);
        if let Ok(Msg::Deferred(f)) = rx.recv() {
            f();
        }
        assert!(!called.load(Ordering::SeqCst));
    }
}
