//! Radios online: modelo de emisora y su almacén SQLite (`radios.db`).
pub mod model;
pub mod search;
pub mod service;
pub mod store;

pub use model::{Station, StationSource};
pub use search::parse_search;
pub use service::{Radio, RadioError};
pub use store::{Store, StoreError};
