//! atemusic-spike: sesión, API de Apple Music, `play` (Fase 0) y `queue` interactivo (Fase 1).
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use am_api::{AppleMusicClient, LicenseRequest};
use am_auth::{UserSession, WebTokenProvider};
use player::decode::AacDecoder;
use player::fmp4::{parse_fragment, parse_init, Scheme};
use player::hls::{self, ByteRangeUri, Playlist};
use player::output::PipeWireOutput;
use player::sink::AudioSink;
use url::Url;
use widevine::{
    choose_interface, locate_cdm, read_manifest, Cdm, CdmLibrary, EncryptedSample,
    EncryptionScheme,
};

const PREFETCH: usize = 2;

mod commands;
mod interactive;
#[path = "../../app/src/measure.rs"]
mod measure;

use clap::{Parser, Subcommand};
use commands::Res;

use apple_source::AppleSource;
use player::engine::Engine;

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap_or_else(|e| {
            eprintln!("error: no se pudo crear el runtime: {e}");
            std::process::exit(1);
        })
}

#[derive(Parser)]
#[command(name = "atemusic-spike", about = "Pruebas de atemusic: sesión, API de Apple Music y reproducción")]
struct Cli {
    /// Usa un almacén en memoria (vacío) en lugar del keyring del escritorio.
    #[arg(long, global = true, hide = true)]
    no_keyring: bool,
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Reproduce una canción (Fase 0).
    Play {
        adam_id: String,
        #[arg(long)]
        dump_dir: Option<PathBuf>,
        #[arg(long)]
        diag: bool,
    },
    /// Cola interactiva con el motor.
    Queue {
        /// Ids de canción.
        ids: Vec<String>,
        /// Playlist (id o URL).
        #[arg(long)]
        playlist: Option<String>,
        /// Álbum (id o URL).
        #[arg(long)]
        album: Option<String>,
        /// Mide durante N segundos y escribe measure.csv.
        #[arg(long, value_name = "SEGUNDOS")]
        measure: Option<u64>,
        #[arg(long)]
        diag: bool,
        /// Solo red y salida, sin CDM ni sesión (mide el reposo).
        #[arg(long)]
        no_cdm: bool,
    },
    /// Inicia sesión: navegador del sistema o, con --paste, pegando el token.
    Login {
        /// Pega el valor de la cookie media-user-token en lugar de abrir el navegador.
        #[arg(long)]
        paste: bool,
    },
    /// Borra la sesión guardada en el keyring.
    Logout,
    /// Busca en el catálogo (5 resultados de cada tipo, con su id).
    Search {
        #[arg(required = true)]
        term: Vec<String>,
    },
    /// Lista tu biblioteca.
    Library {
        #[command(subcommand)]
        what: LibraryCmd,
    },
    /// Añade elementos del catálogo a tu biblioteca.
    #[command(group(clap::ArgGroup::new("what").required(true).multiple(true).args(["playlist", "album", "song"])))]
    Add {
        #[arg(long)]
        playlist: Vec<String>,
        #[arg(long)]
        album: Vec<String>,
        #[arg(long)]
        song: Vec<String>,
    },
    /// Pruebas de endpoints de la Home (T8).
    Home {
        #[command(subcommand)]
        what: HomeCmd,
    },
    /// Pruebas de endpoints del perfil de usuario (nombre y avatar).
    Profile {
        #[command(subcommand)]
        what: ProfileCmd,
    },
    /// Prueba los endpoints de recientes (T4): `recent added|played`.
    Recent {
        #[command(subcommand)]
        what: RecentCmd,
    },
    /// Crea playlists o añade canciones a ellas.
    Playlist {
        #[command(subcommand)]
        what: PlaylistCmd,
    },
}

#[derive(Subcommand)]
enum RecentCmd {
    /// Recién añadido a la biblioteca.
    Added,
    /// Reproducido recientemente.
    Played,
}

#[derive(Subcommand)]
enum LibraryCmd {
    Playlists,
    Albums,
    Songs,
}

