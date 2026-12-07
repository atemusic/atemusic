//! Consultas SWR de «Recently Added» y «Recently Played» (provisionales, TTL corto).
use std::time::Duration;

use am_api::RecentItem;

use crate::{swr, Library, Query};

/// Los recientes cambian con cada reproducción: TTL corto, independiente de `Ttl`.
pub(crate) const RECENT_TTL: Duration = Duration::from_secs(2 * 60);
const KIND: &str = "recent";
pub(crate) const ADDED_KEY: &str = "recent:added";
pub(crate) const PLAYED_KEY: &str = "recent:played";

impl Library {
    pub async fn recently_added(&self) -> Query<Vec<RecentItem>> {
        self.recent_query("added", ADDED_KEY, |a| Box::pin(async move { a.recently_added().await })).await
    }

    pub async fn recently_played(&self) -> Query<Vec<RecentItem>> {
        self.recent_query("played", PLAYED_KEY, |a| Box::pin(async move { a.recently_played().await })).await
    }

    /// Marca caducada la lista de recién reproducido (p. ej. al cambiar de canción).
    pub fn invalidate_recent_played(&self) {
        self.ctx.swr.invalidate(PLAYED_KEY);
    }

    async fn recent_query(
        &self,
        id: &'static str,
        key: &'static str,
        fetch: impl FnOnce(
                std::sync::Arc<dyn crate::MusicApi>,
            ) -> std::pin::Pin<
                Box<dyn std::future::Future<Output = Result<Vec<RecentItem>, am_api::ApiError>> + Send>,
            > + Send
            + 'static,
    ) -> Query<Vec<RecentItem>> {
        let cached = self.blocking(move |c| c.get_entity::<Vec<RecentItem>>(KIND, id).ok().flatten()).await.flatten();
        swr::run(
            &self.ctx,
            &self.rt,
            key.into(),
            RECENT_TTL,
            cached,
            Box::new(fetch),
            Box::new(move |c, v: &Vec<RecentItem>| {
                let _ = c.transaction(|tx| tx.put_entity(KIND, id, v));
            }),
        )
    }
}
