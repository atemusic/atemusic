//! Consulta SWR de las recomendaciones de la Home (TTL corto).
use std::time::Duration;

use am_api::HomeSection;

use crate::{swr, Library, Query};

pub(crate) const HOME_TTL: Duration = Duration::from_secs(10 * 60);
const KIND: &str = "home";
const ID: &str = "recommendations";
pub(crate) const HOME_KEY: &str = "home:recommendations";

impl Library {
    /// Secciones de recomendaciones personales de la Home (stale-while-revalidate).
    pub async fn home(&self) -> Query<Vec<HomeSection>> {
        let cached = self.blocking(move |c| c.get_entity::<Vec<HomeSection>>(KIND, ID).ok().flatten()).await.flatten();
        swr::run(
            &self.ctx,
            &self.rt,
            HOME_KEY.into(),
            HOME_TTL,
            cached,
            Box::new(|a| Box::pin(async move { a.home().await })),
            Box::new(|c, v: &Vec<HomeSection>| {
                let _ = c.transaction(|tx| tx.put_entity(KIND, ID, v));
            }),
        )
    }
}
