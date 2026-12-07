//! `Cdm`: hilo dedicado que posee la instancia del CDM (no es thread-safe).
use crate::ffi::{InitDataType, MessageType, Pattern, SessionType, Status, SubsampleEntry};
use crate::host::*;
use crate::types::{is_pssh_box, wrap_pssh, WIDEVINE_SYSTEM_ID};
use crate::promises::PromiseTable;
use crate::vtables::*;
use crate::{CdmLibrary, Decryptor, EncryptedSample, EncryptionScheme, WidevineError};
use std::ffi::CString;
use std::os::raw::{c_char, c_int, c_void};
use std::path::Path;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const REPLY_TIMEOUT: Duration = Duration::from_secs(60);
/// Mensaje `SERVICE_CERTIFICATE_REQUEST` de Widevine (enum 4).
const SERVICE_CERT_REQUEST: [u8; 2] = [0x08, 0x04];

type Reply<T> = Sender<Result<T, WidevineError>>;

pub struct OwnedSample {
    data: Vec<u8>,
    key_id: [u8; 16],
    iv: Vec<u8>,
    subsamples: Vec<(u16, u32)>,
    scheme: EncryptionScheme,
    pattern: Option<(u8, u8)>,
}

pub enum Command {
    SetCert(Vec<u8>, Reply<()>),
    Create(Vec<u8>, Reply<(String, Vec<u8>)>),
    Update(String, Vec<u8>, Reply<()>),
    Close(String, Reply<()>),
    Decrypt(Box<OwnedSample>, Reply<Vec<u8>>),
    Shutdown,
}

/// Eventos asíncronos del CDM no ligados a una llamada concreta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CdmEvent {
    LicenseRenewal { session_id: String, message: Vec<u8> },
    KeysChanged { session_id: String, has_usable_key: bool },
    SessionClosed { session_id: String },
}

enum Pending {
    Unit(Reply<()>),
    Create { reply: Reply<(String, Vec<u8>)>, session: Option<String> },
}

pub struct Cdm {
    tx: Sender<Msg>,
    thread: Option<JoinHandle<()>>,
    events: Mutex<Option<Receiver<CdmEvent>>>,
    _lib: Arc<CdmLibrary>,
}

struct SendBox<T>(T);
unsafe impl<T> Send for SendBox<T> {}

unsafe extern "C" fn get_host(version: c_int, user_data: *mut c_void) -> *mut c_void {
    if version == 10 {
        user_data
    } else {
        std::ptr::null_mut()
    }
}

impl Cdm {
    pub fn new(lib: Arc<CdmLibrary>, interface: u32, storage_dir: &Path) -> Result<Cdm, WidevineError> {
        if interface != 10 {
            return Err(WidevineError::UnsupportedInterface(interface));
        }
        std::fs::create_dir_all(storage_dir)?;
        let (tx, rx) = channel::<Msg>();
        let (ready_tx, ready_rx) = channel();
        let (ev_tx, ev_rx) = channel::<CdmEvent>();
        let host = HostObj::new(tx.clone(), storage_dir.to_path_buf());
        let lib2 = lib.clone();
        let sdir = storage_dir.to_path_buf();
        let payload = SendBox((host, rx));
        let thread = std::thread::Builder::new()
            .name("widevine-cdm".into())
            .spawn(move || {
                let SendBox((host, rx)) = payload;
                run(lib2, host, sdir, rx, ready_tx, ev_tx)
            })?;
        match ready_rx.recv_timeout(Duration::from_secs(20)) {
            Ok(Ok(())) => Ok(Cdm { tx, thread: Some(thread), events: Mutex::new(Some(ev_rx)), _lib: lib }),
            Ok(Err(e)) => {
                let _ = tx.send(Msg::Cmd(Command::Shutdown));
                let _ = thread.join();
                Err(e)
            }
            Err(_) => {
                let _ = tx.send(Msg::Cmd(Command::Shutdown));
                let _ = thread.join();
                Err(WidevineError::Timeout("CDM initialization".into()))
            }
        }
    }

