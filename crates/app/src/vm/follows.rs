//! Único sitio que cambia suscripción/favorita; no muestra avisos ni conoce páginas.
//!
//! Hace el cambio sobre los servicios concretos (SQLite, y red al suscribirse desde un
//! resultado de búsqueda) y devuelve qué cambió. Quien llama decide a quién avisa.
use podcasts::NetError;

/// Qué cambió. Lleva el valor final (no «invertir»), para que las páginas lo fijen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FollowChange {
    Show { id: String, subscribed: bool },
    Station { id: String, favorite: bool },
}

/// Programa sobre el que se actúa: un resultado de búsqueda (quizá sin guardar) o uno ya guardado.
#[derive(Clone, Debug)]
pub enum SubscribeTarget {
    Hit(podcasts::SearchHit),
    Stored(String),
}

impl SubscribeTarget {
    pub fn show_id(&self) -> String {
        match self {
            SubscribeTarget::Hit(hit) => podcasts::model::show_id(&hit.feed_url),
            SubscribeTarget::Stored(id) => id.clone(),
        }
    }
}

/// Suscribe (`want`) o desuscribe. Suscribir desde un `Hit` descarga el feed; el resto solo toca
/// SQLite, fuera del reactor. Desuscribir un programa que no está en la base no falla.
pub async fn set_subscribed(svc: &podcasts::Podcasts, target: SubscribeTarget, want: bool) -> Result<FollowChange, NetError> {
    if let (true, SubscribeTarget::Hit(hit)) = (want, &target) {
        let show = svc.subscribe(hit).await?;
        return Ok(FollowChange::Show { id: show.id, subscribed: true });
    }
    let id = target.show_id();
    let store = svc.store().clone();
    let id2 = id.clone();
    crate::bridge::unblock(move || store.set_subscribed(&id2, want).map_err(NetError::from))
        .await
        .unwrap_or_else(|| Err(NetError::Http("task cancelled".into())))?;
    Ok(FollowChange::Show { id, subscribed: want })
}

/// Marca o desmarca una emisora como favorita (síncrona: solo SQLite).
pub fn set_favorite(svc: &radio::Radio, st: &radio::model::Station, want: bool) -> Result<FollowChange, radio::RadioError> {
    svc.set_favorite(st, want)?;
    Ok(FollowChange::Station { id: st.id.clone(), favorite: want })
}
