//! `--install` / `--uninstall`: entrada de menú e icono de usuario para la AppImage.
use std::io;
use std::path::{Path, PathBuf};

const DESKTOP_TEMPLATE: &str = include_str!("../../../data/io.github.atemusic.Atemusic.desktop");
const ICON_SVG: &str = include_str!("../../../data/icons/hicolor/scalable/apps/io.github.atemusic.Atemusic.svg");

const ICON_PNG: &[u8] = include_bytes!("../../../data/icons/hicolor/256x256/apps/io.github.atemusic.Atemusic.png");

const ICON_PNG_REL: &str = ".local/share/icons/hicolor/256x256/apps/io.github.atemusic.Atemusic.png";
/// Marca que deja `--uninstall` para que el arranque no vuelva a instalar solo.
const OPT_OUT_REL: &str = ".local/share/atemusic/no-auto-install";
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

fn paths(home: &Path) -> (PathBuf, PathBuf, PathBuf) {
    (home.join(DESKTOP_REL), home.join(ICON_REL), home.join(ICON_PNG_REL))
}

/// Escribe el .desktop en `home/.local/share/applications/io.github.atemusic.Atemusic.desktop` y el icono en
/// `home/.local/share/icons/hicolor/scalable/apps/io.github.atemusic.Atemusic.svg`; sobrescribe si ya existen.
pub fn install(home: &Path, appimage: &Path) -> io::Result<()> {
    let (desktop, icon, png) = paths(home);
    for (path, content) in [
        (desktop, desktop_entry(DESKTOP_TEMPLATE, appimage).into_bytes()),
        (icon, ICON_SVG.as_bytes().to_vec()),
        (png, ICON_PNG.to_vec()),
    ] {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, content)?;
    }
    match std::fs::remove_file(home.join(OPT_OUT_REL)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => Ok(()),
    }
}

/// Borra los ficheros instalados (que no existan no es error) y deja la marca de no reinstalar solo.
pub fn uninstall(home: &Path) -> io::Result<()> {
    let (desktop, icon, png) = paths(home);
    for p in [desktop, icon, png] {
        match std::fs::remove_file(p) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    let marker = home.join(OPT_OUT_REL);
    if let Some(dir) = marker.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(marker, b"")
}

/// Instalación automática al arrancar desde la AppImage: instala si falta la entrada de menú o si apunta a otra
/// ruta (AppImage movida), salvo que el usuario haya ejecutado `--uninstall`. Devuelve `true` si escribió algo.
pub fn ensure_installed(home: &Path, appimage: &Path) -> io::Result<bool> {
    if home.join(OPT_OUT_REL).exists() {
        return Ok(false);
    }
    let (desktop, _, png) = paths(home);
    let want = desktop_entry(DESKTOP_TEMPLATE, appimage);
    let current = std::fs::read_to_string(&desktop).ok();
    if current.as_deref() == Some(want.as_str()) && png.is_file() {
        return Ok(false);
    }
    install(home, appimage)?;
    Ok(true)
}
