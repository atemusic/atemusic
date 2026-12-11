//! atemusic: aplicación de escritorio (GTK4 + libadwaita + Relm4).
//!
//! La lógica vive en `vm` (view-models puros, sin GTK) y en `runtime`/`shutdown`/`bridge`;
//! `views` solo pinta el estado y envía intenciones.
pub mod app;
pub mod artwork;
pub mod bridge;
pub mod build_info;
pub mod desktop_install;
pub mod language_store;
pub mod renderer_store;
pub mod listeners;
pub mod login;
pub mod measure;
pub mod mpris_meta;
pub mod runtime;
pub mod shutdown;
pub mod tr;
pub mod tray;
pub mod update;
pub mod user_error;
pub mod modes_store;
pub mod volume_store;
pub mod views;
pub mod vm;
