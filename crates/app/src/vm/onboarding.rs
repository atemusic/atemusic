//! Máquina de estados del primer inicio.
use am_auth::UserSession;

#[derive(Clone)]
pub enum Onboarding {
    NeedsLogin,
    LoggingIn,
    Ready(UserSession),
    Failed(String),
}

impl Onboarding {
    /// `resolved`: sesión ya guardada (variable de entorno o keyring), si la hay.
    pub fn start(resolved: Option<UserSession>) -> Self {
        match resolved {
            Some(s) => Onboarding::Ready(s),
            None => Onboarding::NeedsLogin,
        }
    }

    /// El usuario pidió iniciar sesión (navegador o pegado).
    pub fn begin(&mut self) {
        if matches!(self, Onboarding::NeedsLogin | Onboarding::Failed(_)) {
            *self = Onboarding::LoggingIn;
        }
    }

    pub fn on_token(&mut self, t: String) {
        *self = Onboarding::Ready(UserSession { media_user_token: t });
    }

    pub fn on_error(&mut self, e: String) {
        *self = Onboarding::Failed(e);
    }

    /// ¿Hay que mostrar el diálogo de inicio de sesión?
    pub fn shows_login(&self) -> bool {
        !matches!(self, Onboarding::Ready(_))
    }
}
