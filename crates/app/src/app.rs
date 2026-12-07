//! Componente raíz (Relm4): arranque, primer inicio, ventana y apagado.
use std::fmt;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use am_auth::{resolve_user_session, KeyringStore, MemoryStore, UserSession, UserTokenStore};
use relm4::adw::{self, prelude::*};
use relm4::gtk::glib;
use relm4::{ComponentParts, ComponentSender, SimpleComponent};

use crate::bridge;
use crate::login::{self, LoginMsg};
use crate::runtime::{BootstrapError, Services};
use crate::shutdown::{shutdown_shared, ShutdownReport};
use crate::tr::tr;
use crate::views::onboarding::OnboardingView;
use crate::views::{register_all, Ctx, Shell, UiCtx};
use crate::vm::onboarding::Onboarding;

pub const APP_ID: &str = "io.github.atemusic.Atemusic";
const SHUTDOWN_TIMEOUT: Duration = Duration::from_millis(1800);

pub struct Args {
    pub no_keyring: bool,
}

pub enum BootResult {
    Ready(Box<Services>),
    NeedsLogin,
    /// Error de arranque; `relogin` si la causa es la sesión.
    Failed { msg: String, relogin: bool },
}

pub enum Msg {
    Boot(BootResult),
    BrowserLogin,
    Pasted(String),
    Login(LoginMsg),
    Relogin,
    /// «Cerrar sesión» del menú del usuario: borra el token y pide iniciar sesión de nuevo.
    Logout,
    /// Abre el diálogo de inicio de sesión (respuesta «Iniciar sesión» del aviso).
    ShowLogin,
    /// «Más tarde»: el aviso se cierra y puede volver a pedirse.
    ReloginDismissed,
    CloseRequested,
}

impl fmt::Debug for Msg {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Nunca se imprime un token.
        f.write_str(match self {
            Msg::Boot(_) => "Boot",
            Msg::BrowserLogin => "BrowserLogin",
            Msg::Pasted(_) => "Pasted",
            Msg::Login(_) => "Login",
            Msg::Relogin => "Relogin",
            Msg::Logout => "Logout",
            Msg::ShowLogin => "ShowLogin",
            Msg::ReloginDismissed => "ReloginDismissed",
            Msg::CloseRequested => "CloseRequested",
        })
    }
}

pub struct App {
    store: Arc<dyn UserTokenStore>,
    state: Onboarding,
    shell: Shell,
    onboarding: Rc<OnboardingView>,
    ctx: Option<Ctx>,
    login_tx: async_channel::Sender<LoginMsg>,
    /// Sesión caducada con la app ya en marcha: tras el login hay que reiniciar (el CDM solo se inicia una vez).
    relogin: bool,
    dialog_open: bool,
    /// El aviso «Vuelve a iniciar sesión» está en pantalla.
    relogin_prompted: bool,
}

fn boot(store: Arc<dyn UserTokenStore>, tx: async_channel::Sender<BootResult>) {
    let tx2 = tx.clone();
    let spawned = std::thread::Builder::new().name("atemusic-boot".into()).spawn(move || {
        let res = match resolve_user_session(store.as_ref()) {
            Err(e) => BootResult::Failed { msg: crate::user_error::with_detail("boot-session-failed", &e), relogin: false },
            Ok(None) => BootResult::NeedsLogin,
            Ok(Some((session, _))) => bootstrap(session),
        };
        let _ = tx.send_blocking(res);
    });
    if let Err(e) = spawned {
        let _ = tx2.try_send(BootResult::Failed { msg: crate::user_error::with_detail("boot-thread-failed", &e), relogin: false });
    }
}

fn bootstrap(session: UserSession) -> BootResult {
    match Services::bootstrap(session) {
        Ok(s) => BootResult::Ready(Box::new(s)),
        Err(BootstrapError::Auth) => BootResult::Failed { msg: tr("error-session-expired"), relogin: true },
        Err(e) => BootResult::Failed { msg: crate::user_error::bootstrap(&e), relogin: false },
    }
}

impl SimpleComponent for App {
    type Init = Args;
    type Input = Msg;
    type Output = ();
    type Root = adw::ApplicationWindow;
    type Widgets = ();

