//! Sesiones del CDM de una pista: una por URI de clave (`EXT-X-KEY`), creadas al vuelo.
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use player::hls::{widevine_init_data, widevine_key_id, MediaPlaylist};
use player::source::SourceError;

use crate::renew::{blocking, decrypt_with_renewal, open_session, LicenseServer, SampleDecrypt};

#[derive(Clone)]
pub struct SessionInfo {
    pub adam_id: String,
    pub key_uri: String,
}

/// Sesiones vivas por id, para atender las renovaciones que pide el CDM.
pub type Registry = Arc<Mutex<HashMap<String, SessionInfo>>>;

pub(crate) fn swap_registered(reg: &Registry, old: &str, new: &str, adam_id: &str, key_uri: &str) {
    if let Ok(mut m) = reg.lock() {
        m.remove(old);
        m.insert(new.to_string(), SessionInfo { adam_id: adam_id.to_string(), key_uri: key_uri.to_string() });
    }
}

/// Una clave de la playlist y su sesión (vacía hasta que se crea).
pub struct KeySlot {
    pub key_uri: String,
    pub init_data: Option<Vec<u8>>,
    pub kid: Option<[u8; 16]>,
    session: tokio::sync::Mutex<String>,
    generation: AtomicU64,
}

impl KeySlot {
    pub(crate) fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }
    pub(crate) fn bump(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
    }
    pub(crate) async fn lock_session(&self) -> tokio::sync::MutexGuard<'_, String> {
        self.session.lock().await
    }
}

pub struct KeyedSessions {
    adam_id: String,
    registry: Registry,
    /// URI de la clave de cada segmento (`None` si no hay).
    seg_uris: Vec<Option<String>>,
    slots: HashMap<String, KeySlot>,
}

impl KeyedSessions {
    pub fn from_playlist(adam_id: &str, media: &MediaPlaylist, registry: Registry) -> Self {
        let mut slots = HashMap::new();
        let seg_uris = media
            .segments
            .iter()
            .map(|s| {
                let key = s.key.as_ref().or(media.key.as_ref())?;
                slots.entry(key.uri.clone()).or_insert_with(|| KeySlot {
                    key_uri: key.uri.clone(),
                    init_data: widevine_init_data(key),
                    kid: widevine_key_id(key),
                    session: tokio::sync::Mutex::new(String::new()),
                    generation: AtomicU64::new(0),
                });
                Some(key.uri.clone())
            })
            .collect();
        KeyedSessions { adam_id: adam_id.to_string(), registry, seg_uris, slots }
    }

    pub fn uri_for_segment(&self, index: usize) -> Option<&str> {
        self.seg_uris.get(index)?.as_deref()
    }

    /// Key id de la clave, si se pudo extraer de su URI.
    pub fn kid(&self, uri: &str) -> Option<[u8; 16]> {
        self.slots.get(uri)?.kid
    }

    fn slot(&self, uri: &str) -> Result<&KeySlot, SourceError> {
        self.slots.get(uri).ok_or_else(|| SourceError::Format("unknown key".into()))
    }

    /// Crea la sesión de la clave si aún no existe.
    pub async fn ensure(
        &self,
        dec: &Arc<dyn SampleDecrypt>,
        server: &dyn LicenseServer,
        uri: &str,
    ) -> Result<(), SourceError> {
        let slot = self.slot(uri)?;
        let mut cur = slot.lock_session().await;
        if !cur.is_empty() {
            return Ok(());
        }
        let init = slot
            .init_data
            .as_deref()
            .ok_or_else(|| SourceError::Format("EXT-X-KEY without Widevine init data".into()))?;
        let sid = open_session(dec, server, init, &slot.key_uri, &self.adam_id).await?;
        swap_registered(&self.registry, "", &sid, &self.adam_id, &slot.key_uri);
        *cur = sid;
        slot.bump();
        Ok(())
    }

    /// Descifra con la sesión de la clave `uri` (creándola si hace falta).
    pub async fn decrypt(
        &self,
        dec: &Arc<dyn SampleDecrypt>,
        server: &dyn LicenseServer,
        uri: &str,
        sample: &widevine::EncryptedSample<'_>,
    ) -> Result<Vec<u8>, SourceError> {
        self.ensure(dec, server, uri).await?;
        decrypt_with_renewal(dec, server, sample, self.slot(uri)?, &self.adam_id, &self.registry).await
    }

    /// Cierra todas las sesiones abiertas.
    pub async fn close_all(&self, dec: &Arc<dyn SampleDecrypt>) {
        for slot in self.slots.values() {
            let sid = std::mem::take(&mut *slot.lock_session().await);
            if sid.is_empty() {
                continue;
            }
            if let Ok(mut m) = self.registry.lock() {
                m.remove(&sid);
            }
            let _ = blocking(dec, move |d| d.close(&sid)).await;
        }
    }
}
