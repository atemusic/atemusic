//! Consulta SWR del perfil del usuario (nombre y avatar): casi nunca cambia, TTL de 24 h.
use std::time::Duration;

use am_api::UserProfile;

use crate::{swr, Library, Query};

pub(crate) const PROFILE_TTL: Duration = Duration::from_secs(24 * 60 * 60);
const KIND: &str = "profile";
const ID: &str = "me";
pub(crate) const PROFILE_KEY: &str = "profile:me";

impl Library {
    /// Perfil del usuario (`None` si Apple no lo ofrece), stale-while-revalidate.
    pub async fn profile(&self) -> Query<Option<UserProfile>> {
        let cached = self.blocking(move |c| c.get_entity::<Option<UserProfile>>(KIND, ID).ok().flatten()).await.flatten();
        swr::run(
            &self.ctx,
            &self.rt,
            PROFILE_KEY.into(),
            PROFILE_TTL,
            cached,
            Box::new(|a| Box::pin(async move { a.profile().await })),
            Box::new(|c, v: &Option<UserProfile>| {
                let _ = c.transaction(|tx| tx.put_entity(KIND, ID, v));
            }),
        )
    }
}
