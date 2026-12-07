//! Lógica pura de la página «Recently Added» / «Recently Played»: de un `RecentItem` a los
//! textos de la tarjeta, el destino de las acciones y la ficha que abre un clic.
use am_api::RecentItem;

use super::actions::Target;
use super::detail::DetailRef;
use crate::tr::tr;

/// Título y subtítulo de la tarjeta (álbum: artista; playlist: curador, o vacío; station: «Emisora»).
pub fn card_texts(item: &RecentItem) -> (String, String) {
    match item {
        RecentItem::Album(a) => (a.name.clone(), a.artist_name.clone()),
        RecentItem::Playlist(p) => (p.name.clone(), p.curator_name.clone().unwrap_or_default()),
        RecentItem::Station(s) => (s.name.clone(), tr("station-kind")),
    }
}

/// Destino de las acciones compartidas (doble clic, menú).
pub fn target(item: &RecentItem) -> Target {
    match item {
        RecentItem::Album(a) => Target::album(a),
        RecentItem::Playlist(p) => Target::Playlist { id: p.id.clone() },
        RecentItem::Station(s) => Target::Station { id: s.id.clone(), name: s.name.clone() },
    }
}

/// Ficha que abre un clic: ids de biblioteca (`l.…`, `p.…`) y de catálogo los resuelve `detail`
/// por prefijo. Una station no tiene ficha (`None`).
pub fn detail_ref(item: &RecentItem) -> Option<DetailRef> {
    match item {
        RecentItem::Album(a) => Some(DetailRef::Album(a.id.clone())),
        RecentItem::Playlist(p) => Some(DetailRef::Playlist(p.id.clone())),
        RecentItem::Station(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use am_api::{Album, Playlist, Station};

    fn album(id: &str) -> RecentItem {
        RecentItem::Album(Album { id: id.into(), name: "Disco".into(), artist_name: "Artista".into(), track_count: 1, artwork: None, release_date: None, catalog_id: None, artist_id: None })
    }

    fn playlist(curator: Option<&str>) -> RecentItem {
        RecentItem::Playlist(Playlist {
            id: "pl.1".into(),
            name: "Lista".into(),
            curator_name: curator.map(Into::into),
            description: None,
            artwork: None,
        })
    }

    fn station() -> RecentItem {
        RecentItem::Station(Station { id: "ra.1".into(), name: "Emisora X".into(), kind: "artist".into(), is_live: false, artwork: None })
    }

    #[test]
    fn station_card_shows_name_and_emisora() {
        assert_eq!(card_texts(&station()), ("Emisora X".into(), "Emisora".into()));
    }

    #[test]
    fn station_target_and_no_detail() {
        assert!(matches!(target(&station()), Target::Station { id, name } if id == "ra.1" && name == "Emisora X"));
        assert_eq!(detail_ref(&station()), None);
    }

    #[test]
    fn album_card_shows_artist() {
        assert_eq!(card_texts(&album("l.1")), ("Disco".into(), "Artista".into()));
    }

    #[test]
    fn playlist_card_shows_curator_or_nothing() {
        assert_eq!(card_texts(&playlist(Some("Apple Music"))), ("Lista".into(), "Apple Music".into()));
        assert_eq!(card_texts(&playlist(None)), ("Lista".into(), String::new()));
    }

    #[test]
    fn targets_and_details_follow_the_item_id() {
        assert_eq!(detail_ref(&album("l.9")), Some(DetailRef::Album("l.9".into())));
        assert_eq!(detail_ref(&playlist(None)), Some(DetailRef::Playlist("pl.1".into())));
        assert!(matches!(target(&playlist(None)), Target::Playlist { id } if id == "pl.1"));
        assert!(matches!(target(&album("l.9")), Target::Album { id, .. } if id == "l.9"));
    }
}
