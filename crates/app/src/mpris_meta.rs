//! Metadatos MPRIS: Apple desde `library`; episodios y emisoras desde sus almacenes locales.
use std::sync::Arc;

use cache::Cache;
use library::Library;
use mpris::library_meta::LibraryMeta;
use mpris::{MetadataSource, TrackInfo};
use podcasts::store::Store;

use crate::vm::media::{kind_of, track_info, LocalMeta, MediaKind};

pub struct CompositeMeta {
    library: LibraryMeta,
    local: LocalMeta,
}

impl CompositeMeta {
    pub fn new(library: Library, cache: Arc<Cache>, rt: tokio::runtime::Handle, store: Arc<Store>, radio: Arc<radio::store::Store>) -> Self {
        CompositeMeta { library: LibraryMeta::new(library, cache, rt), local: LocalMeta::new(store, radio) }
    }
}

impl MetadataSource for CompositeMeta {
    /// Lectura puntual de SQLite para las locales; `meta` es síncrona.
    fn meta(&self, id: &str) -> Option<TrackInfo> {
        match kind_of(id) {
            MediaKind::Apple(_) => self.library.meta(id),
            MediaKind::Episode(_) | MediaKind::Station(_) => self.local.meta(id).map(|m| track_info(&m)),
        }
    }
}
