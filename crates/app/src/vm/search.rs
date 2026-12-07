//! View-model de la búsqueda: debounce de 300 ms y descarte de respuestas obsoletas.
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::{Duration, Instant};

use am_api::{Album, Artist, Playlist, SearchResults, Song};
use podcasts::SearchHit;
use radio::model::Station;

use crate::tr::tr;

/// Espera sin cambios en el texto antes de lanzar la consulta.
pub const DEBOUNCE: Duration = Duration::from_millis(300);

/// Elementos máximos por sección antes de «Ver todas».
pub const MAX_PER_SECTION: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SectionKind {
    Songs,
    Artists,
    Albums,
    Playlists,
    Podcasts,
    Radios,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SectionItems {
    Songs(Vec<Song>),
    Artists(Vec<Artist>),
    Albums(Vec<Album>),
    Playlists(Vec<Playlist>),
    Podcasts(Vec<SearchHit>),
    Radios(Vec<Station>),
}

/// Sección ya recortada: `has_more` indica que hay más de `MAX_PER_SECTION` en total.
#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    pub kind: SectionKind,
    pub items: SectionItems,
    pub has_more: bool,
    pub expanded: bool,
}

fn cut<T: Clone>(v: &[T], expanded: bool) -> (Vec<T>, bool) {
    let n = if expanded { v.len() } else { v.len().min(MAX_PER_SECTION) };
    (v[..n].to_vec(), v.len() > MAX_PER_SECTION)
}

/// Sección de podcasts o radios (las que no vienen de Apple); `None` si está vacía.
fn extra_section<T: Clone>(
    kind: SectionKind,
    v: &[T],
    expanded: &HashSet<SectionKind>,
    wrap: fn(Vec<T>) -> SectionItems,
) -> Option<Section> {
    if v.is_empty() {
        return None;
    }
    let exp = expanded.contains(&kind);
    let (items, has_more) = cut(v, exp);
    Some(Section { kind, items: wrap(items), has_more, expanded: exp && has_more })
}

/// Respuesta de una fuente que puede no haber llegado o haber fallado.
#[derive(Debug, Clone, PartialEq)]
enum Slot<T> {
    Pending,
    Done(Vec<T>),
    Failed,
}

impl<T> Slot<T> {
    fn items(&self) -> &[T] {
        match self {
            Slot::Done(v) => v,
            _ => &[],
        }
    }
    fn arrived(&self) -> bool {
        !matches!(self, Slot::Pending)
    }
}

/// Secciones no vacías en el orden canciones → artistas → álbumes → playlists.
pub fn sections(r: &SearchResults, expanded: &HashSet<SectionKind>) -> Vec<Section> {
    let mut out = Vec::new();
    let mut push = |kind: SectionKind, len: usize, make: &dyn Fn(bool) -> (SectionItems, bool)| {
        if len == 0 {
            return;
        }
        let expanded = expanded.contains(&kind);
        let (items, has_more) = make(expanded);
        out.push(Section { kind, items, has_more, expanded: expanded && has_more });
    };
    push(SectionKind::Songs, r.songs.len(), &|e| {
        let (v, m) = cut(&r.songs, e);
        (SectionItems::Songs(v), m)
    });
    push(SectionKind::Artists, r.artists.len(), &|e| {
        let (v, m) = cut(&r.artists, e);
        (SectionItems::Artists(v), m)
    });
    push(SectionKind::Albums, r.albums.len(), &|e| {
        let (v, m) = cut(&r.albums, e);
        (SectionItems::Albums(v), m)
    });
    push(SectionKind::Playlists, r.playlists.len(), &|e| {
        let (v, m) = cut(&r.playlists, e);
        (SectionItems::Playlists(v), m)
    });
    out
}

/// Máximo de tarjetas en «Top Results».
pub const MAX_TOP: usize = 6;

#[derive(Debug, Clone, PartialEq)]
pub enum TopItem {
    Artist(Artist),
    Album(Album),
    Song(Song),
    Playlist(Playlist),
}

impl TopItem {
    fn name(&self) -> &str {
        match self {
            TopItem::Artist(x) => &x.name,
            TopItem::Album(x) => &x.name,
            TopItem::Song(x) => &x.name,
            TopItem::Playlist(x) => &x.name,
        }
    }
}

