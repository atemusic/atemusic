//! Podcasts: modelo, parseo de feeds, almacén SQLite, reglas de escucha, búsqueda y refresco.
pub mod feed;
pub mod model;
pub mod rules;
pub mod search;
pub mod service;
pub mod store;

pub use search::{parse_search, SearchHit};
pub use service::{NetError, Podcasts};
