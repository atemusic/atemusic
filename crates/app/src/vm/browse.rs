//! Lista navegable (Radio, Podcasts): modo según la consulta, tickets para descartar respuestas
//! obsoletas, decisión de debounce y paso de resultado a «qué mostrar». Pura (sin GTK): la página
//! ejecuta el timer y las cargas.
use std::time::Duration;

/// Espera tras la última pulsación antes de buscar.
pub const DEBOUNCE: Duration = Duration::from_millis(300);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Campo vacío: la lista por defecto (favoritas / suscritos).
    Default,
    /// Hay texto: resultados de búsqueda.
    Results,
}

/// Identifica una carga; solo la última emitida se muestra.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ticket(u64);

#[derive(Debug, PartialEq)]
pub enum QueryAction {
    /// Recargar la lista por defecto con este ticket.
    Default(Ticket),
    /// Agendar una búsqueda tras `delay`; al dispararse, `begin_search`.
    Debounce { query: String, delay: Duration },
}

#[derive(Debug, PartialEq)]
pub struct Shown<T> {
    pub items: Vec<T>,
    pub mode: Mode,
    pub empty_text: &'static str,
    pub toast: Option<String>,
}

pub struct BrowseList {
    gen: u64,
    default_empty: &'static str,
}

impl BrowseList {
    pub fn new(default_empty: &'static str) -> Self {
        Self { gen: 0, default_empty }
    }

    /// Modo para `query` (los espacios no cuentan).
    pub fn mode(&self, query: &str) -> Mode {
        if query.trim().is_empty() {
            Mode::Default
        } else {
            Mode::Results
        }
    }

    pub fn empty_text(&self, mode: Mode) -> &'static str {
        match mode {
            Mode::Default => self.default_empty,
            Mode::Results => "browse-no-results",
        }
    }

    fn next(&mut self) -> Ticket {
        self.gen += 1;
        Ticket(self.gen)
    }

    pub fn on_query_changed(&mut self, raw: &str) -> QueryAction {
        let query = raw.trim();
        if query.is_empty() {
            QueryAction::Default(self.next())
        } else {
            QueryAction::Debounce { query: query.to_owned(), delay: DEBOUNCE }
        }
    }

    pub fn begin_default(&mut self) -> Ticket {
        self.next()
    }

    pub fn begin_search(&mut self) -> Ticket {
        self.next()
    }

    pub fn on_default_result<T>(&self, t: Ticket, items: Vec<T>) -> Option<Shown<T>> {
        (t.0 == self.gen).then(|| Shown {
            items,
            mode: Mode::Default,
            empty_text: self.default_empty,
            toast: None,
        })
    }

    pub fn on_search_result<T, E>(
        &self,
        t: Ticket,
        res: Result<Vec<T>, E>,
        err_toast: impl FnOnce(&E) -> String,
    ) -> Option<Shown<T>> {
        if t.0 != self.gen {
            return None;
        }
        let (items, toast) = match res {
            Ok(items) => (items, None),
            Err(e) => (Vec::new(), Some(err_toast(&e))),
        };
        Some(Shown { items, mode: Mode::Results, empty_text: "browse-no-results", toast })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list() -> BrowseList {
        BrowseList::new("Vacío por defecto")
    }

    #[test]
    fn browse_mode_ignores_spaces() {
        let l = list();
        assert_eq!(l.mode(""), Mode::Default);
        assert_eq!(l.mode("  "), Mode::Default);
        assert_eq!(l.mode(" jazz "), Mode::Results);
    }

    #[test]
    fn browse_empty_text_per_mode() {
        let l = list();
        assert_eq!(l.empty_text(Mode::Default), "Vacío por defecto");
        assert_eq!(l.empty_text(Mode::Results), "browse-no-results");
    }

    #[test]
    fn browse_empty_query_reloads_default_with_new_ticket() {
        let mut l = list();
        let a = l.on_query_changed("   ");
        let b = l.on_query_changed("");
        match (a, b) {
            (QueryAction::Default(x), QueryAction::Default(y)) => assert_ne!(x, y),
            other => panic!("inesperado: {other:?}"),
        }
    }

    #[test]
    fn browse_text_query_debounces_with_trimmed_query_and_300ms() {
        let mut l = list();
        assert_eq!(
            l.on_query_changed("  jazz "),
            QueryAction::Debounce { query: "jazz".into(), delay: Duration::from_millis(300) }
        );
    }

    #[test]
    fn browse_stale_search_result_is_dropped() {
        let mut l = list();
        let t1 = l.begin_search();
        let t2 = l.begin_search();
        assert!(l.on_search_result::<u8, ()>(t1, Ok(vec![1]), |_| String::new()).is_none());
        assert!(l.on_search_result::<u8, ()>(t2, Ok(vec![2]), |_| String::new()).is_some());
    }

    #[test]
    fn browse_default_reload_invalidates_pending_search() {
        let mut l = list();
        let s = l.begin_search();
        let d = l.begin_default();
        assert!(l.on_search_result::<u8, ()>(s, Ok(vec![1]), |_| String::new()).is_none());
        assert!(l.on_default_result(d, vec![1u8]).is_some());
    }

    #[test]
    fn browse_search_error_shows_empty_results_with_toast() {
        let mut l = list();
        let t = l.begin_search();
        let shown = l.on_search_result::<u8, &str>(t, Err("boom"), |e| format!("fallo {e}"));
        assert_eq!(
            shown,
            Some(Shown {
                items: vec![],
                mode: Mode::Results,
                empty_text: "browse-no-results",
                toast: Some("fallo boom".into())
            })
        );
    }

    #[test]
    fn browse_ok_results_have_no_toast() {
        let mut l = list();
        let t = l.begin_search();
        let shown = l.on_search_result::<u8, ()>(t, Ok(vec![7]), |_| String::new()).unwrap();
        assert_eq!(shown.items, vec![7]);
        assert_eq!(shown.mode, Mode::Results);
        assert_eq!(shown.toast, None);
    }

    #[test]
    fn browse_default_result_has_default_mode_and_text() {
        let mut l = list();
        let t = l.begin_default();
        let shown = l.on_default_result(t, vec![1u8]).unwrap();
        assert_eq!(shown.mode, Mode::Default);
        assert_eq!(shown.empty_text, "Vacío por defecto");
        assert_eq!(shown.toast, None);
    }
}