#[derive(Subcommand)]
enum HomeCmd {
    /// Llama a las URLs candidatas de la Home y resume las respuestas.
    Probe,
    /// Recomendaciones personales: `attributes` y `contents` de cada una (verifica el título).
    Recs,
}

#[derive(Subcommand)]
enum ProfileCmd {
    /// Llama a los endpoints candidatos de perfil y resume las respuestas (sin tokens).
    Probe,
}

#[derive(Subcommand)]
enum PlaylistCmd {
    /// Crea una playlist, opcionalmente con canciones.
    Create { name: String, song_ids: Vec<String> },
    /// Añade canciones a una playlist de la biblioteca.
    Add {
        playlist_id: String,
        #[arg(required = true)]
        song_ids: Vec<String>,
    },
    /// Borra una playlist propia (`p.…`). NO se puede deshacer; pide confirmación.
    Delete { playlist_id: String },
}

fn main() {
    let cli = Cli::parse();
    let store = commands::make_store(cli.no_keyring);
    match cli.command {
        Cmd::Play { adam_id, dump_dir, diag } => {
            let session = commands::require_session(store.as_ref());
            main_play(session, &adam_id, dump_dir, diag);
        }
        Cmd::Queue { ids, playlist, album, measure, diag, no_cdm } => {
            main_queue(store.as_ref(), ids, playlist, album, measure, diag, no_cdm)
        }
        Cmd::Login { paste } => finish(commands::login::login(store.as_ref(), paste)),
        Cmd::Logout => finish(commands::login::logout(store.as_ref())),
        Cmd::Search { term } => {
            let term = term.join(" ");
            with_api(store.as_ref(), |api| async move { commands::browse::search(&api, &term).await })
        }
        Cmd::Library { what } => with_api(store.as_ref(), |api| async move {
            match what {
                LibraryCmd::Playlists => commands::browse::library_playlists(&api).await,
                LibraryCmd::Albums => commands::browse::library_albums(&api).await,
                LibraryCmd::Songs => commands::browse::library_songs(&api).await,
            }
        }),
        Cmd::Add { playlist, album, song } => with_api(store.as_ref(), |api| async move {
            commands::browse::add(&api, am_api::LibraryAdd { songs: song, albums: album, playlists: playlist }).await
        }),
        Cmd::Home { what } => with_api(store.as_ref(), |api| async move {
            match what {
                HomeCmd::Probe => commands::home_probe::probe(&api).await,
                HomeCmd::Recs => commands::home_probe::recs(&api).await,
            }
        }),
        Cmd::Profile { what } => with_api(store.as_ref(), |api| async move {
            match what {
                ProfileCmd::Probe => commands::profile_probe::probe(&api).await,
            }
        }),
        Cmd::Recent { what } => with_api(store.as_ref(), |api| async move {
            commands::recent::run(&api, matches!(what, RecentCmd::Added)).await
        }),
        Cmd::Playlist { what } => with_api(store.as_ref(), |api| async move {
            match what {
                PlaylistCmd::Create { name, song_ids } => commands::browse::playlist_create(&api, &name, &song_ids).await,
                PlaylistCmd::Add { playlist_id, song_ids } => {
                    commands::browse::playlist_add(&api, &playlist_id, &song_ids).await
                }
                PlaylistCmd::Delete { playlist_id } => commands::browse::playlist_delete(&api, &playlist_id).await,
            }
        }),
    }
}