    fn call<T>(&self, mk: impl FnOnce(Reply<T>) -> Command) -> Result<T, WidevineError> {
        let (rtx, rrx) = channel();
        self.tx
            .send(Msg::Cmd(mk(rtx)))
            .map_err(|_| WidevineError::Cdm("hilo del CDM terminado".into()))?;
        match rrx.recv_timeout(REPLY_TIMEOUT) {
            Ok(r) => r,
            Err(RecvTimeoutError::Timeout) => Err(WidevineError::Timeout("respuesta del CDM".into())),
            Err(_) => Err(WidevineError::Cdm("hilo del CDM terminado".into())),
        }
    }

    pub fn set_server_certificate(&self, cert: &[u8]) -> Result<(), WidevineError> {
        self.call(|r| Command::SetCert(cert.to_vec(), r))
    }

    /// Devuelve (id de sesión, reto de licencia).
    pub fn create_session(&self, init_data: &[u8]) -> Result<(String, Vec<u8>), WidevineError> {
        let data = if is_pssh_box(init_data) { init_data.to_vec() } else { wrap_pssh(WIDEVINE_SYSTEM_ID, init_data) };
        self.call(|r| Command::Create(data, r))
    }

    pub fn update_session(&self, session_id: &str, license: &[u8]) -> Result<(), WidevineError> {
        self.call(|r| Command::Update(session_id.to_string(), license.to_vec(), r))
    }

    pub fn close_session(&self, session_id: &str) -> Result<(), WidevineError> {
        self.call(|r| Command::Close(session_id.to_string(), r))
    }

    /// Receptor de eventos del CDM; solo puede tomarse una vez.
    pub fn events(&self) -> Result<Receiver<CdmEvent>, WidevineError> {
        self.events
            .lock()
            .map_err(|_| WidevineError::Cdm("mutex de eventos envenenado".into()))?
            .take()
            .ok_or_else(|| WidevineError::Cdm("events() ya fue tomado".into()))
    }

    pub fn decrypt(&self, s: &EncryptedSample) -> Result<Vec<u8>, WidevineError> {
        let owned = Box::new(OwnedSample {
            data: s.data.to_vec(),
            key_id: s.key_id,
            iv: s.iv.to_vec(),
            subsamples: s.subsamples.to_vec(),
            scheme: s.scheme,
            pattern: s.pattern,
        });
        self.call(|r| Command::Decrypt(owned, r))
    }
}

impl Decryptor for Cdm {
    fn decrypt(&mut self, s: &EncryptedSample) -> Result<Vec<u8>, WidevineError> {
        Cdm::decrypt(self, s)
    }
}

