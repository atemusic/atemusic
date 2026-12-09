//! Consulta de la última release publicada en GitHub (sin GTK).

use crate::build_info::{tag_day, BuildInfo};
use serde::Deserialize;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

pub const LATEST_URL: &str = "https://api.github.com/repos/atemusic/atemusic/releases/latest";
pub const ASSET_NAME: &str = "atemusic-x86_64.AppImage";

/// Fichero AppImage de una release. `sha256` en minúsculas y sin el prefijo `sha256:`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asset {
    pub url: String,
    pub sha256: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub tag: String,
    pub page_url: String,
    pub asset: Option<Asset>,
}

#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    #[error("network: {0}")]
    Network(String),
    #[error("unexpected response: {0}")]
    Parse(String),
    #[error("io: {0}")]
    Io(String),
    #[error("checksum mismatch")]
    Checksum,
}

#[derive(Deserialize)]
struct RawRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    assets: Vec<RawAsset>,
}

#[derive(Deserialize)]
struct RawAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    digest: Option<String>,
}

/// Consulta `url` (normalmente [`LATEST_URL`]) y devuelve la release con su asset AppImage, si lo hay.
pub async fn fetch_latest(client: &reqwest::Client, url: &str) -> Result<Release, UpdateError> {
    let resp = client
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| UpdateError::Network(e.to_string()))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(UpdateError::Network(format!("HTTP {status}")));
    }
    let body = resp
        .text()
        .await
        .map_err(|e| UpdateError::Network(e.to_string()))?;
    let raw: RawRelease =
        serde_json::from_str(&body).map_err(|e| UpdateError::Parse(e.to_string()))?;
    let asset = raw
        .assets
        .into_iter()
        .find(|a| a.name == ASSET_NAME)
        .map(|a| Asset {
            url: a.browser_download_url,
            sha256: a.digest.as_deref().and_then(parse_digest),
        });
    Ok(Release { tag: raw.tag_name, page_url: raw.html_url, asset })
}

/// `"sha256:<hex>"` -> hex en minúsculas; cualquier otro formato -> `None`.
fn parse_digest(d: &str) -> Option<String> {
    let hex = d.strip_prefix("sha256:")?;
    let valid = hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit());
    valid.then(|| hex.to_ascii_lowercase())
}

/// ¿Es `latest_tag` más nuevo que la build actual?
/// Con tag propio basta que sea distinto; sin tag (fuente) se compara el día del commit.
pub fn is_newer(current: &BuildInfo, latest_tag: &str) -> bool {
    if let Some(own) = current.tag {
        return own != latest_tag;
    }
    match (current.commit_day, tag_day(latest_tag)) {
        (Some(mine), Some(theirs)) => theirs > mine,
        _ => false,
    }
}

/// Cliente HTTP anónimo con `User-Agent: atemusic` y timeout de 15 s.
pub fn http_client() -> Result<reqwest::Client, UpdateError> {
    let builder = reqwest::Client::builder().user_agent("atemusic").timeout(Duration::from_secs(15));
    // En depuración se permite http para probar con un servidor local (`ATEMUSIC_UPDATE_URL`).
    #[cfg(not(debug_assertions))]
    let builder = builder.https_only(true);
    builder
        .build()
        .map_err(|e| UpdateError::Network(e.to_string()))
}

/// Cliente para descargar el AppImage: sin timeout total (un fichero grande tarda más de 15 s),
/// solo límite de conexión.
pub fn download_client() -> Result<reqwest::Client, UpdateError> {
    let builder = reqwest::Client::builder().user_agent("atemusic").connect_timeout(Duration::from_secs(15));
    #[cfg(not(debug_assertions))]
    let builder = builder.https_only(true);
    builder
        .build()
        .map_err(|e| UpdateError::Network(e.to_string()))
}

/// URL de la API de releases. En builds de depuración se puede sustituir con `ATEMUSIC_UPDATE_URL`
/// (para probar con un servidor local); en release es siempre `LATEST_URL`.
pub fn api_url() -> String {
    #[cfg(debug_assertions)]
    if let Ok(url) = std::env::var("ATEMUSIC_UPDATE_URL") {
        return url;
    }
    LATEST_URL.to_string()
}

