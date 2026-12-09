//! Servicios de la aplicación: runtime tokio (2 hilos), API, biblioteca y motor.
//!
//! Se construyen fuera del hilo de GTK (`bootstrap` bloquea en red y en el CDM).
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use am_api::{ApiError, AppleMusicClient};
use am_auth::{UserSession, WebTokenProvider};
use apple_source::AppleSource;
use http_source::PlainSource;
use library::Library;
use player::engine::{Command, Engine, EngineHandle, Event};
use player::router::RouterSource;
use podcasts::store::Store;
use podcasts::Podcasts;
use crate::user_error;
use widevine::{choose_interface, locate_cdm, read_manifest, Cdm, CdmLibrary, LocateError};

#[derive(Debug, thiserror::Error)]
pub enum BootstrapError {
    /// El token de usuario no es válido: hay que volver a iniciar sesión.
    #[error("session is invalid or expired")]
    Auth,
    /// Sin red y sin storefront guardado de un arranque anterior.
    #[error("offline and no saved data: {0}")]
    Offline(String),
    #[error("could not prepare the cache: {0}")]
    Cache(String),
    #[error("could not create the runtime: {0}")]
    Runtime(String),
}

pub struct Services {
    pub rt: tokio::runtime::Runtime,
    pub api: Arc<AppleMusicClient>,
    pub library: Arc<Library>,
    pub cache: Arc<cache::Cache>,
    /// `None` si no hay CDM o no se pudo abrir la salida de audio.
    pub engine: Option<EngineHandle>,
    /// Mensaje listo para mostrar (con las rutas buscadas) si no se pudo cargar el CDM.
    pub cdm_error: Option<String>,
    /// Mensaje si falló la salida de audio (PipeWire).
    pub audio_error: Option<String>,
    /// Podcasts. Si `podcasts.db` no se pudo abrir, es un almacén en memoria (sin tocar el fichero).
    pub podcasts: Arc<Podcasts>,
    /// Motivo por el que no se pudo abrir `podcasts.db` (el fichero no se modifica ni se borra).
    pub podcasts_error: Option<String>,
    /// Radios. Si `radios.db` no se pudo abrir, es un almacén en memoria (sin tocar el fichero).
    pub radio: Arc<radio::Radio>,
    /// Motivo por el que no se pudo abrir `radios.db` (el fichero no se modifica ni se borra).
    pub radio_error: Option<String>,
    events: Mutex<Option<Receiver<Event>>>,
}

pub fn data_dir(home: &Path) -> PathBuf {
    home.join(".local/share/atemusic")
}

/// Fichero del volumen guardado (ver `volume_store`).
fn volume_file(home: &Path) -> PathBuf {
    data_dir(home).join("volume")
}

/// Fichero de los modos aleatorio/repetir guardados (ver `modes_store`).
fn modes_file(home: &Path) -> PathBuf {
    data_dir(home).join("modes")
}

/// Ruta del fichero de modos guardados, si hay `HOME`.
pub fn saved_modes_path() -> Option<PathBuf> {
    home_dir().ok().map(|h| modes_file(&h))
}

/// Ruta del fichero del volumen guardado, si hay `HOME`.
pub fn saved_volume_path() -> Option<PathBuf> {
    home_dir().ok().map(|h| volume_file(&h))
}

/// Carga el CDM con un localizador inyectable. El error es el texto para el usuario.
/// El CDM solo admite una inicialización por proceso: llámalo una vez.
pub fn load_cdm_with(locate: impl FnOnce() -> Result<PathBuf, LocateError>) -> Result<Arc<Cdm>, String> {
    let path = locate().map_err(|e| user_error::cdm_missing(&e.searched))?;
    let failed = |e: &dyn std::fmt::Display| user_error::with_detail("error-cdm-failed", e);
    let home = home_dir().map_err(|e| failed(&e))?;
    let manifest = read_manifest(&path).map_err(|e| failed(&format!("CDM manifest: {e}")))?;
    let iface = choose_interface(&manifest, &[10])
        .ok_or_else(|| failed(&format!("CDM {} offers no supported interface (10)", manifest.version)))?;
    let lib = Arc::new(CdmLibrary::load(&path).map_err(|e| failed(&e))?);
    let cdm = Cdm::new(lib, iface, &data_dir(&home).join("widevine")).map_err(|e| failed(&format!("could not start the CDM: {e}")))?;
    Ok(Arc::new(cdm))
}

