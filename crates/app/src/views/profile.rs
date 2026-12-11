//! Usuario al pie de la barra lateral: carga el perfil (SWR de 24 h) y el avatar, y atiende «Acerca de».

use library::Update;
use relm4::adw::{self, prelude::*};

use super::{art, Ctx};
use crate::bridge::forward_async;
use crate::tr::tr;

/// Lado lógico del avatar.
const AVATAR_PX: u32 = 32;

pub fn register(ctx: &Ctx) {
    let sidebar = ctx.shell.sidebar.clone();
    let window = ctx.shell.window.clone();
    sidebar.connect_about(move || {
        let about = adw::AboutDialog::builder()
            .application_name("atemusic")
            .comments(tr("app-description"))
            .version(crate::build_info::display_version(&crate::build_info::current()))
            .build();
        about.present(Some(&window));
    });

    let lang_ctx = ctx.clone();
    sidebar.connect_language(move || super::language::open(&lang_ctx));

    let renderer_ctx = ctx.clone();
    sidebar.connect_renderer(move || super::renderer::open(&renderer_ctx));

    let (tx, rx) = async_channel::unbounded::<Option<library::UserProfile>>();
    {
        let (ctx, sidebar) = (ctx.clone(), sidebar.clone());
        forward_async(rx, move |p| {
            sidebar.set_profile(p.as_ref());
            let art = p.as_ref().and_then(|p| p.artwork.clone());
            let px = AVATAR_PX * sidebar.avatar().scale_factor().max(1) as u32;
            art::show_art(&ctx, sidebar.avatar(), art.as_ref(), px);
        });
    }
    let lib = ctx.services.library.clone();
    ctx.services.rt.spawn(async move {
        let mut q = lib.profile().await;
        if let Some(c) = q.cached.take() {
            let _ = tx.send(c).await;
        }
        while let Some(u) = q.updates.recv().await {
            // Un fallo (red, sesión) deja lo que haya; la sesión caducada la atienden las demás vistas.
            if let Update::Fresh(p) = u {
                let _ = tx.send(p).await;
            }
        }
    });
}