/// Descarga `asset` a un temporal junto a `appimage`, verifica el sha256 (obligatorio),
/// le da modo 0o755 y lo renombra sobre `appimage` de forma atómica.
/// Ante cualquier error el temporal se borra (al soltar `NamedTempFile`) y `appimage` queda intacto.
pub async fn download_and_replace(
    client: &reqwest::Client,
    asset: &Asset,
    appimage: &Path,
) -> Result<(), UpdateError> {
    use sha2::{Digest, Sha256};
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;

    // Sin sha256 no se instala nada: ni siquiera se hace la petición.
    let expected = asset
        .sha256
        .as_deref()
        .ok_or_else(|| UpdateError::Parse("missing sha256 digest".into()))?;
    let dir = appimage
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));

    let mut resp = client
        .get(&asset.url)
        .send()
        .await
        .map_err(|e| UpdateError::Network(e.to_string()))?;
    if !resp.status().is_success() {
        return Err(UpdateError::Network(format!("HTTP {}", resp.status())));
    }
    let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(|e| UpdateError::Io(e.to_string()))?;
    let mut hasher = Sha256::new();
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| UpdateError::Network(e.to_string()))?
    {
        hasher.update(&chunk);
        tmp.write_all(&chunk).map_err(|e| UpdateError::Io(e.to_string()))?;
    }
    tmp.flush().map_err(|e| UpdateError::Io(e.to_string()))?;
    if !hex::encode(hasher.finalize()).eq_ignore_ascii_case(expected) {
        return Err(UpdateError::Checksum);
    }
    std::fs::set_permissions(tmp.path(), std::fs::Permissions::from_mode(0o755))
        .map_err(|e| UpdateError::Io(e.to_string()))?;
    // Los datos deben estar en disco antes del rename; si no, un corte de luz dejaría un AppImage vacío.
    tmp.as_file().sync_all().map_err(|e| UpdateError::Io(e.to_string()))?;
    tmp.persist(appimage).map_err(|e| UpdateError::Io(e.error.to_string()))?;
    // Asegura también el rename; un fallo aquí no invalida la instalación.
    if let Ok(d) = std::fs::File::open(dir) {
        let _ = d.sync_all();
    }
    Ok(())
}

/// ¿Se puede crear un fichero en el directorio de `appimage`?
pub fn can_replace(appimage: &Path) -> bool {
    let dir = appimage
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    tempfile::NamedTempFile::new_in(dir).is_ok()
}

/// Variables que el AppRun/hook del AppImage viejo fija y que no deben heredar el nuevo.
const APPIMAGE_VARS: &[&str] = &[
    "APPDIR",
    "APPIMAGE",
    "ARGV0",
    "OWD",
    "GTK_DATA_PREFIX",
    "GTK_EXE_PREFIX",
    "GTK_PATH",
    "GTK_IM_MODULE_FILE",
    "GDK_PIXBUF_MODULE_FILE",
    "GSETTINGS_SCHEMA_DIR",
    "GI_TYPELIB_PATH",
    "GIO_MODULE_DIR",
];
/// Variables de lista (separadas por `:`) de las que se quitan las entradas bajo el `$APPDIR` viejo.
const APPIMAGE_LISTS: &[&str] = &["XDG_DATA_DIRS", "PATH", "LD_LIBRARY_PATH", "XDG_CONFIG_DIRS"];

/// Calcula cómo limpiar el entorno antes de lanzar el AppImage nuevo: devuelve las variables
/// a quitar y las que hay que fijar (listas ya sin entradas bajo `appdir`).
pub fn clean_env(
    vars: impl Iterator<Item = (OsString, OsString)>,
    appdir: &Path,
) -> (Vec<OsString>, Vec<(OsString, OsString)>) {
    use std::os::unix::ffi::{OsStrExt, OsStringExt};
    let (mut remove, mut set) = (Vec::new(), Vec::new());
    for (k, v) in vars {
        if APPIMAGE_VARS.iter().any(|n| k == *n) {
            remove.push(k);
        } else if !appdir.as_os_str().is_empty() && APPIMAGE_LISTS.iter().any(|n| k == *n) {
            let entries: Vec<&[u8]> = v.as_bytes().split(|b| *b == b':').collect();
            let kept: Vec<&[u8]> = entries
                .iter()
                .copied()
                .filter(|e| e.is_empty() || !Path::new(OsStr::from_bytes(e)).starts_with(appdir))
                .collect();
            if kept.len() == entries.len() {
                continue;
            }
            let joined = kept.join(&b':');
            if joined.is_empty() {
                remove.push(k);
            } else {
                set.push((k, OsString::from_vec(joined)));
            }
        }
    }
    (remove, set)
}

