use apple_source::renew::{LicenseServer, SampleDecrypt};
use apple_source::session::{KeyedSessions, Registry};
use player::hls::{parse, Playlist};
use player::source::SourceError;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Barrier, Mutex};
use url::Url;
use widevine::{EncryptedSample, EncryptionScheme, WidevineError};

/// CDM falso: una clave (key id) descifra solo si hay una sesión con licencia instalada
/// para ella. `rendezvous` hace que las dos primeras llamadas a `decrypt_sample` coincidan.
#[derive(Default)]
struct FakeDec {
    n_sessions: AtomicUsize,
    /// session id -> init data con que se creó.
    created: Mutex<HashMap<String, Vec<u8>>>,
    /// sessions con licencia instalada.
    licensed: Mutex<Vec<String>>,
    closed: Mutex<Vec<String>>,
    fail_update: std::sync::atomic::AtomicBool,
    /// Si es `true`, `decrypt_sample` devuelve `NoKey` hasta que se instale una sesión
    /// *nueva* (la inicial no vale: simula una licencia caducada).
    expire_first: bool,
    rendezvous: Option<Barrier>,
    calls: AtomicUsize,
}

impl FakeDec {
    fn init_of(&self, sid: &str) -> Vec<u8> {
        self.created.lock().unwrap()[sid].clone()
    }
}

impl SampleDecrypt for FakeDec {
    fn decrypt_sample(&self, s: &EncryptedSample) -> Result<Vec<u8>, WidevineError> {
        if let Some(b) = &self.rendezvous {
            if self.calls.fetch_add(1, SeqCst) < 2 {
                b.wait();
            }
        }
        let licensed = self.licensed.lock().unwrap();
        let created = self.created.lock().unwrap();
        let ok = licensed.iter().any(|sid| {
            let init = &created[sid];
            // el key id va en el init data (cabecera: 08 01 12 10 <kid>)
            init.windows(16).any(|w| w == s.key_id) && (!self.expire_first || sid != "s1")
        });
        if ok { Ok(vec![9]) } else { Err(WidevineError::NoKey) }
    }
    fn new_session(&self, init: &[u8]) -> Result<(String, Vec<u8>), WidevineError> {
        let sid = format!("s{}", self.n_sessions.fetch_add(1, SeqCst) + 1);
        self.created.lock().unwrap().insert(sid.clone(), init.to_vec());
        Ok((sid, vec![1]))
    }
    fn update(&self, sid: &str, _: &[u8]) -> Result<(), WidevineError> {
        if self.fail_update.load(SeqCst) {
            return Err(WidevineError::Cdm("update".into()));
        }
        self.licensed.lock().unwrap().push(sid.into());
        Ok(())
    }
    fn close(&self, s: &str) -> Result<(), WidevineError> {
        self.closed.lock().unwrap().push(s.into());
        Ok(())
    }
}

#[derive(Default)]
struct FakeServer {
    calls: AtomicUsize,
    uris: Mutex<Vec<String>>,
    fail: bool,
}
#[async_trait::async_trait]
impl LicenseServer for FakeServer {
    async fn license(&self, _: Vec<u8>, uri: &str, _: &str) -> Result<Vec<u8>, SourceError> {
        self.calls.fetch_add(1, SeqCst);
        self.uris.lock().unwrap().push(uri.to_string());
        if self.fail { Err(SourceError::Network("licencia".into())) } else { Ok(vec![2]) }
    }
}

fn b64(b: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::new();
    for c in b.chunks(3) {
        let n = (u32::from(c[0]) << 16) | (u32::from(*c.get(1).unwrap_or(&0)) << 8) | u32::from(*c.get(2).unwrap_or(&0));
        for k in 0..4 {
            s.push(if k <= c.len() { T[((n >> (18 - 6 * k)) & 63) as usize] as char } else { '=' });
        }
    }
    s
}

