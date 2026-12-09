//! Comprobador periódico de versión y flujo de actualización del AppImage.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use relm4::adw::{self, prelude::*};
use relm4::gtk::{self, gio};

use super::Ctx;
use crate::bridge::forward_async;
use crate::tr::{tr, tr_args, Arg};
use crate::update::{self, Release};

/// Cada cuánto se consulta la última release.
const CHECK_EVERY: Duration = Duration::from_secs(6 * 3600);

/// Qué hacer cuando el usuario pulsa «Actualizar».
#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    InstallFromAppImage(PathBuf),
    OpenLink,
}

/// `$APPIMAGE` se hereda por el entorno (otro AppImage, terminal, IDE), así que solo se confía
/// en él si esta build es de CI (`has_tag`) y el ejecutable corre desde el `$APPDIR` montado.
pub fn is_own_appimage(appimage: &Path, appdir: Option<&Path>, exe: &Path, has_tag: bool) -> bool {
    has_tag && appimage.is_absolute() && appdir.is_some_and(|d| exe.starts_with(d))
}

pub fn choose_action(
    release: &Release,
    appimage_env: Option<&OsStr>,
    appdir: Option<&Path>,
    exe: &Path,
    has_tag: bool,
    can_replace: impl Fn(&Path) -> bool,
) -> Action {
    let installable = release.asset.as_ref().is_some_and(|a| a.sha256.is_some());
    match appimage_env.map(Path::new) {
        Some(p) if installable && is_own_appimage(p, appdir, exe, has_tag) && can_replace(p) => {
            Action::InstallFromAppImage(p.to_path_buf())
        }
        _ => Action::OpenLink,
    }
}

/// Clave i18n del motivo de un fallo de actualización (el texto de `UpdateError` está en inglés).
pub fn error_key(e: &update::UpdateError) -> &'static str {
    use update::UpdateError::*;
    match e {
        Network(_) => "update-error-network",
        Parse(_) => "update-error-unexpected",
        Io(_) => "update-error-io",
        Checksum => "update-error-checksum",
    }
}

pub fn register(ctx: &Ctx) {
    let sidebar = ctx.shell.sidebar.clone();
    let current: Rc<RefCell<Option<Release>>> = Rc::new(RefCell::new(None));

    // Comprobador: los fallos (sin red, 403, JSON raro) se ignoran y se reintenta en el siguiente ciclo.
    let (tx, rx) = async_channel::unbounded::<Option<Release>>();
    {
        let (sidebar, current, ctx) = (sidebar.clone(), current.clone(), ctx.clone());
        forward_async(rx, move |release| {
            sidebar.set_update_available(release.as_ref().map(|r| r.tag.as_str()));
            ctx.set_tray_update(release.as_ref().map(|r| r.tag.as_str()));
            *current.borrow_mut() = release;
        });
    }
    ctx.services.rt.spawn(async move {
        let Ok(client) = update::http_client() else { return };
        let mut tick = tokio::time::interval(CHECK_EVERY);
        // Tras suspender el equipo no se recuperan los ciclos perdidos en ráfaga.
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tick.tick().await;
            if let Ok(latest) = update::fetch_latest(&client, &update::api_url()).await {
                let newer = update::is_newer(&crate::build_info::current(), &latest.tag);
                if tx.send(newer.then_some(latest)).await.is_err() {
                    return;
                }
            }
        }
    });

    let ctx = ctx.clone();
    sidebar.connect_update(move || {
        let Some(release) = current.borrow().clone() else { return };
        let appimage = std::env::var_os("APPIMAGE");
        let appdir = std::env::var_os("APPDIR").map(PathBuf::from);
        let exe = std::env::current_exe().unwrap_or_default();
        let has_tag = crate::build_info::current().tag.is_some();
        match choose_action(&release, appimage.as_deref(), appdir.as_deref(), &exe, has_tag, update::can_replace) {
            Action::OpenLink => link_dialog(&ctx, &release, &tr("update-new-version-link")),
            Action::InstallFromAppImage(path) => install(&ctx, release, path),
        }
    });
}

/// Abre la página de la release en el navegador.
fn open_link(window: &adw::ApplicationWindow, url: &str) {
    gtk::UriLauncher::new(url).launch(Some(window), gio::Cancellable::NONE, |_| {});
}

/// Aviso con botón para abrir la página de la release además de cerrar.
fn link_dialog(ctx: &Ctx, release: &Release, text: &str) {
    let dialog = adw::AlertDialog::new(Some("atemusic"), Some(text));
    dialog.add_responses(&[("close", &tr("common-close")), ("open", &tr("update-open-release"))]);
    dialog.set_default_response(Some("open"));
    dialog.set_close_response("close");
    let (window, url) = (ctx.shell.window.clone(), release.page_url.clone());
    dialog.connect_response(None, move |_, id| {
        if id == "open" {
            open_link(&window, &url);
        }
    });
    dialog.present(Some(&ctx.shell.window));
}

