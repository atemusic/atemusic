//! Tipo de pista (Apple / episodio / emisora) y datos de las pistas locales, en un solo sitio.
use std::collections::HashMap;
use std::sync::Arc;

use library::{Artwork, TrackMeta};
use mpris::TrackInfo;
use podcasts::model::episode_of;
use radio::model::station_of;

/// Tipo de una pista según su id; lleva el id sin prefijo (salvo `Apple`, que es el id completo).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaKind<'a> {
    Apple(&'a str),
    Episode(&'a str),
    Station(&'a str),
}

/// Clasifica un id reutilizando los reconocedores de prefijo de `podcasts` y `radio`.
pub fn kind_of(id: &str) -> MediaKind<'_> {
    if let Some(ep) = episode_of(id) {
        MediaKind::Episode(ep)
    } else if let Some(st) = station_of(id) {
        MediaKind::Station(st)
    } else {
        MediaKind::Apple(id)
    }
}

/// Carátula con URL completa (sin plantilla de tamaño).
pub fn plain_art(url: impl Into<String>) -> Artwork {
    Artwork { url: url.into(), width: 0, height: 0 }
}

/// Datos de las pistas locales (episodios y emisoras), leídos de sus almacenes SQLite.
#[derive(Clone)]
pub struct LocalMeta {
    podcasts: Arc<podcasts::store::Store>,
    radio: Arc<radio::store::Store>,
}

impl LocalMeta {
    pub fn new(podcasts: Arc<podcasts::store::Store>, radio: Arc<radio::store::Store>) -> Self {
        LocalMeta { podcasts, radio }
    }

    /// Metadatos de una pista local (bloqueante). `None` para Apple o si no está en la base.
    pub fn meta(&self, id: &str) -> Option<TrackMeta> {
        match kind_of(id) {
            MediaKind::Apple(_) => None,
            MediaKind::Episode(ep_id) => {
                let ep = self.podcasts.episode(ep_id).ok()??;
                let show = self.podcasts.show(&ep.show_id).ok().flatten();
                let show_title = show.as_ref().map(|s| s.title.clone()).unwrap_or_default();
                let art = ep.artwork_url.clone().or_else(|| show.and_then(|s| s.artwork_url));
                Some(TrackMeta {
                    id: id.to_owned(),
                    title: ep.title,
                    artist: show_title.clone(),
                    album: show_title,
                    duration: ep.duration.unwrap_or_default(),
                    artwork: art.map(plain_art),
                })
            }
            MediaKind::Station(st_id) => {
                let st = self.radio.station(st_id).ok()??;
                Some(TrackMeta {
                    id: id.to_owned(),
                    title: st.name.clone(),
                    artist: st.name,
                    album: crate::tr::tr("radio-album-name"),
                    duration: Default::default(),
                    artwork: st.favicon_url.map(plain_art),
                })
            }
        }
    }

    /// Como `meta` para varios ids (bloqueante); los de Apple y los ausentes se omiten.
    pub fn meta_batch(&self, ids: &[String]) -> HashMap<String, TrackMeta> {
        ids.iter().filter_map(|id| self.meta(id).map(|m| (id.clone(), m))).collect()
    }
}

/// Datos MPRIS de una pista local. Solo para pistas locales: las de Apple llevan plantilla
/// de carátula y van por `LibraryMeta`.
pub fn track_info(m: &TrackMeta) -> TrackInfo {
    TrackInfo {
        title: m.title.clone(),
        artist: m.artist.clone(),
        album: m.album.clone(),
        art_url: m.artwork.as_ref().map(|a| a.url.clone()),
    }
}