/// Playlist con dos claves: segmentos 0-1 con la clave A (kid 0xAA) y 2-3 con la B (kid 0xBB).
fn playlist() -> (apple_source::session::KeyedSessions, Registry, String, String) {
    let key = |kid: u8| {
        let mut h = vec![0x08, 0x01, 0x12, 0x10];
        h.extend_from_slice(&[kid; 16]);
        format!("data:;base64,{}", b64(&h))
    };
    let (ua, ub) = (key(0xAA), key(0xBB));
    let text = format!(
        "#EXTM3U\n#EXT-X-MAP:URI=\"i.mp4\"\n#EXT-X-KEY:METHOD=SAMPLE-AES-CTR,URI=\"{ua}\",KEYFORMAT=\"urn:uuid:edef8ba9-79d6-4ace-a3c8-27dcd51d21ed\"\n#EXTINF:1.0,\ns.mp4\n#EXTINF:1.0,\ns.mp4\n#EXT-X-KEY:METHOD=SAMPLE-AES-CTR,URI=\"{ub}\",KEYFORMAT=\"urn:uuid:edef8ba9-79d6-4ace-a3c8-27dcd51d21ed\"\n#EXTINF:1.0,\ns.mp4\n#EXTINF:1.0,\ns.mp4\n"
    );
    let Playlist::Media(m) = parse(&text, &Url::parse("https://x/p.m3u8").unwrap()).unwrap() else { panic!() };
    let reg: Registry = Arc::default();
    (KeyedSessions::from_playlist("1", &m, reg.clone()), reg, ua, ub)
}

fn sample(kid: u8) -> EncryptedSample<'static> {
    EncryptedSample { data: &[1], key_id: [kid; 16], iv: &[0; 8], subsamples: &[], scheme: EncryptionScheme::Cenc, pattern: None }
}

fn as_dec(d: &Arc<FakeDec>) -> Arc<dyn SampleDecrypt> {
    d.clone()
}

#[tokio::test]
async fn one_session_per_key_uri_with_its_own_init_data() {
    let (ks, reg, ua, ub) = playlist();
    let d = Arc::new(FakeDec::default());
    let dec = as_dec(&d);
    let s = FakeServer::default();
    assert_eq!(ks.uri_for_segment(1), Some(ua.as_str()));
    assert_eq!(ks.uri_for_segment(2), Some(ub.as_str()));
    assert_eq!(ks.kid(&ua), Some([0xAA; 16]));
    assert_eq!(ks.kid(&ub), Some([0xBB; 16]));

    assert_eq!(ks.decrypt(&dec, &s, &ua, &sample(0xAA)).await.unwrap(), vec![9]);
    assert_eq!(d.n_sessions.load(SeqCst), 1, "la clave B aún no se ha usado");
    assert_eq!(ks.decrypt(&dec, &s, &ub, &sample(0xBB)).await.unwrap(), vec![9]);
    assert_eq!(ks.decrypt(&dec, &s, &ub, &sample(0xBB)).await.unwrap(), vec![9]);
    assert_eq!(d.n_sessions.load(SeqCst), 2);
    assert_eq!(*s.uris.lock().unwrap(), vec![ua.clone(), ub.clone()], "licencia por URI de clave");
    assert!(d.init_of("s1").windows(16).any(|w| w == [0xAA; 16]));
    assert!(d.init_of("s2").windows(16).any(|w| w == [0xBB; 16]));
    assert_eq!(reg.lock().unwrap().len(), 2);

    ks.close_all(&dec).await;
    let mut closed = d.closed.lock().unwrap().clone();
    closed.sort();
    assert_eq!(closed, vec!["s1", "s2"]);
    assert!(reg.lock().unwrap().is_empty());
}

