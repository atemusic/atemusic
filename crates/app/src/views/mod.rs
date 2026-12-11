//! Vistas GTK. Solo pintan el estado de los view-models y envían intenciones.
//!
//! # Cómo registran sus páginas las tareas 2–4
//!
//! Cada tarea es dueña de **su propio fichero** (ya existe un esqueleto con `register`) y no
//! edita nada más:
//!
//! - Tarea 2 → `player_bar.rs` (`register`) y `queue.rs`: rellenan `ctx.shell.player_slot` y
//!   `ctx.shell.queue_slot`, y se suscriben a `ctx.on_engine_event(..)`.
//! - Tarea 3 → `search.rs`: `ctx.shell.pages.register("search", "Buscar", &widget)`.
//! - Tarea 4 → `library.rs`, `detail.rs`, `playlist_picker.rs`: registran
//!   `"library/playlists"`, `"library/albums"`, `"library/songs"` y, con
//!   `ctx.shell.connect_navigate(..)`, atienden `"playlist:<id>"`; los detalles se apilan con
//!   `ctx.shell.push_detail(&adw::NavigationPage)`.
mod ctx;
pub mod actions;
pub mod art;
pub mod detail;
pub mod home;
pub mod icon_button;
pub mod language;
pub mod library;
pub mod onboarding;
pub mod pages;
pub mod player_bar;
pub mod profile;
pub mod playlist_picker;
pub mod podcast_detail;
pub mod podcasts;
pub mod queue;
pub mod radio;
pub mod renderer;
pub mod recent;
pub mod search;
pub mod shell;
pub mod sidebar;
pub mod update;

pub use ctx::{Ctx, UiCtx};
pub use pages::Pages;
pub use shell::Shell;

/// Llama al `register` de cada módulo de vista. Cada uno añade su página/zona.
pub fn register_all(ctx: &Ctx) {
    search::register(ctx);
    library::register(ctx);
    recent::register(ctx);
    podcasts::register(ctx);
    radio::register(ctx);
    home::register(ctx);
    detail::register(ctx);
    playlist_picker::register(ctx);
    player_bar::register(ctx);
    profile::register(ctx);
    queue::register(ctx);
    update::register(ctx);
}
