//! Preferencias de idioma persistidas (ficheros de texto en `data_dir`).
use std::path::{Path, PathBuf};

use i18n::Lang;

use crate::runtime::data_dir;

/// Elección manual guardada. Ausente, ilegible, no UTF-8 o desconocida → `None` (Automático).
pub fn load_manual(path: &Path) -> Option<Lang> {
    Lang::from_code(&std::fs::read_to_string(path).ok()?)
}

/// Guarda la elección manual; `None` borra el fichero. Los errores de E/S se ignoran.
pub fn save_manual(path: &Path, lang: Option<Lang>) {
    match lang {
        Some(l) => write_atomic(path, l.code()),
        None => {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// `defaultLanguageTag` del último storefront. Ausente o vacío → `None`.
pub fn load_account_tag(path: &Path) -> Option<String> {
    let s = std::fs::read_to_string(path).ok()?;
    let s = s.trim();
    (!s.is_empty()).then(|| s.to_owned())
}

pub fn save_account_tag(path: &Path, tag: &str) {
    write_atomic(path, tag);
}

pub fn language_file(home: &Path) -> PathBuf {
    data_dir(home).join("language")
}

pub fn account_language_file(home: &Path) -> PathBuf {
    data_dir(home).join("account-language")
}

/// Idioma de arranque: manual > cuenta > Linux > inglés.
pub fn startup_language(home: &Path) -> Lang {
    i18n::resolve(
        load_manual(&language_file(home)),
        load_account_tag(&account_language_file(home)).as_deref(),
        &|k| std::env::var(k).ok(),
    )
}

pub(crate) fn write_atomic(path: &Path, content: &str) {
    let _ = try_write(path, content);
}

fn try_write(path: &Path, content: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, content)?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}
