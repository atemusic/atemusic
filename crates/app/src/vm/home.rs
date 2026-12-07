//! Lógica pura de la página Home: combina «Recently Played» y las recomendaciones en secciones
//! horizontales (las vacías se ocultan) y decide el estado de la página y el paso de las flechas.
use am_api::{HomeSection, RecentItem};
use library::Update;

use super::library::{LoadState, LoadVm};
use crate::tr::tr;

/// Una sección a pintar.
#[derive(Debug, Clone, PartialEq)]
pub struct SectionView {
    pub title: String,
    pub items: Vec<RecentItem>,
}

/// Qué muestra la página entera.
#[derive(Debug, Clone, PartialEq)]
pub enum PageState {
    Loading,
    Content,
    Empty,
    Error(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct HomeVm {
    recent: LoadVm<Vec<RecentItem>>,
    recs: LoadVm<Vec<HomeSection>>,
}

impl HomeVm {
    pub fn new(recent: Option<Vec<RecentItem>>, recs: Option<Vec<HomeSection>>) -> Self {
        HomeVm { recent: LoadVm::from_query(recent), recs: LoadVm::from_query(recs) }
    }

    /// Devuelve el toast de un refresco fallido (si procede).
    pub fn on_recent(&mut self, u: Update<Vec<RecentItem>>) -> Option<String> {
        self.recent.on_update(u)
    }

    pub fn on_recs(&mut self, u: Update<Vec<HomeSection>>) -> Option<String> {
        self.recs.on_update(u)
    }

    /// `true` una sola vez tras un fallo de autenticación.
    pub fn take_relogin(&mut self) -> bool {
        let a = self.recent.take_relogin();
        let b = self.recs.take_relogin();
        a || b
    }

    pub fn begin_refresh(&mut self) {
        self.recent.begin_refresh();
        self.recs.begin_refresh();
    }

    /// «Recently Played» primero y luego una sección por recomendación; sin elementos → oculta.
    pub fn sections(&self) -> Vec<SectionView> {
        let mut out = Vec::new();
        if let Some(items) = self.recent.items().filter(|i| !i.is_empty()) {
            out.push(SectionView { title: tr("home-recently-played"), items: items.clone() });
        }
        if let Some(recs) = self.recs.items() {
            out.extend(recs.iter().filter(|s| !s.items.is_empty()).map(|s| SectionView { title: s.title.clone(), items: s.items.clone() }));
        }
        out
    }

    pub fn state(&self) -> PageState {
        if !self.sections().is_empty() {
            return PageState::Content;
        }
        match (self.recent.state(), self.recs.state()) {
            (LoadState::Loading, _) | (_, LoadState::Loading) => PageState::Loading,
            (LoadState::Error(m), _) | (_, LoadState::Error(m)) => PageState::Error(m.clone()),
            _ => PageState::Empty,
        }
    }
}

/// Qué hacer con cada sección nueva respecto a lo ya pintado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SectionSlot {
    /// Misma sección y mismos elementos: se reutiliza el widget tal cual.
    Same(usize),
    /// Misma sección (por título) con otros elementos: se reutiliza y se actualiza su modelo.
    Update(usize),
    /// Sección nueva: hay que construirla.
    New,
}

/// Empareja cada sección nueva con una ya pintada del mismo título (la primera libre).
/// Las pintadas que no aparecen en el resultado sobran y se descartan.
pub fn plan_sections(shown: &[SectionView], new: &[SectionView]) -> Vec<SectionSlot> {
    let mut used = vec![false; shown.len()];
    new.iter()
        .map(|n| {
            match shown.iter().enumerate().find(|(i, s)| !used[*i] && s.title == n.title) {
                Some((i, s)) => {
                    used[i] = true;
                    if s.items == n.items {
                        SectionSlot::Same(i)
                    } else {
                        SectionSlot::Update(i)
                    }
                }
                None => SectionSlot::New,
            }
        })
        .collect()
}

/// Nuevo valor del scroll horizontal al pulsar ‹ (`dir < 0`) o › (`dir > 0`): casi una página,
/// dentro de `[0, upper - page]`.
pub fn scroll_target(value: f64, page: f64, upper: f64, dir: i32) -> f64 {
    let max = (upper - page).max(0.0);
    (value + f64::from(dir.signum()) * page * 0.8).clamp(0.0, max)
}

/// Qué flechas están activas: (‹, ›).
pub fn arrows_enabled(value: f64, page: f64, upper: f64) -> (bool, bool) {
    (value > 0.5, value + page < upper - 0.5)
}

#[cfg(test)]
mod tests {
    use super::*;
    use am_api::Playlist;

    fn pl(id: &str) -> RecentItem {
        RecentItem::Playlist(Playlist { id: id.into(), name: id.into(), curator_name: None, description: None, artwork: None })
    }

    fn sec(title: &str, n: usize) -> HomeSection {
        HomeSection { title: title.into(), items: (0..n).map(|i| pl(&format!("pl.{i}"))).collect() }
    }

