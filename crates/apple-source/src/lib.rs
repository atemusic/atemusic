//! `TrackSource` sobre Apple Music: am-api + CDM Widevine (varias sesiones, renovación de licencia).
pub mod loader;
pub mod renew;
pub mod session;

use std::sync::Arc;
use std::time::Duration;

use am_api::{ApiError, AppleMusicClient};
use player::fmp4::{parse_fragment_timed, parse_init, Scheme};
use player::hls::{self, MediaPlaylist};
use player::source::{PreparedTrack, SegmentData, SourceError, TrackId, TrackSource};
use widevine::{Cdm, EncryptedSample, EncryptionScheme};

use renew::{drm, spawn_renewal_thread, LicenseServer, SampleDecrypt};
use session::{KeyedSessions, Registry};

pub fn map_api_error(e: ApiError) -> SourceError {
    match e {
        ApiError::UserTokenInvalid | ApiError::ForeignHost(_) | ApiError::Auth(_) => SourceError::Auth(e.to_string()),
        ApiError::Http(_) | ApiError::RateLimited => SourceError::Network(e.to_string()),
        ApiError::FlavorUnavailable { .. } | ApiError::NotEditable | ApiError::NotSupported => SourceError::Unavailable(e.to_string()),
        ApiError::LicenseDenied(_) => SourceError::Drm(e.to_string()),
        ApiError::Parse(_) => SourceError::Format(e.to_string()),
    }
}

/// Estado por pista, guardado en `PreparedTrack::handle`.
struct AppleHandle {
    media: MediaPlaylist,
    sessions: KeyedSessions,
}

pub struct AppleSource {
    api: Arc<AppleMusicClient>,
    cdm: Arc<Cdm>,
    dec: Arc<dyn SampleDecrypt>,
    http: reqwest::Client,
    cert_set: tokio::sync::Mutex<bool>,
    registry: Registry,
}

impl AppleSource {
    /// Debe llamarse dentro de un runtime tokio para que las renovaciones del CDM
    /// (`CdmEvent::LicenseRenewal`) se atiendan en segundo plano.
    pub fn new(api: Arc<AppleMusicClient>, cdm: Arc<Cdm>, http: reqwest::Client) -> Self {
        let registry: Registry = Arc::default();
        let dec: Arc<dyn SampleDecrypt> = cdm.clone();
        if let (Ok(rt), Ok(rx)) = (tokio::runtime::Handle::try_current(), cdm.events()) {
            let server: Arc<dyn LicenseServer> = api.clone();
            spawn_renewal_thread(rx, rt, Arc::downgrade(&dec), server, registry.clone());
        }
        Self { api, cdm, dec, http, cert_set: tokio::sync::Mutex::new(false), registry }
    }

    async fn ensure_cert(&self, url: Option<&str>) -> Result<(), SourceError> {
        let mut set = self.cert_set.lock().await;
        if *set {
            return Ok(());
        }
        if let Some(u) = url {
            let (cert, _) = self.api.widevine_certificate(u).await.map_err(map_api_error)?;
            let cdm = self.cdm.clone();
            tokio::task::spawn_blocking(move || cdm.set_server_certificate(&cert))
                .await
                .map_err(|e| SourceError::Drm(e.to_string()))?
                .map_err(drm)?;
            *set = true;
        }
        Ok(())
    }
}

#[async_trait::async_trait]
impl TrackSource for AppleSource {
    async fn prepare(&self, id: &TrackId) -> Result<PreparedTrack, SourceError> {
        let info = self.api.web_playback(id).await.map_err(map_api_error)?;
        let media = loader::load_media_playlist(&self.http, &info.hls_url).await?;
        let init_bytes = loader::fetch(&self.http, &media.init).await?;
        let init = parse_init(&init_bytes).map_err(|e| SourceError::Format(e.to_string()))?;

        let sessions = KeyedSessions::from_playlist(id, &media, self.registry.clone());
        if init.scheme != Scheme::None {
            // La clave del primer segmento se abre ya, para que un fallo de licencia
            // salga en `prepare`; las demás se abren al vuelo en `segment`.
            if let Some(uri) = sessions.uri_for_segment(0) {
                self.ensure_cert(info.cert_url.as_deref()).await?;
                sessions.ensure(&self.dec, &*self.api, uri).await?;
            }
        }

        let segment_durations: Vec<Duration> =
            media.segments.iter().map(|s| Duration::from_secs_f64(s.duration)).collect();
        let duration = info
            .duration_ms
            .map(Duration::from_millis)
            .unwrap_or_else(|| hls::total_duration(&media));
        Ok(PreparedTrack {
            id: id.clone(),
            duration,
            init,
            segment_durations,
            live: false,
            handle: Box::new(AppleHandle { media, sessions }),
        })
    }

    async fn segment(&self, track: &PreparedTrack, index: usize) -> Result<Vec<Vec<u8>>, SourceError> {
        self.segment_timed(track, index).await.map(|s| s.frames)
    }

    async fn segment_timed(&self, track: &PreparedTrack, index: usize) -> Result<SegmentData, SourceError> {
        let h = track
            .handle
            .downcast_ref::<AppleHandle>()
            .ok_or_else(|| SourceError::Format("handle from another source".into()))?;
        let seg = h
            .media
            .segments
            .get(index)
            .ok_or_else(|| SourceError::Format(format!("segment {index} out of range")))?;
        let bytes = loader::fetch(&self.http, &seg.resource).await?;
        let init = &track.init;
        let fragment = parse_fragment_timed(&bytes, init).map_err(|e| SourceError::Format(e.to_string()))?;
        let (samples, start_time) = (fragment.samples, fragment.base_decode_time);
        let scheme = match init.scheme {
            Scheme::None => None,
            Scheme::Cenc => Some(EncryptionScheme::Cenc),
            Scheme::Cbcs => Some(EncryptionScheme::Cbcs),
        };
        let uri = h.sessions.uri_for_segment(index);
        let mut out = Vec::with_capacity(samples.len());
        for smp in samples {
            let Some(sch) = scheme else {
                out.push(smp.data);
                continue;
            };
            let uri = uri.ok_or_else(|| SourceError::Format("encrypted segment without EXT-X-KEY".into()))?;
            let kid = h
                .sessions
                .kid(uri)
                .or(init.default_kid)
                .ok_or_else(|| SourceError::Format("encrypted init without default_KID".into()))?;
            let iv = if smp.iv.is_empty() { init.constant_iv.clone().unwrap_or_default() } else { smp.iv.clone() };
            if iv.is_empty() {
                return Err(SourceError::Format("sample of an encrypted init without IV".into()));
            }
            let es = EncryptedSample {
                data: &smp.data,
                key_id: kid,
                iv: &iv,
                subsamples: &smp.subsamples,
                scheme: sch,
                pattern: init.pattern,
            };
            out.push(h.sessions.decrypt(&self.dec, &*self.api, uri, &es).await?);
        }
        Ok(SegmentData { frames: out, start_time, title: None })
    }

    async fn release(&self, track: PreparedTrack) {
        if let Some(h) = track.handle.downcast_ref::<AppleHandle>() {
            h.sessions.close_all(&self.dec).await;
        }
    }
}
