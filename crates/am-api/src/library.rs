//! Biblioteca del usuario y edición de playlists propias.
use serde_json::{json, Value};

use crate::client::AppleMusicClient;
use crate::error::ApiError;
use crate::models::*;

fn song_refs(ids: &[String]) -> Vec<Value> {
    ids.iter().map(|id| json!({"id": id, "type": "songs"})).collect()
}

impl AppleMusicClient {
    pub async fn library_playlists(&self) -> Result<Vec<LibraryPlaylist>, ApiError> {
        self.paginate("/me/library/playlists?limit=100", |p| data_items(Some(p), parse_library_playlist)).await
    }

    pub async fn library_albums(&self) -> Result<Vec<Album>, ApiError> {
        self.paginate("/me/library/albums?limit=100", |p| data_items(Some(p), parse_album)).await
    }

    pub async fn library_songs(&self) -> Result<Vec<Song>, ApiError> {
        self.paginate("/me/library/songs?limit=100", |p| data_items(Some(p), parse_song)).await
    }

    /// Álbum de la biblioteca (`l.…`) con sus pistas, siguiendo la paginación de `tracks`.
    pub async fn library_album(&self, id: &str) -> Result<(Album, Vec<Song>), ApiError> {
        let mut url = self.api_url("/me/library/albums")?;
        url.path_segments_mut().map_err(|_| ApiError::Parse("invalid base URL".into()))?.push(id);
        url.query_pairs_mut().append_pair("include", "tracks");
        let (doc, node) = self.detail_url(url.as_str(), "tracks").await?;
        let songs = self.collect(node, parse_song).await?;
        Ok((parse_album(&doc), songs))
    }

    pub async fn library_playlist_tracks(&self, id: &str) -> Result<Vec<Song>, ApiError> {
        let mut url = self.api_url("/me/library/playlists")?;
        url.path_segments_mut()
            .map_err(|_| ApiError::Parse("invalid base URL".into()))?
            .extend([id, "tracks"]);
        url.query_pairs_mut().append_pair("limit", "100");
        self.paginate_url(url.to_string(), |p| data_items(Some(p), parse_song)).await
    }

    /// `POST /me/library?ids[songs]=…`. Los tipos vacíos se omiten; si todo está vacío, no hay petición.
    pub async fn add_to_library(&self, add: &LibraryAdd) -> Result<(), ApiError> {
        let groups = [("songs", &add.songs), ("albums", &add.albums), ("playlists", &add.playlists)];
        if groups.iter().all(|(_, v)| v.is_empty()) {
            return Ok(());
        }
        let mut url = self.api_url("/me/library")?;
        {
            let mut q = url.query_pairs_mut();
            for (kind, ids) in groups.iter().filter(|(_, v)| !v.is_empty()) {
                q.append_pair(&format!("ids[{kind}]"), &ids.join(","));
            }
        }
        self.post_json(url.as_str(), &Value::Null).await?;
        Ok(())
    }

    pub async fn create_playlist(
        &self,
        name: &str,
        description: Option<&str>,
        song_ids: &[String],
    ) -> Result<LibraryPlaylist, ApiError> {
        let mut attrs = json!({"name": name});
        if let Some(d) = description {
            attrs["description"] = json!(d);
        }
        let body = json!({
            "attributes": attrs,
            "relationships": {"tracks": {"data": song_refs(song_ids)}},
        });
        let url = self.api_url("/me/library/playlists")?;
        let resp = self.post_json(url.as_str(), &body).await?;
        resp.pointer("/data/0")
            .map(parse_library_playlist)
            .ok_or_else(|| ApiError::Parse("missing data[0]".into()))
    }

    /// Un 403 aquí significa que la playlist no es editable.
    pub async fn add_tracks_to_playlist(&self, playlist_id: &str, song_ids: &[String]) -> Result<(), ApiError> {
        let mut url = self.api_url("/me/library/playlists")?;
        url.path_segments_mut()
            .map_err(|_| ApiError::Parse("invalid base URL".into()))?
            .extend([playlist_id, "tracks"]);
        let body = json!({"data": song_refs(song_ids)});
        self.post_json_with(url.as_str(), &body, ApiError::NotEditable).await?;
        Ok(())
    }

    /// `DELETE amp-api/v1/me/library/playlists/{id}`: endpoint interno de la web, no documentado.
    /// 200/204 son éxito; 403/405 dan `NotSupported`.
    pub async fn delete_library_playlist(&self, id: &str) -> Result<(), ApiError> {
        let mut url = reqwest::Url::parse("http://x/")
            .map_err(|e| ApiError::Parse(e.to_string()))?;
        url.path_segments_mut().map_err(|_| ApiError::Parse("URL".into()))?.push(id);
        self.delete_amp(&format!("/me/library/playlists{}", url.path())).await
    }
}