/// Descarga, verifica y reemplaza el AppImage; después relanza la app.
fn install(ctx: &Ctx, release: Release, path: PathBuf) {
    let Some(asset) = release.asset.clone() else { return };
    let progress = adw::AlertDialog::new(Some("atemusic"), Some(&tr("update-downloading")));
    progress.set_can_close(false);
    progress.present(Some(&ctx.shell.window));

    let done_ctx = ctx.clone();
    let target = path.clone();
    crate::bridge::run_async(
        ctx.services.rt.handle(),
        async move {
            let client = update::download_client()?;
            update::download_and_replace(&client, &asset, &target).await
        },
        move |res| {
            progress.force_close();
            let detail = match res {
                Some(Ok(())) => {
                    // Cierre ordenado (guarda progreso, apaga MPRIS y motor); `main` hace el exec después.
                    update::request_relaunch(path);
                    done_ctx.shell.window.close();
                    return;
                }
                Some(Err(e)) => tr(error_key(&e)),
                None => tr("update-error-cancelled"),
            };
            let text = tr_args("update-failed", &[("detail", Arg::Str(&detail))]);
            link_dialog(&done_ctx, &release, &text);
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::update::Asset;

    fn rel(asset: Option<Asset>) -> Release {
        Release { tag: "build-20261207-abc".into(), page_url: "https://x".into(), asset }
    }
    fn asset(sha: Option<&str>) -> Asset {
        Asset { url: "https://x/a".into(), sha256: sha.map(String::from) }
    }
    const OK: fn(&Path) -> bool = |_| true;
    const APPDIR: &str = "/tmp/.mount_atemusAB";
    const EXE: &str = "/tmp/.mount_atemusAB/usr/bin/atemusic";
    const IMG: &str = "/home/u/atemusic.AppImage";

    fn choose(r: &Release, env: Option<&str>, appdir: Option<&str>, exe: &str, tag: bool, w: fn(&Path) -> bool) -> Action {
        choose_action(r, env.map(OsStr::new), appdir.map(Path::new), Path::new(exe), tag, w)
    }

    #[test]
    fn own_appimage_requires_tag_appdir_and_exe_inside() {
        let (img, dir, exe) = (Path::new(IMG), Path::new(APPDIR), Path::new(EXE));
        assert!(is_own_appimage(img, Some(dir), exe, true));
        assert!(!is_own_appimage(img, Some(dir), exe, false), "sin tag (build de fuente)");
        assert!(!is_own_appimage(img, None, exe, true), "sin APPDIR");
        assert!(!is_own_appimage(img, Some(dir), Path::new("/home/me/target/debug/atemusic"), true), "exe fuera de APPDIR");
        assert!(!is_own_appimage(img, Some(Path::new("/tmp/.mount_atemusA")), exe, true), "prefijo textual no vale");
        assert!(!is_own_appimage(Path::new("rel.AppImage"), Some(dir), exe, true), "ruta relativa");
    }

    #[test]
    fn installs_when_own_appimage_with_digest_and_writable_dir() {
        let r = rel(Some(asset(Some("ab"))));
        assert_eq!(choose(&r, Some(IMG), Some(APPDIR), EXE, true, OK), Action::InstallFromAppImage(IMG.into()));
    }
    #[test]
    fn link_when_appimage_env_is_inherited() {
        // Ejecutado desde otro AppImage o un terminal: $APPIMAGE existe pero no es el nuestro.
        let r = rel(Some(asset(Some("ab"))));
        assert_eq!(choose(&r, Some(IMG), None, "/home/me/target/debug/atemusic", true, OK), Action::OpenLink);
        assert_eq!(choose(&r, Some(IMG), Some(APPDIR), EXE, false, OK), Action::OpenLink);
    }
    #[test]
    fn link_without_appimage_env() {
        assert_eq!(choose(&rel(Some(asset(Some("ab")))), None, Some(APPDIR), EXE, true, OK), Action::OpenLink);
    }
    #[test]
    fn link_without_asset() {
        assert_eq!(choose(&rel(None), Some(IMG), Some(APPDIR), EXE, true, OK), Action::OpenLink);
    }
    #[test]
    fn link_without_digest() {
        let r = rel(Some(asset(None)));
        assert_eq!(choose(&r, Some(IMG), Some(APPDIR), EXE, true, OK), Action::OpenLink);
    }
    #[test]
    fn link_when_dir_not_writable() {
        let r = rel(Some(asset(Some("ab"))));
        assert_eq!(choose(&r, Some(IMG), Some(APPDIR), EXE, true, |_| false), Action::OpenLink);
    }

    #[test]
    fn error_key_maps_each_category() {
        use crate::update::UpdateError::*;
        assert_eq!(error_key(&Network("x".into())), "update-error-network");
        assert_eq!(error_key(&Parse("x".into())), "update-error-unexpected");
        assert_eq!(error_key(&Io("x".into())), "update-error-io");
        assert_eq!(error_key(&Checksum), "update-error-checksum");
    }
}