static RELAUNCH: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Pide relanzar `appimage` cuando la app termine su cierre ordenado.
pub fn request_relaunch(appimage: PathBuf) {
    *RELAUNCH.lock().unwrap_or_else(|e| e.into_inner()) = Some(appimage);
}

/// Indica, sin consumirla, si hay una petición de relanzado pendiente.
pub fn relaunch_pending() -> bool {
    RELAUNCH.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}

/// Recoge (y consume) la petición de relanzado, si la hay.
pub fn take_relaunch() -> Option<PathBuf> {
    RELAUNCH.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// Sustituye el proceso por `appimage` con los mismos argumentos, entorno limpio del AppImage
/// viejo y sin fds heredados (≥ 3). Solo vuelve si falla, y entonces devuelve el error.
pub fn exec_relaunch(appimage: &Path) -> std::io::Error {
    use std::os::unix::process::CommandExt;
    let appdir = std::env::var_os("APPDIR").map(PathBuf::from).unwrap_or_default();
    let (remove, set) = clean_env(std::env::vars_os(), &appdir);
    let mut cmd = std::process::Command::new(appimage);
    cmd.args(std::env::args_os().skip(1));
    for k in remove {
        cmd.env_remove(k);
    }
    for (k, v) in set {
        cmd.env(k, v);
    }
    // SAFETY: solo se llama a un syscall (async-signal-safe) justo antes del exec.
    unsafe {
        cmd.pre_exec(|| {
            libc::syscall(libc::SYS_close_range, 3u32, u32::MAX, 0u32);
            Ok(())
        });
    }
    cmd.exec()
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[tokio::test]
    async fn download_client_has_no_total_timeout() {
        // El servidor tarda más que un timeout corto; el cliente de descarga no debe cortar por tiempo total.
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/slow"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(b"ok".to_vec()).set_delay(Duration::from_millis(300)))
            .mount(&server)
            .await;
        let client = download_client().unwrap();
        let body = client.get(format!("{}/slow", server.uri())).send().await.unwrap().bytes().await.unwrap();
        assert_eq!(&body[..], b"ok");
    }

    #[test]
    fn api_url_defaults_to_latest_url() {
        std::env::remove_var("ATEMUSIC_UPDATE_URL");
        assert_eq!(api_url(), LATEST_URL);
    }

    fn info(tag: Option<&'static str>, day: Option<&'static str>) -> BuildInfo {
        BuildInfo { tag, commit_day: day }
    }

    #[test]
    fn newer_with_own_tag_when_different() {
        let b = info(Some("build-20261201-aaaaaaa"), None);
        assert!(is_newer(&b, "build-20261207-bbbbbbb"));
    }

    #[test]
    fn not_newer_with_same_tag() {
        let b = info(Some("build-20261201-aaaaaaa"), None);
        assert!(!is_newer(&b, "build-20261201-aaaaaaa"));
    }

    #[test]
    fn source_build_compares_days() {
        let b = info(None, Some("20261201"));
        assert!(is_newer(&b, "build-20261207-x1"));
        assert!(!is_newer(&b, "build-20261201-x1"));
        assert!(!is_newer(&b, "build-20261101-x1"));
    }

    #[test]
    fn source_build_without_day_never_notifies() {
        assert!(!is_newer(&info(None, None), "build-20261207-x1"));
    }

    #[test]
    fn invalid_latest_tag_is_not_newer() {
        assert!(!is_newer(&info(None, Some("20261201")), "v2.0"));
    }

    const SHA: &str = "ab12cd34ab12cd34ab12cd34ab12cd34ab12cd34ab12cd34ab12cd34ab12cd34";

    async fn serve(status: u16, body: String) -> (MockServer, String) {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/latest"))
            .respond_with(ResponseTemplate::new(status).set_body_string(body))
            .mount(&server)
            .await;
        let url = format!("{}/latest", server.uri());
        (server, url)
    }

    fn client() -> reqwest::Client {
        http_client().unwrap()
    }

    #[tokio::test]
    async fn fetch_parses_asset_and_digest() {
        let body = format!(
            r#"{{"tag_name":"build-20261207-ab12cd3","html_url":"https://example.test/r",
            "assets":[{{"name":"other.txt","browser_download_url":"https://example.test/o"}},
            {{"name":"{ASSET_NAME}","browser_download_url":"https://example.test/a","digest":"sha256:{}"}}]}}"#,
            SHA.to_uppercase()
        );
        let (_s, url) = serve(200, body).await;
        let r = fetch_latest(&client(), &url).await.unwrap();
        assert_eq!(r.tag, "build-20261207-ab12cd3");
        assert_eq!(r.page_url, "https://example.test/r");
        assert_eq!(
            r.asset,
            Some(Asset { url: "https://example.test/a".into(), sha256: Some(SHA.into()) })
        );
    }

    #[tokio::test]
    async fn fetch_without_appimage_asset() {
        let body = r#"{"tag_name":"build-20261207-a1","html_url":"u","assets":[{"name":"x","browser_download_url":"y"}]}"#;
        let (_s, url) = serve(200, body.into()).await;
        assert_eq!(fetch_latest(&client(), &url).await.unwrap().asset, None);
    }

    #[tokio::test]
    async fn fetch_asset_without_digest() {
        let body = format!(
            r#"{{"tag_name":"t","html_url":"u","assets":[{{"name":"{ASSET_NAME}","browser_download_url":"y"}}]}}"#
        );
        let (_s, url) = serve(200, body).await;
        let a = fetch_latest(&client(), &url).await.unwrap().asset.unwrap();
        assert_eq!(a.sha256, None);
    }

    #[tokio::test]
    async fn fetch_http_403_is_network_error() {
        let (_s, url) = serve(403, "rate limited".into()).await;
        assert!(matches!(fetch_latest(&client(), &url).await, Err(UpdateError::Network(_))));
    }

    #[tokio::test]
    async fn fetch_garbage_is_parse_error() {
        let (_s, url) = serve(200, "not json".into()).await;
        assert!(matches!(fetch_latest(&client(), &url).await, Err(UpdateError::Parse(_))));
    }

    // ---- descarga y reemplazo ----

    use sha2::{Digest, Sha256};
    use std::os::unix::fs::PermissionsExt;
    use wiremock::matchers::any;

    fn sha_of(b: &[u8]) -> String {
        hex::encode(Sha256::digest(b))
    }

    async fn serve_file(status: u16, body: &[u8], expected: Option<u64>) -> (MockServer, String) {
        let server = MockServer::start().await;
        let mut m = Mock::given(method("GET"))
            .and(path("/app"))
            .respond_with(ResponseTemplate::new(status).set_body_bytes(body.to_vec()));
        if let Some(n) = expected {
            m = m.expect(n);
        }
        m.mount(&server).await;
        let url = format!("{}/app", server.uri());
        (server, url)
    }

    fn entries(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }

    #[tokio::test]
    async fn replaces_on_matching_digest() {
        let (_s, url) = serve_file(200, b"new", None).await;
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("my \"app\" x.AppImage");
        std::fs::write(&target, b"old").unwrap();
        let asset = Asset { url, sha256: Some(sha_of(b"new")) };
        download_and_replace(&client(), &asset, &target).await.unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"new");
        let mode = std::fs::metadata(&target).unwrap().permissions().mode();
        assert!(mode & 0o111 != 0);
        assert_eq!(entries(dir.path()), vec!["my \"app\" x.AppImage".to_string()]);
    }

    #[tokio::test]
    async fn keeps_original_on_digest_mismatch() {
        let (_s, url) = serve_file(200, b"new", None).await;
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("app.AppImage");
        std::fs::write(&target, b"old").unwrap();
        let asset = Asset { url, sha256: Some(sha_of(b"other")) };
        let r = download_and_replace(&client(), &asset, &target).await;
        assert!(matches!(r, Err(UpdateError::Checksum)));
        assert_eq!(std::fs::read(&target).unwrap(), b"old");
        assert_eq!(entries(dir.path()), vec!["app.AppImage".to_string()]);
    }

    #[tokio::test]
    async fn refuses_without_digest() {
        let server = MockServer::start().await;
        Mock::given(any()).respond_with(ResponseTemplate::new(200)).expect(0).mount(&server).await;
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("app.AppImage");
        std::fs::write(&target, b"old").unwrap();
        let asset = Asset { url: format!("{}/app", server.uri()), sha256: None };
        let r = download_and_replace(&client(), &asset, &target).await;
        assert!(matches!(r, Err(UpdateError::Parse(_))));
        assert_eq!(std::fs::read(&target).unwrap(), b"old");
        drop(server); // verifica expect(0)
    }

    #[tokio::test]
    async fn keeps_original_on_http_error() {
        let (_s, url) = serve_file(500, b"boom", None).await;
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("app.AppImage");
        std::fs::write(&target, b"old").unwrap();
        let asset = Asset { url, sha256: Some(sha_of(b"boom")) };
        let r = download_and_replace(&client(), &asset, &target).await;
        assert!(matches!(r, Err(UpdateError::Network(_))));
        assert_eq!(std::fs::read(&target).unwrap(), b"old");
        assert_eq!(entries(dir.path()), vec!["app.AppImage".to_string()]);
    }

    #[test]
    fn can_replace_true_on_writable_dir() {
        let dir = tempfile::tempdir().unwrap();
        assert!(can_replace(&dir.path().join("a b.AppImage")));
    }

    #[test]
    fn can_replace_false_on_readonly_dir() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o555)).unwrap();
        let r = can_replace(&dir.path().join("app.AppImage"));
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(!r);
    }

    // ---- entorno del relanzado ----

    fn env_of(pairs: &[(&str, &str)]) -> Vec<(OsString, OsString)> {
        pairs.iter().map(|(k, v)| (OsString::from(*k), OsString::from(*v))).collect()
    }

    #[test]
    fn clean_env_removes_appimage_vars() {
        let vars = env_of(&[("APPDIR", "/tmp/.mount_x"), ("APPIMAGE", "/a"), ("ARGV0", "x"), ("OWD", "/"),
            ("GTK_PATH", "/tmp/.mount_x/lib"), ("HOME", "/home/u"), ("GIO_MODULE_DIR", "/m")]);
        let (remove, set) = clean_env(vars.into_iter(), Path::new("/tmp/.mount_x"));
        let mut r: Vec<_> = remove.iter().map(|k| k.to_str().unwrap()).collect();
        r.sort();
        assert_eq!(r, ["APPDIR", "APPIMAGE", "ARGV0", "GIO_MODULE_DIR", "GTK_PATH", "OWD"]);
        assert!(set.is_empty());
    }

    #[test]
    fn clean_env_filters_list_entries_under_appdir() {
        let vars = env_of(&[
            ("PATH", "/tmp/.mount_x/usr/bin:/usr/bin:/tmp/.mount_xy/bin:/bin"),
            ("XDG_DATA_DIRS", "/tmp/.mount_x/usr/share"),
            ("LD_LIBRARY_PATH", "/opt/lib"),
        ]);
        let (remove, set) = clean_env(vars.into_iter(), Path::new("/tmp/.mount_x"));
        // `/tmp/.mount_xy` no está bajo `/tmp/.mount_x`; una lista que queda vacía se quita.
        assert_eq!(set, env_of(&[("PATH", "/usr/bin:/tmp/.mount_xy/bin:/bin")]));
        assert_eq!(remove, vec![OsString::from("XDG_DATA_DIRS")]);
    }

    #[test]
    fn clean_env_without_appdir_keeps_lists() {
        let vars = env_of(&[("PATH", "/usr/bin:/bin")]);
        let (remove, set) = clean_env(vars.into_iter(), Path::new(""));
        assert!(remove.is_empty() && set.is_empty());
    }

    #[test]
    fn relaunch_request_is_peeked_then_taken_once() {
        // RELAUNCH es global: un único test para que no se pisen en paralelo.
        assert!(!relaunch_pending());
        request_relaunch("/x/app.AppImage".into());
        assert!(relaunch_pending());
        assert!(relaunch_pending(), "mirar no consume");
        assert_eq!(take_relaunch(), Some(PathBuf::from("/x/app.AppImage")));
        assert!(!relaunch_pending());
        assert_eq!(take_relaunch(), None);
    }
}