fn finish(r: Res<()>) {
    if let Err(e) = r {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

/// Exige sesión (código 2 si falta), crea el cliente y ejecuta el comando.
fn with_api<F, Fut>(store: &dyn am_auth::UserTokenStore, f: F)
where
    F: FnOnce(AppleMusicClient) -> Fut,
    Fut: std::future::Future<Output = Res<()>>,
{
    let session = commands::require_session(store);
    finish(commands::build_client(session).and_then(|api| runtime().block_on(f(api))));
}

fn main_play(session: UserSession, adam_id: &str, dump_dir: Option<PathBuf>, diag: bool) {
    let rt = runtime();
    if let Err(e) = rt.block_on(run(session, adam_id, dump_dir.as_deref(), diag)) {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

fn main_queue(
    store: &dyn am_auth::UserTokenStore,
    ids: Vec<String>,
    playlist: Option<String>,
    album: Option<String>,
    measure: Option<u64>,
    diag: bool,
    no_cdm: bool,
) {
    let parse = |r: &str, album: bool| {
        am_api::tracks::parse_collection_ref(r, album).unwrap_or_else(|| {
            eprintln!("id o URL de {} no válido", if album { "álbum" } else { "playlist" });
            std::process::exit(2);
        })
    };
    let collection = match (playlist, album) {
        (Some(_), Some(_)) => {
            eprintln!("usa --playlist o --album, no ambos");
            std::process::exit(2);
        }
        (Some(p), None) => Some(am_api::Collection::Playlist(parse(&p, false))),
        (None, Some(a)) => Some(am_api::Collection::Album(parse(&a, true))),
        (None, None) => None,
    };
    if no_cdm && (!ids.is_empty() || collection.is_some()) {
        eprintln!("--no-cdm solo sirve sin ids (mide el reposo sin CDM)");
        std::process::exit(2);
    }
    let session = if no_cdm { None } else { Some(commands::require_session(store)) };
    let rt = runtime();
    let setup = rt.block_on(setup_engine(session, diag, collection));
    let (handle, events, listed, lib_parts) = match setup {
        Ok(x) => x,
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(1);
        }
    };
    let csv = measure.map(|_| PathBuf::from("measure.csv"));
    let mut ids = ids;
    ids.extend(listed);
    let rt_handle = rt.handle().clone();
    let (mpris, library) = rt.block_on(start_mpris(handle.clone(), lib_parts));
    let mut on_event = |ev: &player::engine::Event| {
        if let Some(m) = &mpris {
            m.on_event(ev);
        }
        if let (player::engine::Event::TrackChanged { id, .. }, Some(m), Some(lib)) = (ev, &mpris, &library) {
            let (m, lib, id) = (Arc::clone(m), lib.clone(), id.clone());
            rt_handle.spawn(async move {
                let _ = lib.track_meta(&id).await;
                m.refresh_metadata();
            });
        }
    };
    if let Err(e) = interactive::run(handle, events, ids, measure, csv.as_deref(), &mut on_event) {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

/// Arranca MPRIS (con metadatos de `library` si hay sesión). Si falla, avisa y sigue sin él.
async fn start_mpris(
    handle: player::engine::EngineHandle,
    lib_parts: Option<(Arc<AppleMusicClient>, String)>,
) -> (Option<Arc<mpris::MprisServer>>, Option<library::Library>) {
    let rt = tokio::runtime::Handle::current();
    let library = lib_parts.and_then(|(api, sf)| match cache::Cache::open_default() {
        Ok(c) => {
            let cache = Arc::new(c);
            let lib = library::Library::new(api, Arc::clone(&cache), sf, rt.clone());
            Some((lib, cache))
        }
        Err(e) => {
            println!("aviso: caché no disponible ({e}); MPRIS sin metadatos");
            None
        }
    });
    let meta: Arc<dyn mpris::MetadataSource> = match &library {
        Some((lib, cache)) => Arc::new(mpris::library_meta::LibraryMeta::new(lib.clone(), cache.clone(), rt)),
        None => Arc::new(mpris::IdOnly),
    };
    match mpris::MprisServer::start(handle, meta).await {
        Ok(s) => {
            println!("MPRIS: {}", s.bus_name());
            (Some(Arc::new(s)), library.map(|(lib, _)| lib))
        }
        Err(e) => {
            println!("aviso: MPRIS desactivado ({e})");
            (None, None)
        }
    }
}

fn build_http() -> Res<reqwest::Client> {
    Ok(am_api::http_client())
}

/// El CDM solo admite una inicialización por proceso: este es el único `Cdm`.
fn load_cdm() -> Res<Arc<Cdm>> {
    let home = PathBuf::from(std::env::var("HOME")?);
    let path = locate_cdm(Path::new("/"), &home, std::env::var_os("ATEMUSIC_WIDEVINE_PATH").map(PathBuf::from))?;
    let manifest = read_manifest(&path)?;
    let iface = choose_interface(&manifest, &[10]).ok_or("el CDM no ofrece una interfaz soportada (10)")?;
    println!("CDM {} (interfaz {iface})", manifest.version);
    let lib = Arc::new(CdmLibrary::load(&path)?);
    Ok(Arc::new(Cdm::new(lib, iface, &home.join(".local/share/atemusic/widevine"))?))
}

struct NoSource;

#[async_trait::async_trait]
impl player::source::TrackSource for NoSource {
    async fn prepare(
        &self,
        _id: &player::source::TrackId,
    ) -> Result<player::source::PreparedTrack, player::source::SourceError> {
        Err(player::source::SourceError::Unavailable("sin fuente (--no-cdm)".into()))
    }
    async fn segment(
        &self,
        _t: &player::source::PreparedTrack,
        _i: usize,
    ) -> Result<Vec<Vec<u8>>, player::source::SourceError> {
        Err(player::source::SourceError::Unavailable("sin fuente (--no-cdm)".into()))
    }
    async fn release(&self, _t: player::source::PreparedTrack) {}
}

async fn setup_engine(
    session: Option<UserSession>,
    diag: bool,
    collection: Option<am_api::Collection>,
) -> Res<(
    player::engine::EngineHandle,
    std::sync::mpsc::Receiver<player::engine::Event>,
    Vec<String>,
    Option<(Arc<AppleMusicClient>, String)>,
)> {
    let mut listed = Vec::new();
    let mut lib_parts = None;
    let http = build_http()?;
    let out = PipeWireOutput::open(44100, 2)?;
    let source: Arc<dyn player::source::TrackSource> = if let Some(session) = session {
        let tokens = Arc::new(WebTokenProvider::new(http.clone()));
        let api = Arc::new(AppleMusicClient::new(http.clone(), tokens, session));
        match api.storefront().await.map(|s| s.id) {
            Ok(sf) => {
                println!("token de usuario válido (storefront {sf})");
                lib_parts = Some((api.clone(), sf.clone()));
                if let Some(c) = &collection {
                    listed = api.collection_track_ids(&sf, c).await?;
                    println!("{} canciones en la lista", listed.len());
                }
            }
            Err(e) => {
                println!("comprobación /v1/me/storefront falló: {e}");
                if collection.is_some() {
                    return Err("no se puede leer la playlist sin storefront".into());
                }
            }
        }
        if diag {
            match api.probe_storefront().await {
                Ok(st) => println!("[diag] /v1/me/storefront: HTTP {st}"),
                Err(e) => println!("[diag] sonda falló: {e}"),
            }
        }
        let cdm = load_cdm()?;
        Arc::new(AppleSource::new(api, cdm, http))
    } else {
        println!("modo --no-cdm: solo red y salida");
        Arc::new(NoSource)
    };
    println!("teclas: espacio pausa · n/p siguiente/anterior · ←/→ ±10 s · +/- volumen · q salir");
    let (h, rx) = Engine::spawn(source, Box::new(out), tokio::runtime::Handle::current());
    Ok((h, rx, listed, lib_parts))
}

fn dump(dir: Option<&Path>, name: &str, bytes: &[u8]) {
    if let Some(d) = dir {
        let _ = std::fs::create_dir_all(d);
        if let Err(e) = std::fs::write(d.join(name), bytes) {
            eprintln!("aviso: no se pudo escribir {name}: {e}");
        }
    }
}

async fn fetch(http: &reqwest::Client, r: &ByteRangeUri) -> Res<Vec<u8>> {
    let mut rb = http.get(r.uri.clone());
    if let Some(range) = &r.range {
        rb = rb.header("Range", format!("bytes={}-{}", range.start, range.end.saturating_sub(1)));
    }
    let resp = rb.send().await.map_err(|e| e.without_url())?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("HTTP {status} al descargar un recurso HLS").into());
    }
    Ok(resp.bytes().await.map_err(|e| e.without_url())?.to_vec())
}

async fn run(session: UserSession, adam_id: &str, dump_dir: Option<&Path>, diag: bool) -> Res<()> {
    let http = reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (X11; Linux x86_64)")
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .build()?;

    println!("[1/9] token de desarrollador y sesión de usuario");
    let tokens = Arc::new(WebTokenProvider::new(http.clone()));
    let api = AppleMusicClient::new(http.clone(), tokens, session);

    let storefront = match api.storefront().await.map(|s| s.id) {
        Ok(sf) => {
            println!("      token de usuario válido para /v1/me/storefront (storefront {sf})");
            Some(sf)
        }
        Err(e) => {
            println!("      comprobación /v1/me/storefront falló: {e}");
            None
        }
    };
    if diag {
        if let Some(sf) = &storefront {
            match api.probe_catalog_dev_only(sf, adam_id).await {
                Ok(st) => println!("      [diag] catálogo solo con token dev: HTTP {st}"),
                Err(e) => println!("      [diag] sonda dev falló: {e}"),
            }
        }
        match api.probe_storefront().await {
            Ok(st) => println!("      [diag] /v1/me/storefront: HTTP {st}"),
            Err(e) => println!("      [diag] sonda falló: {e}"),
        }
    }
    println!("[2/9] webPlayback de {adam_id}");
    let raw = api.web_playback_raw(adam_id).await?;
    dump(dump_dir, "webplayback.json", raw.as_bytes());
    let info = am_api::parse_web_playback(&raw)?;
    println!("      cert_url: {}, duración: {:?} ms", info.cert_url.is_some(), info.duration_ms);

    println!("[3/9] playlist HLS");
    let url = Url::parse(&info.hls_url)?;
    let text = String::from_utf8(fetch(&http, &ByteRangeUri { uri: url.clone(), range: None }).await?)?;
    dump(dump_dir, "master.m3u8", text.as_bytes());
    let media = match hls::parse(&text, &url)? {
        Playlist::Media(m) => m,
        Playlist::Master(vs) => {
            let v = vs
                .iter()
                .filter(|v| v.codecs.as_deref().is_some_and(|c| c.contains("mp4a.40.2")))
                .max_by_key(|v| v.bandwidth)
                .ok_or("ninguna variante con mp4a.40.2")?;
            println!("      variante: {} bps, codecs {:?}", v.bandwidth, v.codecs);
            let t = String::from_utf8(fetch(&http, &ByteRangeUri { uri: v.uri.clone(), range: None }).await?)?;
            dump(dump_dir, "media.m3u8", t.as_bytes());
            match hls::parse(&t, &v.uri)? {
                Playlist::Media(m) => m,
                Playlist::Master(_) => return Err("la variante es otra master playlist".into()),
            }
        }
    };
    println!("      {} segmentos", media.segments.len());
    let key = media.key.clone().ok_or("la media playlist no tiene EXT-X-KEY")?;
    println!("      key method={} keyformat={:?}", key.method, key.keyformat);

    println!("[4/9] CDM Widevine");
    let init_data = hls::widevine_init_data(&key).ok_or("EXT-X-KEY sin datos de init Widevine")?;
    let home = PathBuf::from(std::env::var("HOME")?);
    let path = locate_cdm(Path::new("/"), &home, std::env::var_os("ATEMUSIC_WIDEVINE_PATH").map(PathBuf::from))?;
    let manifest = read_manifest(&path)?;
    let iface = choose_interface(&manifest, &[10]).ok_or("el CDM no ofrece una interfaz soportada (10)")?;
    println!("      CDM {} (interfaz {iface})", manifest.version);
    let lib = Arc::new(CdmLibrary::load(&path)?);
    let cdm = Cdm::new(lib, iface, &home.join(".local/share/atemusic/widevine"))?;

    println!("[5/9] service certificate");
    match &info.cert_url {
        Some(u) => {
            let (cert, raw) = api.widevine_certificate(u).await?;
            dump(dump_dir, "widevine-cert.raw", &raw);
            println!("      {} bytes (respuesta de {} bytes)", cert.len(), raw.len());
            cdm.set_server_certificate(&cert)?;
        }
        None => println!("      (no hay cert_url)"),
    }

    println!("[6/9] sesión y licencia");
    let (sid, challenge) = cdm.create_session(&init_data)?;
    println!("      reto de {} bytes", challenge.len());
    let license = api
        .acquire_license(&LicenseRequest { challenge, key_uri: key.uri.clone(), adam_id: adam_id.to_string() })
        .await?;
    println!("      licencia de {} bytes", license.len());
    cdm.update_session(&sid, &license)?;

    println!("[7/9] segmento de inicialización");
    let init_bytes = fetch(&http, &media.init).await?;
    dump(dump_dir, "init.mp4", &init_bytes);
    let init = parse_init(&init_bytes)?;
    println!(
        "      esquema {:?}, {} Hz, {} canales, kid presente: {}, patrón {:?}",
        init.scheme, init.sample_rate, init.channels, init.default_kid.is_some(), init.pattern
    );
    let scheme = match init.scheme {
        Scheme::None => None,
        Scheme::Cenc => Some(EncryptionScheme::Cenc),
        Scheme::Cbcs => Some(EncryptionScheme::Cbcs),
    };
    let mut decoder = AacDecoder::new(&init.audio_specific_config)?;
    let mut out = PipeWireOutput::open(decoder.sample_rate(), decoder.channels())?;

    println!("[8/9] reproduciendo");
    let mut pending: VecDeque<tokio::task::JoinHandle<Result<Vec<u8>, String>>> = VecDeque::new();
    let mut segs = media.segments.iter().enumerate();
    let total = media.segments.len();
    let spawn = |r: ByteRangeUri, http: reqwest::Client| {
        tokio::spawn(async move { fetch(&http, &r).await.map_err(|e| e.to_string()) })
    };
    for _ in 0..PREFETCH {
        if let Some((_, s)) = segs.next() {
            pending.push_back(spawn(s.resource.clone(), http.clone()));
        }
    }
    let mut n = 0usize;
    while let Some(h) = pending.pop_front() {
        if let Some((_, s)) = segs.next() {
            pending.push_back(spawn(s.resource.clone(), http.clone()));
        }
        let bytes = h.await??;
        if n == 0 {
            dump(dump_dir, "segment0.m4s", &bytes);
        }
        n += 1;
        let samples = parse_fragment(&bytes, &init)?;
        for smp in samples {
            let raw = match scheme {
                None => smp.data.clone(),
                Some(sch) => {
                    let kid = init.default_kid.ok_or("init cifrado sin default_KID")?;
                    let iv = if smp.iv.is_empty() { init.constant_iv.clone().unwrap_or_default() } else { smp.iv.clone() };
                    if iv.is_empty() {
                        return Err("muestra de un init cifrado sin IV".into());
                    }
                    let es = EncryptedSample {
                        data: &smp.data,
                        key_id: kid,
                        iv: &iv,
                        subsamples: &smp.subsamples,
                        scheme: sch,
                        pattern: init.pattern,
                    };
                    tokio::task::block_in_place(|| cdm.decrypt(&es))?
                }
            };
            let pcm = decoder.decode(&raw)?;
            tokio::task::block_in_place(|| out.write(&pcm))?;
        }
        if n.is_multiple_of(10) || n == total {
            println!("      segmento {n}/{total}");
        }
    }

    println!("[9/9] drenando");
    tokio::task::block_in_place(|| out.drain());
    println!("fin");
    Ok(())
}
