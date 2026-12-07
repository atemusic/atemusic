//! Cliente de Apple Music: webPlayback y licencia Widevine.

pub mod catalog;
pub mod client;
pub mod error;
pub mod home;
pub mod library;
pub mod license;
pub mod models;
pub mod playback;
pub mod profile;
pub mod recent;
pub mod stations;
pub mod tracks;

pub use client::{http_client, http_client_allowing, AppleMusicClient, Endpoints, Storefront};
pub use models::{Album, Artist, Artwork, LibraryAdd, LibraryPlaylist, Playlist, SearchResults, Song};
pub use error::{map_status, ApiError};
pub use license::{license_body, parse_license, LicenseRequest};
pub use tracks::Collection;
pub use playback::{parse_web_playback, PlaybackInfo};
pub use home::HomeSection;
pub use profile::UserProfile;
pub use recent::RecentItem;
pub use stations::Station;
