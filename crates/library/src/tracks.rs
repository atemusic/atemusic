//! Metadatos de pista (MPRIS / interfaz) y carátulas en disco.
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use tokio::sync::watch;

use am_api::{Artwork, Song};

use crate::{Library, SONG};

#[derive(Debug, Clone, PartialEq)]
pub struct TrackMeta {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration: Duration,
    pub artwork: Option<Artwork>,
}

impl From<&Song> for TrackMeta {
    fn from(s: &Song) -> Self {
        TrackMeta {
            id: s.id.clone(),
            title: s.name.clone(),
            artist: s.artist_name.clone(),
            album: s.album_name.clone(),
            duration: Duration::from_millis(s.duration_ms),
            artwork: s.artwork.clone(),
        }
    }
}

/// Espera por defecto antes de volver a pedir metadatos que fallaron.
pub(crate) const META_RETRY: Duration = Duration::from_secs(60);

/// Estado compartido de las peticiones de metadatos: ids en vuelo y ids fallidos.
#[derive(Default)]
pub(crate) struct MetaState {
    inner: Mutex<MetaInner>,
}

#[derive(Default)]
struct MetaInner {
    /// Id → receptor que se cierra cuando termina la petición que lo trae.
    inflight: HashMap<String, watch::Receiver<()>>,
    /// Id → instante del último fallo.
    failed: HashMap<String, Instant>,
}

/// Libera los ids reclamados al terminar (o si la tarea cae) y despierta a los que esperan.
struct Claim<'a> {
    state: &'a MetaState,
    ids: Vec<String>,
    _tx: watch::Sender<()>,
}

impl Drop for Claim<'_> {
    fn drop(&mut self) {
        let mut g = self.state.inner.lock().unwrap_or_else(|e| e.into_inner());
        for id in &self.ids {
            g.inflight.remove(id);
        }
        // `_tx` se suelta después de este cuerpo: los receptores ya ven los ids libres.
    }
}

impl Library {
    /// Lectura de caché **síncrona** (una fila indexada de SQLite). Existe para consumidores
    /// síncronos como `MetadataSource` de MPRIS; desde código asíncrono usa
    /// [`Library::track_meta`] o [`Library::track_meta_batch`], que leen en `spawn_blocking`.
    pub fn track_meta_cached(&self, id: &str) -> Option<TrackMeta> {
        let c = self.ctx.cache.get_entity::<Song>(SONG, id).ok()??;
        Some(TrackMeta::from(&c.value))
    }

    /// Caché primero; si no está, pide la canción al catálogo y la guarda.
    pub async fn track_meta(&self, id: &str) -> Option<TrackMeta> {
        self.track_meta_batch(&[id.to_string()]).await.remove(id)
    }

    /// Metadatos de varias canciones: una consulta a la caché, un único lote a la API con los
    /// que faltan y una transacción para guardarlos. Los ids que ya están pidiéndose en otra
    /// llamada se esperan en vez de repetirse; los que fallaron no se reintentan hasta pasada
    /// la espera (60 s por defecto, ver [`Library::with_meta_retry`]). Los ids sin datos no
    /// aparecen en el resultado.
    pub async fn track_meta_batch(&self, ids: &[String]) -> HashMap<String, TrackMeta> {
        let mut uniq: Vec<String> = Vec::with_capacity(ids.len());
        let mut seen = HashSet::new();
        for id in ids {
            if seen.insert(id.as_str()) {
                uniq.push(id.clone());
            }
        }
        let mut out = HashMap::new();
        let mut missing = self.read_metas(&uniq, &mut out).await;
        if missing.is_empty() {
            return out;
        }

        // Reparto de los que faltan: propios (los pido yo), ajenos (ya en vuelo) y fallidos (se omiten).
        let state = &self.ctx.meta;
        let (tx, rx) = watch::channel(());
        let mut mine = Vec::new();
        let mut waiting = Vec::new();
        {
            let mut g = state.inner.lock().unwrap_or_else(|e| e.into_inner());
            let wait = self.meta_retry;
            g.failed.retain(|_, at| at.elapsed() < wait);
            for id in std::mem::take(&mut missing) {
                if g.failed.contains_key(&id) {
                    continue;
                }
                if let Some(r) = g.inflight.get(&id) {
                    waiting.push(r.clone());
                } else {
                    g.inflight.insert(id.clone(), rx.clone());
                    mine.push(id);
                }
            }
        }
        let claim = Claim { state, ids: mine.clone(), _tx: tx };

        if !mine.is_empty() {
            let result = self.ctx.api.songs(&self.storefront, &mine).await;
            let mut fetched = Vec::new();
            let mut failed: Vec<String> = Vec::new();
            match result {
                Ok(songs) => {
                    for s in &songs {
                        out.insert(s.id.clone(), TrackMeta::from(s));
                    }
                    failed.extend(mine.iter().filter(|id| !out.contains_key(*id)).cloned());
                    fetched = songs;
                }
                Err(_) => failed.extend(mine.iter().cloned()),
            }
            if !failed.is_empty() {
                let mut g = state.inner.lock().unwrap_or_else(|e| e.into_inner());
                let now = Instant::now();
                for id in failed {
                    g.failed.insert(id, now);
                }
            }
            if !fetched.is_empty() {
                self.store_songs(fetched).await;
            }
        }
        drop(claim);

        if !waiting.is_empty() {
            for mut r in waiting {
                let _ = r.changed().await; // `Err` = el dueño terminó y soltó el emisor.
            }
            let again: Vec<String> = uniq.iter().filter(|id| !out.contains_key(*id)).cloned().collect();
            self.read_metas(&again, &mut out).await;
        }
        out
    }

    /// Lee `ids` de la caché con una consulta (en `spawn_blocking`), añade los hallados a `out`
    /// y devuelve los que faltan.
    async fn read_metas(&self, ids: &[String], out: &mut HashMap<String, TrackMeta>) -> Vec<String> {
        let q = ids.to_vec();
        let found = self.blocking(move |c| c.get_entities::<Song>(SONG, &q).ok()).await.flatten();
        let mut missing = Vec::new();
        match found {
            Some(found) => {
                for (id, e) in ids.iter().zip(found) {
                    match e {
                        Some(e) => {
                            out.insert(id.clone(), TrackMeta::from(&e.value));
                        }
                        None => missing.push(id.clone()),
                    }
                }
            }
            None => missing.extend(ids.iter().cloned()),
        }
        missing
    }

    /// Fichero de carátula: disco o descarga (no hace falta token). Nunca deja ficheros a medias.
    pub async fn artwork_file(&self, art: &Artwork, px: u32) -> Option<PathBuf> {
        let store = self.ctx.cache.artwork();
        if let Some(p) = store.get(&art.url, px) {
            return Some(p);
        }
        let resp = self.http.get(art.url_for(px)).send().await.ok()?.error_for_status().ok()?;
        let bytes = resp.bytes().await.ok()?;
        if bytes.is_empty() {
            return None;
        }
        let mut bytes = bytes.to_vec();
        // Sin plantilla el servidor devuelve la imagen entera (hasta 3000 px): se reduce antes de cachear.
        if !art.url.contains("{w}") {
            if let Some(shrink) = self.art_shrinker.clone() {
                let orig = bytes.clone();
                bytes = tokio::task::spawn_blocking(move || shrink(orig, px)).await.ok().flatten().unwrap_or(bytes);
            }
        }
        store.put(&art.url, px, &bytes).ok()
    }
}
