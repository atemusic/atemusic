//! `--install` / `--uninstall`: entrada de menú e icono de usuario para la AppImage.
use std::io;
use std::path::{Path, PathBuf};

const DESKTOP_TEMPLATE: &str = include_str!("../../../data/io.github.atemusic.Atemusic.desktop");
const ICON_SVG: &str = include_str!("../../../data/icons/hicolor/scalable/apps/io.github.atemusic.Atemusic.svg");

const DESKTOP_REL: &str = ".local/share/applications/io.github.atemusic.Atemusic.desktop";
const ICON_REL: &str = ".local/share/icons/hicolor/scalable/apps/io.github.atemusic.Atemusic.svg";

/// Contenido del .desktop con Exec= apuntando a `appimage` (citado según la especificación de entradas de escritorio:
/// entre comillas dobles y con `"`, `` ` ``, `$` y `\` escapados) e Icon=io.github.atemusic.Atemusic.
pub fn desktop_entry(template: &str, appimage: &Path) -> String {
    let raw = appimage.to_string_lossy();
    let mut quoted = String::from("\"");
    for c in raw.chars() {
        if matches!(c, '"' | '`' | '$' | '\\') {
            quoted.push('\\');
        }
        quoted.push(c);
    }
    quoted.push('"');
    let mut out = String::new();
    for l in template.lines() {
        if let Some(rest) = l.strip_prefix("Exec=") {
            let field = if rest.split_whitespace().any(|w| w == "%U") { " %U" } else { "" };
            out.push_str(&format!("Exec={quoted}{field}\nTryExec={raw}\n"));
        } else {
            out.push_str(l);
            out.push('\n');
        }
    }
    out
}

fn paths(home: &Path) -> (PathBuf, PathBuf) {
    (home.join(DESKTOP_REL), home.join(ICON_REL))
}

/// Escribe el .desktop en `home/.local/share/applications/io.github.atemusic.Atemusic.desktop` y el icono en
/// `home/.local/share/icons/hicolor/scalable/apps/io.github.atemusic.Atemusic.svg`; sobrescribe si ya existen.
pub fn install(home: &Path, appimage: &Path) -> io::Result<()> {
    let (desktop, icon) = paths(home);
    for (path, content) in [
        (desktop, desktop_entry(DESKTOP_TEMPLATE, appimage)),
        (icon, ICON_SVG.to_string()),
    ] {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, content)?;
    }
    Ok(())
}

/// Borra ambos ficheros; que no existan no es error.
pub fn uninstall(home: &Path) -> io::Result<()> {
    let (desktop, icon) = paths(home);
    for p in [desktop, icon] {
        match std::fs::remove_file(p) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    Ok(())
}
