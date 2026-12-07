use app::vm::net_error::{net_error_text, NetAction};
use podcasts::feed::FeedError;
use podcasts::NetError;

#[test]
fn offline_is_sin_conexion_everywhere() {
    assert_eq!(net_error_text(&NetError::Offline, NetAction::Search), "Sin conexión");
    assert_eq!(net_error_text(&NetError::Offline, NetAction::Refresh("X")), "Sin conexión");
}

#[test]
fn status_and_other_errors_are_not_offline() {
    let t = net_error_text(&NetError::Status(403), NetAction::Search);
    assert_eq!(t, "No se pudo buscar en el directorio de podcasts");
    let t = net_error_text(&NetError::Http("x".into()), NetAction::Search);
    assert_eq!(t, "No se pudo buscar en el directorio de podcasts");
    let t = net_error_text(&NetError::Json("x".into()), NetAction::Search);
    assert_eq!(t, "No se pudo buscar en el directorio de podcasts");
}

#[test]
fn refresh_failure_names_the_show() {
    let t = net_error_text(&NetError::Status(404), NetAction::Refresh("Mi Programa"));
    assert_eq!(t, "No se pudo actualizar «Mi Programa»");
}

#[test]
fn unreadable_feed_says_invalid() {
    let e = NetError::Feed(FeedError::Invalid("x".into()));
    assert_eq!(net_error_text(&e, NetAction::Refresh("X")), "El feed del programa no es válido");
}
