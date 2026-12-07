use std::sync::Mutex;

use am_auth::{
    resolve_user_session, KeyringStore, MemoryStore, StoreError, TokenSource, UserTokenStore,
};

static ENV_LOCK: Mutex<()> = Mutex::new(());
const VAR: &str = "ATEMUSIC_MEDIA_USER_TOKEN";

struct Unavailable;
impl UserTokenStore for Unavailable {
    fn load(&self) -> Result<Option<String>, StoreError> {
        Err(StoreError::Unavailable("sin secret service".into()))
    }
    fn save(&self, _: &str) -> Result<(), StoreError> {
        Err(StoreError::Unavailable("sin secret service".into()))
    }
    fn clear(&self) -> Result<(), StoreError> {
        Err(StoreError::Unavailable("sin secret service".into()))
    }
}

fn with_env<T>(val: Option<&str>, f: impl FnOnce() -> T) -> T {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    match val {
        Some(v) => std::env::set_var(VAR, v),
        None => std::env::remove_var(VAR),
    }
    let r = f();
    std::env::remove_var(VAR);
    r
}

#[test]
fn env_wins_over_store() {
    let store = MemoryStore::default();
    store.save("from-store").unwrap();
    let (s, src) = with_env(Some("from-env"), || resolve_user_session(&store))
        .unwrap()
        .unwrap();
    assert_eq!(s.media_user_token, "from-env");
    assert_eq!(src, TokenSource::Env);
}

#[test]
fn store_used_when_no_env() {
    let store = MemoryStore::default();
    store.save("from-store").unwrap();
    let (s, src) = with_env(None, || resolve_user_session(&store))
        .unwrap()
        .unwrap();
    assert_eq!(s.media_user_token, "from-store");
    assert_eq!(src, TokenSource::Store);
}

#[test]
fn none_when_empty() {
    let store = MemoryStore::default();
    assert!(with_env(None, || resolve_user_session(&store))
        .unwrap()
        .is_none());
    // Variable vacía cuenta como ausente.
    assert!(with_env(Some(""), || resolve_user_session(&store))
        .unwrap()
        .is_none());
}

#[test]
fn resolve_falls_back_when_store_unavailable() {
    assert!(with_env(None, || resolve_user_session(&Unavailable))
        .unwrap()
        .is_none());
    // Con variable de entorno, ni siquiera se consulta el store.
    let (_, src) = with_env(Some("e"), || resolve_user_session(&Unavailable))
        .unwrap()
        .unwrap();
    assert_eq!(src, TokenSource::Env);
}

#[test]
fn memory_store_roundtrip() {
    let s = MemoryStore::default();
    assert_eq!(s.load().unwrap(), None);
    s.save("abc").unwrap();
    assert_eq!(s.load().unwrap().as_deref(), Some("abc"));
    s.clear().unwrap();
    assert_eq!(s.load().unwrap(), None);
}

/// Necesita un Secret Service desbloqueado. Usa un store con atributos de prueba
/// distintos de los reales, para no tocar el token del usuario.
#[test]
#[ignore]
fn live_keyring_roundtrip() {
    let s = KeyringStore::for_test("atemusic-test");
    s.save("valor-de-prueba").unwrap();
    assert_eq!(s.load().unwrap().as_deref(), Some("valor-de-prueba"));
    s.save("valor-2").unwrap();
    assert_eq!(s.load().unwrap().as_deref(), Some("valor-2"));
    s.clear().unwrap();
    assert_eq!(s.load().unwrap(), None);
}