fn home_dir() -> Result<PathBuf, String> {
    std::env::var_os("HOME").map(PathBuf::from).ok_or_else(|| "HOME is not set".to_string())
}

/// Localiza y carga el CDM del sistema (Chrome/Firefox o `ATEMUSIC_WIDEVINE_PATH`).
pub fn load_system_cdm() -> Result<Arc<Cdm>, String> {
    let home = home_dir()?;
    load_cdm_with(|| locate_cdm(Path::new("/"), &home, std::env::var_os("ATEMUSIC_WIDEVINE_PATH").map(PathBuf::from)))
}

impl Services {
    /// Parte ya construida (tests y `bootstrap`). El motor, si lo hay, trae su receptor de eventos.
    pub fn from_parts(
        rt: tokio::runtime::Runtime,
        api: Arc<AppleMusicClient>,
        library: Library,
        cache: Arc<cache::Cache>,
        engine: Option<(EngineHandle, Receiver<Event>)>,
        cdm_error: Option<String>,
        audio_error: Option<String>,
        podcasts: Arc<Podcasts>,
        podcasts_error: Option<String>,
        radio: Arc<radio::Radio>,
        radio_error: Option<String>,
    ) -> Services {
        let (engine, events) = match engine {
            Some((h, rx)) => (Some(h), Some(rx)),
            None => (None, None),
        };
        Services {
            rt,
            api,
            library: Arc::new(library),
            cache,
            engine,
            cdm_error,
            audio_error,
            podcasts,
            podcasts_error,
            radio,
            radio_error,
            events: Mutex::new(events),
        }
    }

    /// Entrega (una sola vez) el receptor de eventos del motor.
    pub fn take_events(&self) -> Option<Receiver<Event>> {
        self.events.lock().unwrap_or_else(|p| p.into_inner()).take()
    }

    /// Bloqueante: no llamar desde el hilo de GTK.
    pub fn bootstrap(session: UserSession) -> Result<Services, BootstrapError> {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .map_err(|e| BootstrapError::Runtime(e.to_string()))?;
        let home = home_dir().map_err(BootstrapError::Runtime)?;
        let http = am_api::http_client();
        let tokens = Arc::new(WebTokenProvider::new(http.clone()));
        let api = Arc::new(AppleMusicClient::new(http.clone(), tokens, session));

        let sf_file = data_dir(&home).join("storefront");
        let lang_file = crate::language_store::account_language_file(&home);
        let storefront = fetch_storefront(&rt, &api, &sf_file, &lang_file)?;

        let cache = Arc::new(cache::Cache::open_default().map_err(|e| BootstrapError::Cache(e.to_string()))?);
        let library = Library::new(api.clone(), cache.clone(), storefront, rt.handle().clone()).with_http(http.clone())
            .with_art_shrinker(Arc::new(crate::artwork::shrink_artwork));

        let (store, podcasts_error) = open_podcast_store(&data_dir(&home).join("podcasts.db"));
        let podcast_http = podcast_http_client().map_err(|e| BootstrapError::Runtime(e.to_string()))?;
        let podcasts = Arc::new(Podcasts::new(store.clone(), podcast_http.clone()));

        let (radio_store, radio_error) = open_radio_store(&data_dir(&home).join("radios.db"));
        let radio = Arc::new(radio::Radio::new(radio_store.clone(), podcast_http.clone()));

        let (engine, cdm_error, audio_error) = match load_system_cdm() {
            Err(msg) => (None, Some(msg), None),
            Ok(cdm) => match player::output::PipeWireOutput::open(44100, 2) {
                Err(e) => (None, None, Some(user_error::with_detail("error-audio-output", &e))),
                Ok(out) => {
                    let _g = rt.enter();
                    let apple = Arc::new(AppleSource::new(api.clone(), cdm, http));
                    let live = Arc::new(http_source::LiveSource::new(podcast_http.clone(), radio_store, rt.handle().clone()));
                    let plain = Arc::new(PlainSource::new(podcast_http, store.clone(), rt.handle().clone()));
                    let source = Arc::new(
                        RouterSource::new(apple).route(podcasts::model::TRACK_PREFIX, plain).route(radio::model::TRACK_PREFIX, live),
                    );
                    let engine = Engine::spawn(source, Box::new(out), rt.handle().clone());
                    // El eco `Event::Volume` del motor sincroniza el slider; no se guarda el 1.0 inicial.
                    if let Some(v) = crate::volume_store::load(&volume_file(&home)) {
                        engine.0.send(Command::SetVolume(v));
                    }
                    // Igual con aleatorio y repetir: los ecos `Shuffle`/`Repeat` sincronizan la barra.
                    if let Some(m) = crate::modes_store::load(&modes_file(&home)) {
                        engine.0.send(Command::SetShuffle(m.shuffle));
                        engine.0.send(Command::SetRepeat(m.repeat));
                    }
                    (Some(engine), None, None)
                }
            },
        };
        Ok(Services::from_parts(rt, api, library, cache, engine, cdm_error, audio_error, podcasts, podcasts_error, radio, radio_error))
    }
}

