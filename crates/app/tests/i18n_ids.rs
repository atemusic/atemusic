//! Los ids usados en el código existen en `en.ftl`.
use std::collections::HashSet;
use std::path::Path;

fn rust_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            rust_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// Literal que sigue a `open` (que termina en `("`): hasta la comilla de cierre.
fn literals_after<'a>(src: &'a str, needle: &str) -> Vec<&'a str> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(i) = src[from..].find(needle) {
        let at = from + i;
        let start = at + needle.len();
        from = start;
        // `tr(` precedido de un identificador (p. ej. `str(`) no cuenta.
        if src[..at].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '_') {
            continue;
        }
        if let Some(end) = src[start..].find('"') {
            out.push(&src[start..start + end]);
        }
    }
    out
}

fn is_zone_id(s: &str) -> bool {
    const ZONES: [&str; 25] = [
        "sidebar-", "player-", "podcast-", "radio-", "station-", "action-", "error-", "login-",
        "language-", "date-", "month-short-", "browse-", "picker-", "home-", "boot-", "common-", "kind-",
        "library-", "queue-", "recent-", "search-", "detail-", "pages-", "tray-", "renderer-",
    ];
    // Claves internas de GObject que no son ids de texto.
    if s == "podcast-page" {
        return false;
    }
    ZONES.iter().any(|z| s.starts_with(z))
        && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

#[test]
fn ids_used_in_code_exist_in_en() {
    let en: HashSet<String> = i18n::ftl_ids(i18n::Lang::En).into_iter().collect();
    let mut files = Vec::new();
    rust_files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);
    let mut missing = Vec::new();
    for f in files {
        let src = std::fs::read_to_string(&f).unwrap();
        let mut ids: Vec<&str> = Vec::new();
        ids.extend(literals_after(&src, "tr(\""));
        ids.extend(literals_after(&src, "tr_args(\""));
        // ids guardados en literales que luego se pasan a `tr` (p. ej. `empty_text`, etiquetas
        // de la barra lateral, `BrowseList::new`).
        for lit in src.split('"').skip(1).step_by(2) {
            if is_zone_id(lit) {
                ids.push(lit);
            }
        }
        for id in ids {
            if en.contains(id) {
                continue;
            }
            missing.push(format!("{}: {id}", f.display()));
        }
    }
    assert!(missing.is_empty(), "ids sin definir en en.ftl (o texto literal dentro de tr):\n{}", missing.join("\n"));
}

#[test]
fn plural_ids_follow_count() {
    use i18n::{tr_in, Arg, Lang};
    let n = |l, id, c| tr_in(l, id, &[("count", Arg::Num(c))]);
    assert_eq!(n(Lang::Es, "detail-songs", 1), "1 canción");
    assert_eq!(n(Lang::Es, "action-queued-end", 12), "12 canciones añadidas a la cola");
    assert_eq!(n(Lang::En, "detail-songs", 1), "1 song");
    assert_eq!(n(Lang::En, "detail-songs", 3), "3 songs");
    assert_eq!(n(Lang::En, "action-queued-next", 1), "1 song will play next");
}