    fn init_root() -> Self::Root {
        adw::ApplicationWindow::builder().build()
    }

    fn init(args: Args, root: Self::Root, sender: ComponentSender<Self>) -> ComponentParts<Self> {
        let store: Arc<dyn UserTokenStore> =
            if args.no_keyring { Arc::new(MemoryStore::default()) } else { Arc::new(KeyringStore::new()) };
        let shell = Shell::new(root.clone());

        let s = sender.input_sender().clone();
        let s2 = s.clone();
        let onboarding = OnboardingView::new(
            move || {
                let _ = s.send(Msg::BrowserLogin);
            },
            move |t| {
                let _ = s2.send(Msg::Pasted(t));
            },
        );

        let (boot_tx, boot_rx) = async_channel::bounded(1);
        let s = sender.input_sender().clone();
        bridge::forward_async(boot_rx, move |r| {
            let _ = s.send(Msg::Boot(r));
        });
        boot(store.clone(), boot_tx);

        let (login_tx, login_rx) = async_channel::unbounded();
        let s = sender.input_sender().clone();
        bridge::forward_async(login_rx, move |m| {
            let _ = s.send(Msg::Login(m));
        });

        let s = sender.input_sender().clone();
        root.connect_close_request(move |_| {
            let _ = s.send(Msg::CloseRequested);
            glib::Propagation::Stop
        });

        let model = App {
            store,
            state: Onboarding::start(None),
            shell,
            onboarding,
            ctx: None,
            login_tx,
            relogin: false,
            dialog_open: false,
            relogin_prompted: false,
        };
        ComponentParts { model, widgets: () }
    }

    fn update(&mut self, msg: Msg, sender: ComponentSender<Self>) {
        match msg {
            Msg::Boot(BootResult::Ready(services)) => self.on_ready(*services, &sender),
            Msg::Boot(BootResult::NeedsLogin) => {
                self.state = Onboarding::start(None);
                self.shell.show_boot(&tr("boot-sign-in-title"), &tr("boot-sign-in-body"));
                self.show_login();
            }
            Msg::Boot(BootResult::Failed { msg, relogin }) => {
                self.shell.show_boot(&tr("boot-failed-title"), &msg);
                if relogin {
                    self.state.on_error(msg);
                    self.show_login();
                }
            }
            Msg::BrowserLogin => {
                self.state.begin();
                self.onboarding.render(&self.state);
                login::spawn_browser_login(self.store.clone(), self.login_tx.clone());
            }
            Msg::Pasted(text) => match am_auth::login::parse_pasted_token(&text) {
                None => {
                    self.state.on_error(tr("login-token-empty"));
                    self.onboarding.render(&self.state);
                }
                Some(t) => {
                    self.state.begin();
                    self.onboarding.render(&self.state);
                    login::spawn_save(self.store.clone(), t, self.login_tx.clone());
                }
            },
            Msg::Login(LoginMsg::Url(u)) => self.onboarding.set_url(&u),
            Msg::Login(LoginMsg::Error(e)) => {
                self.state.on_error(e);
                self.onboarding.render(&self.state);
            }
            Msg::Login(LoginMsg::Token(t)) => {
                self.state.on_token(t);
                self.onboarding.render(&self.state);
                self.onboarding.close();
                self.dialog_open = false;
                if self.relogin {
                    self.alert_restart();
                } else {
                    self.shell.show_boot(&tr("boot-starting"), &tr("boot-opening-session"));
                    let (tx, rx) = async_channel::bounded(1);
                    let s = sender.input_sender().clone();
                    bridge::forward_async(rx, move |r| {
                        let _ = s.send(Msg::Boot(r));
                    });
                    boot(self.store.clone(), tx);
                }
            }
            Msg::Relogin => {
                if self.relogin_prompted {
                    return;
                }
                self.relogin_prompted = true;
                self.relogin = true;
                let dlg = adw::AlertDialog::new(Some(&tr("login-relogin-title")), Some(&tr("login-expired-body")));
                dlg.add_response("later", &tr("common-later"));
                dlg.add_response("login", &tr("login-sign-in"));
                dlg.set_response_appearance("login", adw::ResponseAppearance::Suggested);
                dlg.set_default_response(Some("login"));
                let s = sender.input_sender().clone();
                dlg.connect_response(None, move |_, r| {
                    let _ = s.send(if r == "login" { Msg::ShowLogin } else { Msg::ReloginDismissed });
                });
                dlg.present(Some(&self.shell.window));
                self.state = Onboarding::NeedsLogin;
            }
            Msg::Logout => {
                if let Err(e) = self.store.clear() {
                    self.shell.toast(&crate::user_error::with_detail("login-sign-out-failed", &e));
                    return;
                }
                // Como con la sesión caducada: tras iniciar sesión hay que reiniciar (el CDM se inicia una vez).
                self.relogin = true;
                self.state = Onboarding::NeedsLogin;
                self.show_login();
            }
            Msg::ShowLogin => {
                self.relogin_prompted = false;
                self.show_login();
            }
            Msg::ReloginDismissed => self.relogin_prompted = false,
            Msg::CloseRequested => self.close(),
        }
    }
}

