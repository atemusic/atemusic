//! Requiere ATEMUSIC_MEDIA_USER_TOKEN y ATEMUSIC_TEST_ADAM_ID; ejecutar con --test-threads=1.
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use am_api::AppleMusicClient;
use am_auth::{UserSession, WebTokenProvider};
use apple_source::AppleSource;
use player::source::TrackSource;
use widevine::{choose_interface, locate_cdm, read_manifest, Cdm, CdmLibrary};

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore]
async fn live_prepare_and_first_segment() {
    let adam = std::env::var("ATEMUSIC_TEST_ADAM_ID").expect("ATEMUSIC_TEST_ADAM_ID");
    let http = reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (X11; Linux x86_64)")
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .build()
        .unwrap();
    let tokens = Arc::new(WebTokenProvider::new(http.clone()));
    let api = Arc::new(AppleMusicClient::new(http.clone(), tokens, UserSession::from_env().unwrap()));

    let home = PathBuf::from(std::env::var("HOME").unwrap());
    let path = locate_cdm(Path::new("/"), &home, std::env::var_os("ATEMUSIC_WIDEVINE_PATH").map(PathBuf::from)).unwrap();
    let iface = choose_interface(&read_manifest(&path).unwrap(), &[10]).unwrap();
    let lib = Arc::new(CdmLibrary::load(&path).unwrap());
    let dir = tempfile::tempdir().unwrap();
    let cdm = Arc::new(Cdm::new(lib, iface, dir.path()).unwrap());

    let src = AppleSource::new(api, cdm, http);
    let track = src.prepare(&adam).await.expect("prepare");
    println!("duración {:?}, {} segmentos", track.duration, track.segment_durations.len());
    let frames = src.segment(&track, 0).await.expect("segment 0");
    assert!(frames.len() > 10, "solo {} frames", frames.len());
    src.release(track).await;
}
