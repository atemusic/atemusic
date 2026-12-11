//! Elección de renderer (GPU o Cairo) persistida en `data_dir/renderer`.
use std::path::{Path, PathBuf};

use crate::language_store::write_atomic;
use crate::runtime::data_dir;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Renderer {
    Gpu,
    Cairo,
}

pub fn renderer_file(home: &Path) -> PathBuf {
    data_dir(home).join("renderer")
}

/// Ausente, ilegible, no UTF-8 o desconocido → `Gpu`.
pub fn load(path: &Path) -> Renderer {
    match std::fs::read_to_string(path) {
        Ok(s) if s.trim().eq_ignore_ascii_case("cairo") => Renderer::Cairo,
        _ => Renderer::Gpu,
    }
}

/// `Cairo` escribe el fichero; `Gpu` lo borra. Los errores de E/S se ignoran.
pub fn save(path: &Path, r: Renderer) {
    match r {
        Renderer::Cairo => write_atomic(path, "cairo"),
        Renderer::Gpu => {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Valor a fijar en `GSK_RENDERER`: solo si se eligió Cairo y el entorno no la define (o está vacía).
pub fn gsk_renderer_override(choice: Renderer, env_gsk: Option<&str>) -> Option<&'static str> {
    match (choice, env_gsk) {
        (Renderer::Cairo, None | Some("")) => Some("cairo"),
        _ => None,
    }
}

/// Aplica la elección al entorno. Debe llamarse antes de crear hilos y de iniciar GTK.
pub fn apply_at_startup(home: &Path) {
    let choice = load(&renderer_file(home));
    let env = std::env::var("GSK_RENDERER").ok();
    if let Some(v) = gsk_renderer_override(choice, env.as_deref()) {
        std::env::set_var("GSK_RENDERER", v);
    }
}