impl App {
    fn show_login(&mut self) {
        self.onboarding.render(&self.state);
        if !self.dialog_open {
            self.dialog_open = true;
            self.onboarding.present(&self.shell.window);
        }
    }

    fn alert_restart(&self) {
        let dlg = adw::AlertDialog::new(
            Some(&tr("login-saved-title")),
            Some(&tr("login-saved-body")),
        );
        dlg.add_response("close", &tr("common-close"));
        let w = self.shell.window.clone();
        dlg.connect_response(None, move |_, _| w.close());
        dlg.present(Some(&self.shell.window));
    }

    fn on_ready(&mut self, services: Services, sender: &ComponentSender<Self>) {
        if self.ctx.is_some() {
            return;
        }
        let services = Arc::new(services);
        let s = sender.input_sender().clone();
        let ctx = UiCtx::new(
            services.clone(),
            self.shell.clone(),
            Rc::new(move || {
                let _ = s.send(Msg::Relogin);
            }),
        );
        if services.engine.is_none() {
            let detail = services.cdm_error.clone().or_else(|| services.audio_error.clone()).unwrap_or_default();
            self.shell.set_banner(&tr("player-unavailable"), Some(&tr("common-details")));
            let w = self.shell.window.clone();
            self.shell.connect_banner_clicked(move || {
                let dlg = adw::AlertDialog::new(Some(&tr("player-unavailable")), Some(&detail));
                dlg.add_response("ok", &tr("common-got-it"));
                dlg.present(Some(&w));
            });
        }
        if let Some(rx) = services.take_events() {
            let c = ctx.clone();
            // Guarda el volumen fuera del hilo de GTK; el valor ya guardado (restaurado en el
            // arranque) no se reescribe.
            let saver = crate::runtime::saved_volume_path().map(|p| {
                let last = crate::volume_store::load(&p);
                crate::volume_store::VolumeSaver::new(p, last)
            });
            bridge::spawn_forward(rx, move |ev| {
                if let (Some(s), player::engine::Event::Volume(v)) = (&saver, &ev) {
                    s.observe(*v);
                }
                c.dispatch(&ev)
            });
        }
        let s = sender.input_sender().clone();
        self.shell.sidebar.connect_logout(move || {
            let _ = s.send(Msg::Logout);
        });
        register_all(&ctx);
        // Tras registrar las páginas: `show_main` selecciona Home, y `Pages::show` solo ejecuta
        // `on_first_show` si la página ya existe.
        self.shell.show_main();
        self.ctx = Some(ctx);
    }

    fn close(&mut self) {
        self.shell.window.set_visible(false);
        let report = self.ctx.take().map(|ctx| {
            ctx.save_progress_blocking();
            let mpris = ctx.mpris.borrow_mut().take();
            shutdown_shared(&ctx.services, mpris, SHUTDOWN_TIMEOUT)
        });
        if let Some(ShutdownReport { engine_joined: false, .. }) = report {
            eprintln!("aviso: el motor no terminó a tiempo");
        }
        relm4::main_application().quit();
    }
}