/// «Top Results»: primero los de nombre igual al término (sin mayúsculas), luego el mejor
/// puesto de cada tipo, intercalando artistas → álbumes → canciones → playlists. Máx. 6.
pub fn top_results(r: &SearchResults, term: &str) -> Vec<TopItem> {
    let n = r.artists.len().max(r.albums.len()).max(r.songs.len()).max(r.playlists.len());
    let mut all = Vec::new();
    for i in 0..n {
        all.extend(r.artists.get(i).cloned().map(TopItem::Artist));
        all.extend(r.albums.get(i).cloned().map(TopItem::Album));
        all.extend(r.songs.get(i).cloned().map(TopItem::Song));
        all.extend(r.playlists.get(i).cloned().map(TopItem::Playlist));
    }
    let term = term.trim().to_lowercase();
    let (mut exact, rest): (Vec<_>, Vec<_>) = all.into_iter().partition(|t| t.name().trim().to_lowercase() == term);
    exact.extend(rest);
    exact.truncate(MAX_TOP);
    exact
}

/// Identificador de consulta; solo vale la última emitida.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QueryId(u64);

#[derive(Debug, Clone, PartialEq)]
pub enum SearchState {
    /// Sin texto: nada que mostrar.
    Empty,
    Loading,
    Results(SearchResults),
    Error(String),
}

pub struct SearchVm {
    state: SearchState,
    /// Último texto visto y desde cuándo está sin cambios.
    pending: Option<(String, Instant)>,
    /// Último texto para el que se emitió consulta.
    issued_term: String,
    /// Consulta cuya respuesta se espera (o la que se muestra).
    latest: Option<QueryId>,
    next_id: u64,
    /// Un fallo de autenticación pendiente de atender.
    relogin: bool,
    /// Secciones desplegadas con «Ver todas» (se reinicia con cada consulta nueva).
    expanded: HashSet<SectionKind>,
    podcasts: Slot<SearchHit>,
    radios: Slot<Station>,
}

impl Default for SearchVm {
    fn default() -> Self {
        SearchVm { state: SearchState::Empty, pending: None, issued_term: String::new(), latest: None, next_id: 0, relogin: false, expanded: HashSet::new(), podcasts: Slot::Pending, radios: Slot::Pending }
    }
}

impl SearchVm {
    pub fn state(&self) -> &SearchState {
        &self.state
    }

    /// Secciones a pintar con el estado actual (vacío si no hay resultados).
    /// Apple primero y después podcasts y radios; una fuente que falla o no ha llegado no aparece.
    pub fn sections(&self) -> Vec<Section> {
        let mut out = match &self.state {
            SearchState::Results(r) => sections(r, &self.expanded),
            _ => Vec::new(),
        };
        out.extend(extra_section(SectionKind::Podcasts, self.podcasts.items(), &self.expanded, SectionItems::Podcasts));
        out.extend(extra_section(SectionKind::Radios, self.radios.items(), &self.expanded, SectionItems::Radios));
        out
    }

    /// «Sin resultados»: han llegado las tres respuestas y ninguna trae nada.
    pub fn no_results(&self) -> bool {
        matches!(&self.state, SearchState::Results(_)) && self.podcasts.arrived() && self.radios.arrived() && self.sections().is_empty()
    }

    /// Hay algo que pintar aunque Apple siga cargando o haya fallado.
    pub fn has_extra(&self) -> bool {
        !self.podcasts.items().is_empty() || !self.radios.items().is_empty()
    }

    pub fn on_podcasts(&mut self, q: QueryId, r: Result<Vec<SearchHit>, String>) {
        if self.latest == Some(q) {
            self.podcasts = r.map_or(Slot::Failed, Slot::Done);
        }
    }

    pub fn on_radios(&mut self, q: QueryId, r: Result<Vec<Station>, String>) {
        if self.latest == Some(q) {
            self.radios = r.map_or(Slot::Failed, Slot::Done);
        }
    }

    fn reset_extra(&mut self) {
        self.podcasts = Slot::Pending;
        self.radios = Slot::Pending;
    }

