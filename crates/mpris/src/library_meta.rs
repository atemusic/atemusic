//! Adaptador `MetadataSource` sobre `library` (feature `library`).
//!
//! Solo lee la caché (`meta` es síncrona). Si la carátula no está en disco,
//! devuelve la URL https a 512 px y lanza la descarga en el runtime para la
//! próxima vez. Las descargas en curso se recuerdan para no repetirlas.

use std::collections::HashMap;
use std::time::{Duration, Instant};
use std::sync::{Arc, Mutex};

use cache::Cache;
use library::{Artwork, Library};

use crate::{MetadataSource, TrackInfo};

const ART_PX: u32 = 512;
/// Espera mínima antes de reintentar la descarga de una carátula que falló.
const RETRY_AFTER: Duration = Duration::from_secs(60);

pub struct LibraryMeta {
    library: Library,
    cache: Arc<Cache>,
    rt: tokio::runtime::Handle,
    /// Por URL: `None` mientras se descarga; `Some(t)` si falló, y no se reintenta antes de `t`.
    in_flight: Arc<Mutex<HashMap<String, Option<Instant>>>>,
}

impl LibraryMeta {
    /// `cache` debe ser la misma caché que usa `library`.
    pub fn new(library: Library, cache: Arc<Cache>, rt: tokio::runtime::Handle) -> Self {
        LibraryMeta { library, cache, rt, in_flight: Arc::new(Mutex::new(HashMap::new())) }
    }

    fn art_url(&self, art: &Artwork) -> String {
        if let Some(p) = self.cache.artwork().get(&art.url, ART_PX) {
            if let Ok(u) = url::Url::from_file_path(&p) {
                return u.to_string();
            }
        }
        let key = art.url_for(ART_PX);
        let fresh = self
            .in_flight
            .lock()
            .map(|mut s| {
                let due = match s.get(&key) {
                    None => true,
                    Some(None) => false,
                    Some(Some(t)) => Instant::now() >= *t,
                };
                if due {
                    s.insert(key.clone(), None);
                }
                due
            })
            .unwrap_or(false);
        if fresh {
            let lib = self.library.clone();
            let art = art.clone();
            let in_flight = Arc::clone(&self.in_flight);
            self.rt.spawn(async move {
                let ok = lib.artwork_file(&art, ART_PX).await.is_some();
                if let Ok(mut s) = in_flight.lock() {
                    let key = art.url_for(ART_PX);
                    if ok {
                        s.remove(&key);
                    } else {
                        s.insert(key, Some(Instant::now() + RETRY_AFTER));
                    }
                }
            });
        }
        key
    }
}

impl MetadataSource for LibraryMeta {
    fn meta(&self, id: &str) -> Option<TrackInfo> {
        let m = self.library.track_meta_cached(id)?;
        let art_url = m.artwork.as_ref().map(|a| self.art_url(a));
        Some(TrackInfo { title: m.title, artist: m.artist, album: m.album, art_url })
    }
}