    #[test]
    fn recent_comes_first_and_empty_sections_are_hidden() {
        let vm = HomeVm::new(Some(vec![pl("a")]), Some(vec![sec("Mood", 2), sec("Vacía", 0), sec("Fitness", 1)]));
        let titles: Vec<String> = vm.sections().into_iter().map(|s| s.title).collect();
        assert_eq!(titles, [tr("home-recently-played"), "Mood".to_string(), "Fitness".to_string()]);
        assert_eq!(vm.state(), PageState::Content);
    }

    #[test]
    fn empty_recent_is_hidden() {
        let vm = HomeVm::new(Some(vec![]), Some(vec![sec("Mood", 1)]));
        assert_eq!(vm.sections().len(), 1);
        assert_eq!(vm.sections()[0].title, "Mood");
    }

    #[test]
    fn loading_until_both_answer_and_nothing_to_show() {
        let mut vm = HomeVm::new(None, None);
        assert_eq!(vm.state(), PageState::Loading);
        vm.on_recent(Update::Fresh(vec![]));
        assert_eq!(vm.state(), PageState::Loading);
        vm.on_recs(Update::Fresh(vec![sec("x", 0)]));
        assert_eq!(vm.state(), PageState::Empty);
    }

    #[test]
    fn content_appears_as_soon_as_one_source_answers() {
        let mut vm = HomeVm::new(None, None);
        vm.on_recent(Update::Fresh(vec![pl("a")]));
        assert_eq!(vm.state(), PageState::Content);
    }

    #[test]
    fn failure_without_cache_is_an_error_but_cache_survives() {
        let mut vm = HomeVm::new(None, Some(vec![]));
        let toast = vm.on_recent(Update::Failed { message: "boom".into(), auth: false });
        assert!(toast.is_some());
        assert_eq!(vm.state(), PageState::Error("Algo ha fallado (boom)".into()));
        let mut vm = HomeVm::new(Some(vec![pl("a")]), None);
        vm.on_recs(Update::Failed { message: "boom".into(), auth: false });
        assert_eq!(vm.state(), PageState::Content);
    }

    #[test]
    fn recs_error_with_empty_recent_is_error_not_empty() {
        let mut vm = HomeVm::new(Some(vec![]), None);
        vm.on_recs(Update::Failed { message: "sin red".into(), auth: false });
        assert_eq!(vm.state(), PageState::Error("Algo ha fallado (sin red)".into()));
        let vm = HomeVm::new(Some(vec![]), Some(vec![]));
        assert_eq!(vm.state(), PageState::Empty);
    }

    #[test]
    fn auth_failure_requests_relogin_once() {
        let mut vm = HomeVm::new(None, None);
        assert!(vm.on_recs(Update::Failed { message: "401".into(), auth: true }).is_none());
        assert!(vm.take_relogin());
        assert!(!vm.take_relogin());
    }

    fn view(title: &str, ids: &[&str]) -> SectionView {
        SectionView { title: title.into(), items: ids.iter().map(|i| pl(i)).collect() }
    }

    #[test]
    fn plan_reuses_unchanged_sections_and_updates_only_the_changed_one() {
        let shown = [view("A", &["1"]), view("B", &["2"]), view("C", &["3"])];
        let new = [view("A", &["1"]), view("B", &["2", "9"]), view("C", &["3"])];
        assert_eq!(plan_sections(&shown, &new), [SectionSlot::Same(0), SectionSlot::Update(1), SectionSlot::Same(2)]);
    }

    #[test]
    fn plan_handles_reorder_new_and_removed_sections() {
        let shown = [view("A", &["1"]), view("B", &["2"])];
        let new = [view("B", &["2"]), view("N", &["7"]), view("A", &["1"])];
        assert_eq!(plan_sections(&shown, &new), [SectionSlot::Same(1), SectionSlot::New, SectionSlot::Same(0)]);
        assert_eq!(plan_sections(&shown, &[]), []);
    }

    #[test]
    fn plan_pairs_duplicate_titles_one_to_one() {
        let shown = [view("A", &["1"])];
        let new = [view("A", &["1"]), view("A", &["2"])];
        assert_eq!(plan_sections(&shown, &new), [SectionSlot::Same(0), SectionSlot::New]);
    }

    #[test]
    fn scrolling_steps_and_clamps() {
        assert_eq!(scroll_target(0.0, 100.0, 1000.0, 1), 80.0);
        assert_eq!(scroll_target(50.0, 100.0, 1000.0, -1), 0.0);
        assert_eq!(scroll_target(850.0, 100.0, 1000.0, 1), 900.0);
        assert_eq!(scroll_target(0.0, 100.0, 50.0, 1), 0.0);
    }

    #[test]
    fn arrows_follow_scroll_position() {
        assert_eq!(arrows_enabled(0.0, 100.0, 1000.0), (false, true));
        assert_eq!(arrows_enabled(400.0, 100.0, 1000.0), (true, true));
        assert_eq!(arrows_enabled(900.0, 100.0, 1000.0), (true, false));
        assert_eq!(arrows_enabled(0.0, 100.0, 80.0), (false, false));
    }
}