/// Pide el storefront (tope de 15 s) y lo guarda en `sf_file`; si Apple manda su idioma por
/// defecto, lo guarda en `lang_file` (si no lo manda, o no hay red, el anterior se conserva).
/// Sin red usa el storefront guardado de un arranque anterior. Bloqueante: no llamar desde el hilo de GTK.
pub fn fetch_storefront(
    rt: &tokio::runtime::Runtime,
    api: &AppleMusicClient,
    sf_file: &Path,
    lang_file: &Path,
) -> Result<String, BootstrapError> {
    // El `Sleep` del timeout necesita el reactor: se crea dentro del `async` (que corre ya en el
    // runtime), no como argumento de `block_on`, que se evaluaría antes de entrar al runtime.
    let fetched = rt.block_on(async { tokio::time::timeout(Duration::from_secs(15), api.storefront()).await });
    match fetched {
        Ok(Ok(sf)) => {
            if let Some(dir) = sf_file.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(sf_file, &sf.id);
            if let Some(tag) = &sf.language {
                crate::language_store::save_account_tag(lang_file, tag);
            }
            Ok(sf.id)
        }
        Ok(Err(ApiError::UserTokenInvalid)) => Err(BootstrapError::Auth),
        Ok(Err(e)) => saved_storefront(sf_file).ok_or(BootstrapError::Offline(e.to_string())),
        Err(_) => saved_storefront(sf_file).ok_or(BootstrapError::Offline("timed out".into())),
    }
}

fn saved_storefront(p: &Path) -> Option<String> {
    std::fs::read_to_string(p).ok().map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
}

/// Abre el almacén de podcasts. Si falla (p. ej. `UnknownSchema`) nunca se toca el fichero:
/// se devuelve un almacén en memoria y el motivo, para avisar al usuario.
pub fn open_podcast_store(path: &Path) -> (Arc<Store>, Option<String>) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    match Store::open(path) {
        Ok(s) => (Arc::new(s), None),
        Err(e) => {
            let msg = format!("could not open {}: {e}", path.display());
            eprintln!("aviso: {msg}; los podcasts no se guardarán en esta sesión");
            let mem = Store::open_in_memory().expect("SQLite en memoria");
            (Arc::new(mem), Some(msg))
        }
    }
}

/// Abre el almacén de radios con la misma política que `open_podcast_store`.
pub fn open_radio_store(path: &Path) -> (Arc<radio::store::Store>, Option<String>) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    match radio::store::Store::open(path) {
        Ok(s) => (Arc::new(s), None),
        Err(e) => {
            let msg = format!("could not open {}: {e}", path.display());
            eprintln!("aviso: {msg}; las radios no se guardarán en esta sesión");
            let mem = radio::store::Store::open_in_memory().expect("SQLite en memoria");
            (Arc::new(mem), Some(msg))
        }
    }
}

/// Cliente HTTP de podcasts: con timeouts de conexión (10 s) y de inactividad (30 s sin bytes; sin
/// límite total, para no cortar el modo flujo ni feeds grandes y lentos). Un servidor colgado no debe bloquear la lectura ni el
/// refresco) y redirecciones por defecto de reqwest (los rastreadores encadenan varias).
pub fn podcast_http_client() -> reqwest::Result<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (X11; Linux x86_64)")
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(Duration::from_secs(30))
        .build()
}