#[tokio::test]
async fn failed_renewal_closes_new_session() {
    // `license` falla en la renovación.
    let (ks, _reg, ua, _) = playlist();
    let d = Arc::new(FakeDec::default());
    let dec = as_dec(&d);
    ks.ensure(&dec, &FakeServer::default(), &ua).await.unwrap(); // s1
    let bad = FakeServer { fail: true, ..Default::default() };
    // kid sin licencia: NoKey, abre s2 y la licencia falla.
    assert!(ks.decrypt(&dec, &bad, &ua, &sample(0xCC)).await.is_err());
    assert_eq!(*d.closed.lock().unwrap(), vec!["s2"], "se cierra la sesión nueva y no la vieja");

    // `update` falla en la renovación.
    let (ks, _reg, ua, _) = playlist();
    let d = Arc::new(FakeDec::default());
    let dec = as_dec(&d);
    let ok = FakeServer::default();
    ks.ensure(&dec, &ok, &ua).await.unwrap(); // s1
    d.fail_update.store(true, SeqCst);
    assert!(ks.decrypt(&dec, &ok, &ua, &sample(0xCC)).await.is_err());
    assert_eq!(*d.closed.lock().unwrap(), vec!["s2"]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_no_key_renews_once() {
    let (ks, _reg, ua, _) = playlist();
    let ks = Arc::new(ks);
    let d = Arc::new(FakeDec { expire_first: true, rendezvous: Some(Barrier::new(2)), ..Default::default() });
    let dec = as_dec(&d);
    let s = Arc::new(FakeServer::default());
    // sesión inicial s1 (con licencia, pero "caducada" para el fake).
    ks.ensure(&dec, &*s, &ua).await.unwrap();
    assert_eq!(s.calls.load(SeqCst), 1);
    let mut tasks = Vec::new();
    for _ in 0..2 {
        let (ks, dec, s, ua) = (ks.clone(), dec.clone(), s.clone(), ua.clone());
        tasks.push(tokio::spawn(async move { ks.decrypt(&dec, &*s, &ua, &sample(0xAA)).await }));
    }
    for t in tasks {
        assert_eq!(t.await.unwrap().unwrap(), vec![9]);
    }
    assert_eq!(s.calls.load(SeqCst), 2, "una licencia inicial y una sola renovación");
    assert_eq!(d.n_sessions.load(SeqCst), 2);
    assert_eq!(*d.closed.lock().unwrap(), vec!["s1"]);
}

#[tokio::test]
async fn no_key_twice_is_error() {
    let (ks, _reg, ua, _) = playlist();
    let d = Arc::new(FakeDec::default());
    let dec = as_dec(&d);
    let s = FakeServer::default();
    let r = ks.decrypt(&dec, &s, &ua, &sample(0xCC)).await;
    assert!(matches!(r, Err(SourceError::Drm(_))));
    assert_eq!(s.calls.load(SeqCst), 2, "una licencia inicial y una renovación, no más");
}

#[test]
fn renewal_thread_does_not_keep_cdm_alive() {
    use apple_source::renew::spawn_renewal_thread;
    struct Flag(Arc<AtomicUsize>, FakeDec);
    impl Drop for Flag {
        fn drop(&mut self) {
            self.0.fetch_add(1, SeqCst);
        }
    }
    impl SampleDecrypt for Flag {
        fn decrypt_sample(&self, s: &EncryptedSample) -> Result<Vec<u8>, WidevineError> { self.1.decrypt_sample(s) }
        fn new_session(&self, i: &[u8]) -> Result<(String, Vec<u8>), WidevineError> { self.1.new_session(i) }
        fn update(&self, s: &str, l: &[u8]) -> Result<(), WidevineError> { self.1.update(s, l) }
        fn close(&self, s: &str) -> Result<(), WidevineError> { self.1.close(s) }
    }
    let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
    let dropped = Arc::new(AtomicUsize::new(0));
    let dec: Arc<dyn SampleDecrypt> = Arc::new(Flag(dropped.clone(), FakeDec::default()));
    let (tx, rx) = std::sync::mpsc::channel();
    let h = spawn_renewal_thread(rx, rt.handle().clone(), Arc::downgrade(&dec), Arc::new(FakeServer::default()), Arc::default());
    drop(dec);
    assert_eq!(dropped.load(SeqCst), 1, "el hilo de renovación no retiene el CDM");
    drop(tx);
    h.join().unwrap();
}
