//! View-model del selector «Añadir a playlist…».
use am_api::{ApiError, LibraryPlaylist};

use super::library::ListVm;
use crate::tr::{tr, tr_args, Arg};

/// Petición que la vista ejecuta contra `Library`.
#[derive(Debug, Clone, PartialEq)]
pub enum PickerRequest {
    /// `create_playlist(name, description, ids)`.
    Create { name: String, description: Option<String>, ids: Vec<String> },
    /// `add_tracks_to_playlist(id, ids)`.
    Add { playlist_id: String, name: String, ids: Vec<String> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickerError {
    EmptyName,
    NothingToAdd,
    NotEditable,
}

impl std::fmt::Display for PickerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&match self {
            PickerError::EmptyName => tr("picker-empty-name"),
            PickerError::NothingToAdd => tr("picker-nothing-to-add"),
            PickerError::NotEditable => tr("picker-not-editable"),
        })
    }
}

pub struct PickerVm {
    pub playlists: ListVm<LibraryPlaylist>,
    /// Ids de canción a añadir (catálogo).
    pub ids: Vec<String>,
}

impl PickerVm {
    pub fn new(ids: Vec<String>, cached: Option<Vec<LibraryPlaylist>>) -> Self {
        PickerVm { playlists: ListVm::from_query(cached), ids }
    }

    /// Solo las playlists editables (`can_edit`).
    pub fn editable(&self) -> Vec<LibraryPlaylist> {
        self.playlists.items().map(|v| v.iter().filter(|p| p.can_edit).cloned().collect()).unwrap_or_default()
    }

    /// Elige una playlist existente.
    pub fn choose(&self, playlist_id: &str) -> Result<PickerRequest, PickerError> {
        if self.ids.is_empty() {
            return Err(PickerError::NothingToAdd);
        }
        let p = self
            .playlists
            .items()
            .and_then(|v| v.iter().find(|p| p.id == playlist_id))
            .filter(|p| p.can_edit)
            .ok_or(PickerError::NotEditable)?;
        Ok(PickerRequest::Add { playlist_id: p.id.clone(), name: p.name.clone(), ids: self.ids.clone() })
    }

    /// «Nueva playlist…»: se crea ya con las canciones elegidas.
    pub fn create(&self, name: &str, description: &str) -> Result<PickerRequest, PickerError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(PickerError::EmptyName);
        }
        let d = description.trim();
        Ok(PickerRequest::Create {
            name: name.to_owned(),
            description: (!d.is_empty()).then(|| d.to_owned()),
            ids: self.ids.clone(),
        })
    }
}

/// Texto del toast con el resultado de una petición.
pub fn outcome_message(req: &PickerRequest, result: &Result<(), ApiError>) -> String {
    match (req, result) {
        (_, Err(ApiError::NotEditable)) => tr("picker-not-editable"),
        (_, Err(ApiError::UserTokenInvalid)) => tr("error-session-expired"),
        (_, Err(e)) => tr_args("picker-failed", &[("detail", Arg::Str(&crate::user_error::api(e)))]),
        (PickerRequest::Create { name, .. }, Ok(())) => tr_args("picker-created", &[("name", Arg::Str(name))]),
        (PickerRequest::Add { name, ids, .. }, Ok(())) => {
            tr_args("picker-added", &[("count", Arg::Num(ids.len() as i64)), ("name", Arg::Str(name))])
        }
    }
}