    /// «Top Results» del estado actual (vacío si no hay resultados).
    pub fn top(&self) -> Vec<TopItem> {
        match &self.state {
            SearchState::Results(r) => top_results(r, &self.issued_term),
            _ => Vec::new(),
        }
    }

    /// Alterna «Ver todas» / «Ver menos» de una sección.
    pub fn toggle_section(&mut self, kind: SectionKind) {
        if !self.expanded.remove(&kind) {
            self.expanded.insert(kind);
        }
    }

    /// Término de la última consulta emitida.
    pub fn term(&self) -> &str {
        &self.issued_term
    }

    /// Informa del texto actual. Devuelve una consulta solo cuando el texto lleva
    /// `DEBOUNCE` sin cambiar y es distinto del ya consultado; un temporizador lo vuelve
    /// a llamar con el mismo texto. Texto vacío: limpia al instante.
    pub fn on_input(&mut self, text: &str, now: Instant) -> Option<QueryId> {
        let text = text.trim();
        if text.is_empty() {
            self.pending = None;
            self.issued_term.clear();
            self.latest = None;
            self.expanded.clear();
            self.reset_extra();
            self.state = SearchState::Empty;
            return None;
        }
        match &self.pending {
            Some((t, _)) if t == text => {}
            _ => {
                self.pending = Some((text.to_owned(), now));
                return None;
            }
        }
        let since = self.pending.as_ref().map(|p| p.1)?;
        if now.saturating_duration_since(since) < DEBOUNCE || (text == self.issued_term && !matches!(self.state, SearchState::Error(_))) {
            return None;
        }
        self.next_id += 1;
        let q = QueryId(self.next_id);
        self.latest = Some(q);
        self.issued_term = text.to_owned();
        self.expanded.clear();
        self.reset_extra();
        self.state = SearchState::Loading;
        Some(q)
    }

    pub fn on_results(&mut self, q: QueryId, r: SearchResults) {
        if self.latest == Some(q) {
            self.state = SearchState::Results(r);
        }
    }

    /// Un fallo no borra resultados ya mostrados (caché) de esa misma consulta; en ese caso
    /// devuelve el texto de un toast. Con `auth` se pide un nuevo login y no hay toast.
    pub fn on_failed(&mut self, q: QueryId, msg: String, auth: bool) -> Option<String> {
        if self.latest != Some(q) {
            return None;
        }
        self.relogin |= auth;
        if matches!(self.state, SearchState::Results(_)) {
            return (!auth).then(|| tr("search-refresh-failed"));
        }
        self.state = SearchState::Error(crate::user_error::with_detail("error-generic", &msg));
        None
    }

    /// `true` una sola vez tras un fallo de autenticación.
    pub fn take_relogin(&mut self) -> bool {
        std::mem::take(&mut self.relogin)
    }

    /// Reintenta de inmediato la última consulta si falló (Intro con el mismo texto).
    pub fn retry(&mut self) -> Option<QueryId> {
        if !matches!(self.state, SearchState::Error(_)) || self.issued_term.is_empty() {
            return None;
        }
        self.next_id += 1;
        let q = QueryId(self.next_id);
        self.latest = Some(q);
        self.reset_extra();
        self.state = SearchState::Loading;
        Some(q)
    }
}

/// Estado booleano por fila (suscrito / favorita) leído fuera del hilo de GTK al llegar los
/// resultados. Las filas comparten la celda, así que un cambio hecho desde el menú lo ven el menú
/// siguiente y el siguiente alternado.
#[derive(Default)]
pub struct RowFlags(std::cell::RefCell<HashMap<String, Rc<Cell<bool>>>>);

impl RowFlags {
    /// Celda de la fila `key` (`false` si aún no se sabe).
    pub fn cell(&self, key: &str) -> Rc<Cell<bool>> {
        self.0.borrow_mut().entry(key.to_owned()).or_default().clone()
    }

    /// Fija el valor leído de la fuente de verdad, conservando la celda de las filas ya pintadas.
    pub fn seed(&self, key: &str, value: bool) {
        self.cell(key).set(value);
    }
}
