//! Renovación de licencia ante `NoKey`, y atención a las renovaciones que pide el CDM.
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Weak};
use std::thread::JoinHandle;

use am_api::{AppleMusicClient, LicenseRequest};
use player::source::SourceError;
use tokio::runtime::Handle;
use widevine::{CdmEvent, WidevineError};

use crate::session::{KeySlot, Registry};

#[async_trait::async_trait]
pub trait LicenseServer: Send + Sync {
    async fn license(&self, challenge: Vec<u8>, key_uri: &str, adam_id: &str) -> Result<Vec<u8>, SourceError>;
}

#[async_trait::async_trait]
impl LicenseServer for AppleMusicClient {
    async fn license(&self, challenge: Vec<u8>, key_uri: &str, adam_id: &str) -> Result<Vec<u8>, SourceError> {
        self.acquire_license(&LicenseRequest {
            challenge,
            key_uri: key_uri.to_string(),
            adam_id: adam_id.to_string(),
        })
        .await
        .map_err(crate::map_api_error)
    }
}

/// Operaciones del CDM que necesita la renovación (implementadas por un fake en los tests).
/// Son bloqueantes: desde tareas tokio se llaman siempre con `spawn_blocking`.
pub trait SampleDecrypt: Send + Sync {
    fn decrypt_sample(&self, sample: &widevine::EncryptedSample) -> Result<Vec<u8>, WidevineError>;
    /// Crea una sesión nueva con el init data dado y devuelve (session_id, reto).
    fn new_session(&self, init_data: &[u8]) -> Result<(String, Vec<u8>), WidevineError>;
    fn update(&self, session_id: &str, license: &[u8]) -> Result<(), WidevineError>;
    fn close(&self, session_id: &str) -> Result<(), WidevineError>;
}

impl SampleDecrypt for widevine::Cdm {
    fn decrypt_sample(&self, s: &widevine::EncryptedSample) -> Result<Vec<u8>, WidevineError> {
        self.decrypt(s)
    }
    fn new_session(&self, init_data: &[u8]) -> Result<(String, Vec<u8>), WidevineError> {
        self.create_session(init_data)
    }
    fn update(&self, session_id: &str, license: &[u8]) -> Result<(), WidevineError> {
        self.update_session(session_id, license)
    }
    fn close(&self, session_id: &str) -> Result<(), WidevineError> {
        self.close_session(session_id)
    }
}

pub fn drm(e: WidevineError) -> SourceError {
    SourceError::Drm(e.to_string())
}

/// Ejecuta una llamada bloqueante al CDM en el pool de bloqueo de tokio.
pub async fn blocking<T, F>(dec: &Arc<dyn SampleDecrypt>, f: F) -> Result<T, SourceError>
where
    T: Send + 'static,
    F: FnOnce(&dyn SampleDecrypt) -> T + Send + 'static,
{
    let d = dec.clone();
    tokio::task::spawn_blocking(move || f(&*d))
        .await
        .map_err(|e| SourceError::Drm(format!("CDM task: {e}")))
}

async fn decrypt_blocking(dec: &Arc<dyn SampleDecrypt>, s: &widevine::EncryptedSample<'_>) -> Result<Vec<u8>, WidevineError> {
    let (data, iv, subs) = (s.data.to_vec(), s.iv.to_vec(), s.subsamples.to_vec());
    let (key_id, scheme, pattern) = (s.key_id, s.scheme, s.pattern);
    blocking(dec, move |d| {
        d.decrypt_sample(&widevine::EncryptedSample { data: &data, key_id, iv: &iv, subsamples: &subs, scheme, pattern })
    })
    .await
    .map_err(|e| WidevineError::Cdm(e.to_string()))?
}

/// Abre una sesión, pide la licencia y la instala. La sesión se cierra en todos los
/// caminos de error.
pub async fn open_session(
    dec: &Arc<dyn SampleDecrypt>,
    server: &dyn LicenseServer,
    init_data: &[u8],
    key_uri: &str,
    adam_id: &str,
) -> Result<String, SourceError> {
    let init = init_data.to_vec();
    let (sid, challenge) = blocking(dec, move |d| d.new_session(&init)).await?.map_err(drm)?;
    let close = |dec: &Arc<dyn SampleDecrypt>, sid: String| {
        let dec = dec.clone();
        async move {
            let _ = blocking(&dec, move |d| d.close(&sid)).await;
        }
    };
    let lic = match server.license(challenge, key_uri, adam_id).await {
        Ok(l) => l,
        Err(e) => {
            close(dec, sid).await;
            return Err(e);
        }
    };
    let (s2, l2) = (sid.clone(), lic);
    match blocking(dec, move |d| d.update(&s2, &l2)).await {
        Ok(Ok(())) => Ok(sid),
        Ok(Err(e)) => {
            close(dec, sid).await;
            Err(drm(e))
        }
        Err(e) => {
            close(dec, sid).await;
            Err(e)
        }
    }
}

/// Descifra con la clave de `slot`; ante `NoKey` renueva la sesión **una vez** (las
/// renovaciones de una misma clave se serializan: si otra tarea ya renovó mientras
/// esperábamos, solo se reintenta) y reintenta. Devuelve el descifrado.
pub async fn decrypt_with_renewal(
    dec: &Arc<dyn SampleDecrypt>,
    server: &dyn LicenseServer,
    sample: &widevine::EncryptedSample<'_>,
    slot: &KeySlot,
    adam_id: &str,
    registry: &Registry,
) -> Result<Vec<u8>, SourceError> {
    let seen = slot.generation();
    match decrypt_blocking(dec, sample).await {
        Ok(v) => return Ok(v),
        Err(WidevineError::NoKey) => {}
        Err(e) => return Err(drm(e)),
    }
    {
        let mut cur = slot.lock_session().await;
        if slot.generation() == seen {
            let init = slot.init_data.as_deref().ok_or_else(|| SourceError::Format("key without Widevine init data".into()))?;
            let sid = open_session(dec, server, init, &slot.key_uri, adam_id).await?;
            let old = std::mem::replace(&mut *cur, sid.clone());
            slot.bump();
            crate::session::swap_registered(registry, &old, &sid, adam_id, &slot.key_uri);
            if !old.is_empty() {
                let _ = blocking(dec, move |d| d.close(&old)).await;
            }
        }
    }
    decrypt_blocking(dec, sample).await.map_err(drm)
}

/// Hilo que atiende `CdmEvent::LicenseRenewal`. Solo guarda una referencia débil al
/// CDM: así el `Drop` del `Cdm` se ejecuta cuando sus dueños lo sueltan, y con él se
/// cierra el canal de eventos y el hilo termina.
pub fn spawn_renewal_thread(
    rx: Receiver<CdmEvent>,
    rt: Handle,
    dec: Weak<dyn SampleDecrypt>,
    server: Arc<dyn LicenseServer>,
    registry: Registry,
) -> JoinHandle<()> {
    std::thread::spawn(move || {
        while let Ok(ev) = rx.recv() {
            let CdmEvent::LicenseRenewal { session_id, message } = ev else { continue };
            let info = registry.lock().ok().and_then(|m| m.get(&session_id).cloned());
            let (Some(info), Some(dec)) = (info, dec.upgrade()) else { continue };
            let server = server.clone();
            rt.spawn(async move {
                if let Ok(lic) = server.license(message, &info.key_uri, &info.adam_id).await {
                    let _ = blocking(&dec, move |d| d.update(&session_id, &lic)).await;
                }
            });
        }
    })
}
