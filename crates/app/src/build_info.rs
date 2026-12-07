//! Identidad de la build: tag de release y día del commit incrustados al compilar.

/// Identidad de la build actual.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuildInfo {
    /// Tag de release (`build-AAAAMMDD-sha7`), solo en builds publicadas por CI.
    pub tag: Option<&'static str>,
    /// Día (UTC, `AAAAMMDD`) del commit desde el que se compiló, si había git.
    pub commit_day: Option<&'static str>,
}

/// Lee la identidad incrustada al compilar.
pub fn current() -> BuildInfo {
    BuildInfo {
        tag: option_env!("ATEMUSIC_BUILD_TAG"),
        commit_day: option_env!("ATEMUSIC_COMMIT_DAY"),
    }
}

/// Extrae el día de un tag `build-AAAAMMDD-resto`; formato inválido -> `None`.
pub fn tag_day(tag: &str) -> Option<&str> {
    let rest = tag.strip_prefix("build-")?;
    let (day, sha) = rest.split_once('-')?;
    let valid = day.len() == 8 && day.bytes().all(|b| b.is_ascii_digit()) && !sha.is_empty();
    valid.then_some(day)
}

/// Versión para mostrar: el tag si lo hay; si no, la versión de Cargo.
pub fn display_version(b: &BuildInfo) -> String {
    b.tag.unwrap_or(env!("CARGO_PKG_VERSION")).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tag_day_extracts_day() {
        assert_eq!(tag_day("build-20261207-ab12cd3"), Some("20261207"));
    }

    #[test]
    fn tag_day_rejects_garbage() {
        for t in ["", "v1.2", "build-2026-ab", "build-20261207"] {
            assert_eq!(tag_day(t), None, "{t}");
        }
    }

    #[test]
    fn display_version_prefers_tag() {
        let b = BuildInfo { tag: Some("build-20261207-ab12cd3"), commit_day: None };
        assert_eq!(display_version(&b), "build-20261207-ab12cd3");
    }

    #[test]
    fn display_version_falls_back_to_cargo_version() {
        let b = BuildInfo { tag: None, commit_day: None };
        assert_eq!(display_version(&b), env!("CARGO_PKG_VERSION"));
    }
}