impl Drop for Cdm {
    fn drop(&mut self) {
        let _ = self.tx.send(Msg::Cmd(Command::Shutdown));
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

struct Worker {
    cdm: *mut c_void,
    vt: &'static Cdm10VTable,
    timers: Vec<(Instant, usize)>,
    pending: PromiseTable<Pending>,
    /// Sesiones ya devueltas a quien las creó.
    known: HashSet<String>,
    /// `LicenseRequest` llegados antes de resolverse la promesa de su sesión.
    early: HashMap<String, Vec<u8>>,
    events: Sender<CdmEvent>,
    init_reply: Option<Sender<Result<(), WidevineError>>>,
    storage_dir: std::path::PathBuf,
}

fn run(lib: Arc<CdmLibrary>, host: Box<HostObj>, storage_dir: std::path::PathBuf, rx: Receiver<Msg>, ready: Sender<Result<(), WidevineError>>, events: Sender<CdmEvent>) {
    let host_ptr = Box::into_raw(host);
    let ks = CString::new(crate::ffi::KEY_SYSTEM).unwrap();
    let cdm = unsafe {
        (lib.create_instance)(10, ks.as_ptr() as *const c_char, ks.as_bytes().len() as u32, get_host, host_ptr as *mut c_void)
    };
    if cdm.is_null() {
        let _ = ready.send(Err(WidevineError::Cdm("CreateCdmInstance returned NULL for interface 10".into())));
        unsafe { drop(Box::from_raw(host_ptr)) };
        return;
    }
    let vt: &'static Cdm10VTable = unsafe { &**(cdm as *const *const Cdm10VTable) };
    let mut w = Worker { cdm, vt, timers: Vec::new(), pending: PromiseTable::new(), known: HashSet::new(), early: HashMap::new(), events, init_reply: Some(ready), storage_dir };
    unsafe { (vt.initialize)(cdm, true, true, false) };
    loop {
        let timeout = w
            .timers
            .iter()
            .map(|t| t.0)
            .min()
            .map(|d| d.saturating_duration_since(Instant::now()))
            .unwrap_or(Duration::from_secs(3600));
        match rx.recv_timeout(timeout) {
            Ok(Msg::Cmd(Command::Shutdown)) => break,
            Ok(m) => w.handle(m),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        let now = Instant::now();
        let due: Vec<usize> = w.timers.iter().filter(|t| t.0 <= now).map(|t| t.1).collect();
        w.timers.retain(|t| t.0 > now);
        for ctx in due {
            unsafe { (w.vt.timer_expired)(w.cdm, ctx as *mut c_void) };
        }
    }
    unsafe { (vt.destroy)(cdm) };
    unsafe { drop(Box::from_raw(host_ptr)) };
    drop(lib);
}

/// Comprueba que Σ(clear + cipher) == longitud de la muestra (si hay subsamples).
pub(crate) fn validate_subsamples(len: usize, subs: &[(u16, u32)]) -> Result<(), WidevineError> {
    if subs.is_empty() {
        return Ok(());
    }
    let sum: u64 = subs.iter().map(|&(c, e)| c as u64 + e as u64).sum();
    if sum != len as u64 {
        return Err(WidevineError::InvalidSubsamples { sum, len });
    }
    Ok(())
}

fn rejected(exception: u32, system_code: u32, message: String) -> WidevineError {
    WidevineError::Rejected { exception, system_code, message }
}

impl Worker {
    fn handle(&mut self, m: Msg) {
        match m {
            Msg::Deferred(f) => f(),
            Msg::Host(e) => self.on_event(e),
            Msg::Cmd(c) => self.on_command(c),
        }
    }

    fn on_command(&mut self, c: Command) {
        let (cdm, vt) = (self.cdm, self.vt);
        match c {
            Command::Shutdown => {}
            Command::SetCert(cert, reply) => {
                let promise = self.pending.insert(Pending::Unit(reply));
                unsafe { (vt.set_server_certificate)(cdm, promise, cert.as_ptr(), cert.len() as u32) };
            }
            Command::Create(init, reply) => {
                let promise = self.pending.insert(Pending::Create { reply, session: None });
                unsafe {
                    (vt.create_session_and_generate_request)(cdm, promise, SessionType::Temporary, InitDataType::Cenc, init.as_ptr(), init.len() as u32)
                };
            }
            Command::Update(sid, license, reply) => {
                let promise = self.pending.insert(Pending::Unit(reply));
                unsafe {
                    (vt.update_session)(cdm, promise, sid.as_ptr() as *const c_char, sid.len() as u32, license.as_ptr(), license.len() as u32)
                };
            }
            Command::Close(sid, reply) => {
                let promise = self.pending.insert(Pending::Unit(reply));
                unsafe { (vt.close_session)(cdm, promise, sid.as_ptr() as *const c_char, sid.len() as u32) };
            }
            Command::Decrypt(s, reply) => {
                let _ = reply.send(self.decrypt(&s));
            }
        }
    }

    fn decrypt(&mut self, s: &OwnedSample) -> Result<Vec<u8>, WidevineError> {
        validate_subsamples(s.data.len(), &s.subsamples)?;
        let subs: Vec<SubsampleEntry> = s
            .subsamples
            .iter()
            .map(|&(c, e)| SubsampleEntry { clear_bytes: c as u32, cipher_bytes: e })
            .collect();
        let mut iv = s.iv.clone();
        if iv.len() == 8 {
            iv.resize(16, 0);
        }
        let (crypt, skip) = s.pattern.unwrap_or((0, 0));
        let input = InputBuffer2 {
            data: s.data.as_ptr(),
            data_size: s.data.len() as u32,
            encryption_scheme: match s.scheme {
                EncryptionScheme::Cenc => 1,
                EncryptionScheme::Cbcs => 2,
            },
            key_id: s.key_id.as_ptr(),
            key_id_size: 16,
            iv: iv.as_ptr(),
            iv_size: iv.len() as u32,
            subsamples: subs.as_ptr(),
            num_subsamples: subs.len() as u32,
            pattern: Pattern { crypt_byte_block: crypt as u32, skip_byte_block: skip as u32 },
            timestamp: 0,
        };
        let mut block = DecryptedBlockObj::new();
        let status = Status::from_raw(unsafe { (self.vt.decrypt)(self.cdm, &input, &mut block as *mut _ as *mut c_void) });
        if status != Status::Success {
            if !block.buffer.is_null() {
                unsafe { let _ = BufferObj::take(block.buffer); }
            }
            if status == Status::NoKey {
                return Err(WidevineError::NoKey);
            }
            return Err(WidevineError::Decrypt(format!("{status:?}")));
        }
        if block.buffer.is_null() {
            return Err(WidevineError::Decrypt("sin buffer descifrado".into()));
        }
        Ok(unsafe { BufferObj::take(block.buffer) })
    }

    /// Storage ID versión 1: 32 bytes aleatorios persistidos en `storage_dir`.
    fn storage_id(&self) -> std::io::Result<Vec<u8>> {
        let path = self.storage_dir.join(".storage_id");
        if let Ok(b) = std::fs::read(&path) {
            if b.len() == 32 {
                return Ok(b);
            }
        }
        use std::io::Read;
        let mut id = vec![0u8; 32];
        std::fs::File::open("/dev/urandom")?.read_exact(&mut id)?;
        std::fs::write(&path, &id)?;
        Ok(id)
    }

    fn on_event(&mut self, e: HostEvent) {
        match e {
            HostEvent::SetTimer { delay_ms, context } => {
                self.timers.push((Instant::now() + Duration::from_millis(delay_ms.max(0) as u64), context));
            }
            HostEvent::Initialized(ok) => {
                if let Some(r) = self.init_reply.take() {
                    let _ = r.send(if ok { Ok(()) } else { Err(WidevineError::Cdm("OnInitialized(false)".into())) });
                }
            }
            HostEvent::NewSession { promise, session } => {
                if let Some(Pending::Create { session: s, .. }) = self.pending.get_mut(promise) {
                    *s = Some(session.clone());
                    if let Some(m) = self.early.remove(&session) {
                        self.finish_create(promise, m);
                    }
                }
            }
            HostEvent::Resolved(promise) => {
                if let Some(Pending::Unit(reply)) = self.pending.take(promise) {
                    let _ = reply.send(Ok(()));
                }
            }
            HostEvent::Rejected { promise, exception, system_code, message } => {
                let err = rejected(exception, system_code, message);
                match self.pending.take(promise) {
                    Some(Pending::Unit(reply)) => { let _ = reply.send(Err(err)); }
                    Some(Pending::Create { reply, .. }) => { let _ = reply.send(Err(err)); }
                    None => {}
                }
            }
            HostEvent::Message { session, kind, data } => self.on_message(session, kind, data),
            HostEvent::QueryOutputProtection => {
                // kQuerySucceeded, sin enlaces de salida activos.
                unsafe { (self.vt.on_query_output_protection_status)(self.cdm, 0, 0, 0) };
            }
            HostEvent::RequestStorageId(_) => {
                // Sin storage id (error de E/S) se responde con longitud 0: "no disponible".
                let id = self.storage_id().unwrap_or_default();
                unsafe { (self.vt.on_storage_id)(self.cdm, 1, id.as_ptr(), id.len() as u32) };
            }
            HostEvent::KeysChange { session, keys } => {
                // cdm::KeyStatus::kUsable == 0
                let has_usable_key = keys.iter().any(|(_, st)| *st == 0);
                let _ = self.events.send(CdmEvent::KeysChanged { session_id: session, has_usable_key });
            }
            HostEvent::SessionClosed(session) => {
                self.known.remove(&session);
                self.early.remove(&session);
                let _ = self.events.send(CdmEvent::SessionClosed { session_id: session });
            }
        }
    }

    /// Promesa de `Create` pendiente cuya sesión es `sid`, o (si `sid` aún no
    /// está asignada a ninguna) la más antigua sin sesión.
    fn create_for(&mut self, sid: &str) -> Option<u32> {
        let mut oldest_unassigned: Option<u32> = None;
        for (id, p) in self.pending.values_mut() {
            if let Pending::Create { session, .. } = p {
                match session {
                    Some(s) if s == sid => return Some(*id),
                    None => oldest_unassigned = Some(oldest_unassigned.map_or(*id, |o| o.min(*id))),
                    _ => {}
                }
            }
        }
        oldest_unassigned
    }

    fn on_message(&mut self, session: String, kind: u32, data: Vec<u8>) {
        if kind == MessageType::IndividualizationRequest as u32 {
            if let Some(id) = self.create_for(&session) {
                if let Some(Pending::Create { reply, .. }) = self.pending.take(id) {
                    let _ = reply.send(Err(WidevineError::NeedsProvisioning(data)));
                }
            }
            return;
        }
        if kind == MessageType::LicenseRequest as u32 {
            if data == SERVICE_CERT_REQUEST {
                if let Some(id) = self.create_for(&session) {
                    if let Some(Pending::Create { reply, .. }) = self.pending.take(id) {
                        let _ = reply.send(Err(WidevineError::NeedsServiceCertificate));
                    }
                }
                return;
            }
            if !self.known.contains(&session) {
                // Solo coincide por sesión ya asignada; si no, espera a su promesa.
                let mut target = None;
                for (id, p) in self.pending.values_mut() {
                    if let Pending::Create { session: Some(s), .. } = p {
                        if *s == session {
                            target = Some(*id);
                        }
                    }
                }
                match target {
                    Some(id) => self.finish_create(id, data),
                    None => {
                        self.early.insert(session, data);
                    }
                }
                return;
            }
        }
        // LicenseRenewal u otros mensajes fuera de un create_session.
        if let Some(ev) = renewal_event(kind, session, data) {
            let _ = self.events.send(ev);
        }
    }

    fn finish_create(&mut self, promise: u32, msg: Vec<u8>) {
        if let Some(Pending::Create { reply, session: Some(s), .. }) = self.pending.take(promise) {
            self.known.insert(s.clone());
            let _ = reply.send(Ok((s, msg)));
        }
    }
}

/// Evento a emitir para un mensaje de sesión ya conocida. `LicenseRelease` es la
/// confirmación de cierre de una licencia persistente, no una petición de renovación.
fn renewal_event(kind: u32, session: String, data: Vec<u8>) -> Option<CdmEvent> {
    if kind == MessageType::LicenseRelease as u32 {
        return None;
    }
    Some(CdmEvent::LicenseRenewal { session_id: session, message: data })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn license_release_is_not_a_renewal() {
        assert_eq!(renewal_event(MessageType::LicenseRelease as u32, "s".into(), vec![1]), None);
        assert_eq!(
            renewal_event(MessageType::LicenseRenewal as u32, "s".into(), vec![1]),
            Some(CdmEvent::LicenseRenewal { session_id: "s".into(), message: vec![1] })
        );
    }

    #[test]
    fn subsamples_must_cover_sample() {
        assert!(validate_subsamples(10, &[]).is_ok());
        assert!(validate_subsamples(10, &[(4, 6)]).is_ok());
        assert!(matches!(
            validate_subsamples(10, &[(4, 5)]),
            Err(WidevineError::InvalidSubsamples { sum: 9, len: 10 })
        ));
        assert!(validate_subsamples(10, &[(4, 7)]).is_err());
        assert!(validate_subsamples(10, &[(u16::MAX, u32::MAX)]).is_err());
    }
}
