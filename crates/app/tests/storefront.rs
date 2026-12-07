//! Regresión: el paso del storefront de `bootstrap` con sesión. Antes, el `Sleep` del
//! `timeout` se creaba fuera del runtime y el arranque entraba en pánico ("no reactor running").
use std::sync::Arc;

use am_api::{http_client, AppleMusicClient, Endpoints};
use am_auth::{AuthError, DevToken, DeveloperTokenProvider, UserSession};
use app::runtime::fetch_storefront;
use async_trait::async_trait;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

struct FakeTokens;

#[async_trait]
impl DeveloperTokenProvider for FakeTokens {
    async fn token(&self) -> Result<DevToken, AuthError> {
        Ok(DevToken { jwt: "dev.jwt.test".into(), expires_at: i64::MAX })
    }
}

/// Servidor que contesta `body` (o 500 si es `None`) y un cliente apuntando a él.
fn setup(mock_rt: &tokio::runtime::Runtime, body: Option<&str>) -> (MockServer, AppleMusicClient) {
    let server = mock_rt.block_on(MockServer::start());
    let resp = match body {
        Some(b) => ResponseTemplate::new(200).set_body_raw(b.to_string(), "application/json"),
        None => ResponseTemplate::new(500),
    };
    mock_rt.block_on(Mock::given(method("GET")).and(path("/v1/me/storefront")).respond_with(resp).mount(&server));
    let api = AppleMusicClient::new(
        http_client(),
        Arc::new(FakeTokens),
        UserSession { media_user_token: "mut-test".into() },
    )
    .with_endpoints(Endpoints { api: format!("{}/v1", server.uri()), play: server.uri(), ..Default::default() });
    (server, api)
}

fn services_rt() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap()
}

// Los tests no son `#[tokio::test]` porque `fetch_storefront` hace `block_on` sobre el runtime
// de los servicios; el servidor de pruebas corre en su propio runtime.

#[test]
fn storefront_con_sesion_guarda_y_devuelve_el_storefront() {
    let mock_rt = tokio::runtime::Runtime::new().unwrap();
    let (_server, api) = setup(&mock_rt, Some(r#"{"data":[{"id":"es","type":"storefronts","attributes":{"defaultLanguageTag":"es-ES"}}]}"#));
    let rt = services_rt();
    let dir = tempfile::tempdir().unwrap();
    let sf_file = dir.path().join("atemusic").join("storefront");
    let lang_file = dir.path().join("atemusic").join("account-language");

    let sf = fetch_storefront(&rt, &api, &sf_file, &lang_file).expect("con sesión y red debe dar el storefront");
    assert_eq!(sf, "es");
    assert_eq!(std::fs::read_to_string(&sf_file).unwrap(), "es");
    assert_eq!(std::fs::read_to_string(&lang_file).unwrap(), "es-ES");
}

#[test]
fn respuesta_sin_idioma_conserva_el_idioma_de_cuenta_anterior() {
    let mock_rt = tokio::runtime::Runtime::new().unwrap();
    let (_server, api) = setup(&mock_rt, Some(r#"{"data":[{"id":"es"}]}"#));
    let rt = services_rt();
    let dir = tempfile::tempdir().unwrap();
    let sf_file = dir.path().join("storefront");
    let lang_file = dir.path().join("account-language");
    std::fs::write(&lang_file, "fr-FR").unwrap();

    fetch_storefront(&rt, &api, &sf_file, &lang_file).unwrap();
    assert_eq!(std::fs::read_to_string(&lang_file).unwrap(), "fr-FR");
}

#[test]
fn sin_red_usa_el_storefront_guardado_y_no_toca_el_idioma() {
    let mock_rt = tokio::runtime::Runtime::new().unwrap();
    let (_server, api) = setup(&mock_rt, None); // el servidor responde 500
    let rt = services_rt();
    let dir = tempfile::tempdir().unwrap();
    let sf_file = dir.path().join("storefront");
    let lang_file = dir.path().join("account-language");
    std::fs::write(&sf_file, "fr").unwrap();
    std::fs::write(&lang_file, "fr-FR").unwrap();

    let sf = fetch_storefront(&rt, &api, &sf_file, &lang_file).unwrap();
    assert_eq!(sf, "fr");
    assert_eq!(std::fs::read_to_string(&lang_file).unwrap(), "fr-FR");
}
