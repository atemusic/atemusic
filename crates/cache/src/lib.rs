mod artwork;
mod schema;

pub use artwork::ArtworkStore;


use serde::{de::DeserializeOwned, Serialize};
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use std::time::Duration;

#[derive(Debug, thiserror::Error)]
pub enum CacheError {
    #[error("sqlite: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Cached<T> {
    pub value: T,
    pub updated_at: i64,
}

impl<T> Cached<T> {
    pub fn is_fresh(&self, ttl: Duration, now: i64) -> bool {
        now - self.updated_at <= ttl.as_secs() as i64
    }
}

const DEFAULT_ARTWORK_LIMIT: u64 = 200 * 1024 * 1024;
const DB_FILE: &str = "cache.sqlite3";

pub(crate) fn now_micros() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_micros() as i64).unwrap_or(0)
}

pub fn now_secs() -> i64 {
    now_micros() / 1_000_000
}

pub struct Cache {
    conn: Arc<Mutex<Connection>>,
    artwork: ArtworkStore,
}

/// Errores que indican que el fichero no es una base utilizable (y no un problema
/// transitorio o de permisos): solo entonces se recrea la caché.
fn is_corruption(e: &rusqlite::Error) -> bool {
    matches!(
        e,
        rusqlite::Error::SqliteFailure(f, _)
            if matches!(f.code, rusqlite::ErrorCode::NotADatabase | rusqlite::ErrorCode::DatabaseCorrupt)
    )
}

const BUSY_TIMEOUT: Duration = Duration::from_secs(2);

fn try_open(path: &Path) -> rusqlite::Result<Option<Connection>> {
    let conn = Connection::open(path)?;
    conn.busy_timeout(BUSY_TIMEOUT)?;
    Ok(match schema::init(&conn)? {
        schema::Opened::Ready => Some(conn),
        schema::Opened::Mismatch => None,
    })
}

fn open_conn(dir: &Path) -> Result<Connection, CacheError> {
    let path = dir.join(DB_FILE);
    match try_open(&path) {
        Ok(Some(conn)) => return Ok(conn),
        Ok(None) => {} // otro esquema
        Err(e) if is_corruption(&e) => {}
        Err(e) => return Err(e.into()), // permisos, bloqueo, disco...: no se borra nada
    }
    // Corrupta o de otro esquema: es una caché, se recrea.
    for suffix in ["", "-wal", "-shm", "-journal"] {
        let _ = std::fs::remove_file(dir.join(format!("{DB_FILE}{suffix}")));
    }
    let _ = std::fs::remove_dir_all(dir.join("artwork"));
    try_open(&path)?.ok_or_else(|| rusqlite::Error::InvalidQuery.into())
}

/// Operaciones de escritura dentro de una transacción (ver [`Cache::transaction`]).
pub struct Tx<'a> {
    tx: &'a rusqlite::Transaction<'a>,
}

impl Tx<'_> {
    pub fn put_entity<T: Serialize>(&self, kind: &str, id: &str, v: &T) -> Result<(), CacheError> {
        let json = serde_json::to_string(v)?;
        self.tx
            .prepare_cached("INSERT OR REPLACE INTO entities(kind, id, json, updated_at) VALUES(?1, ?2, ?3, ?4)")?
            .execute(params![kind, id, json, now_secs()])?;
        Ok(())
    }

    pub fn put_list(&self, key: &str, ids: &[String]) -> Result<(), CacheError> {
        let json = serde_json::to_string(ids)?;
        self.tx
            .prepare_cached("INSERT OR REPLACE INTO lists(key, ids, updated_at) VALUES(?1, ?2, ?3)")?
            .execute(params![key, json, now_secs()])?;
        Ok(())
    }
}

/// Máximo de variables por consulta `IN (...)`.
const IN_CHUNK: usize = 500;

impl Cache {
    pub fn open(dir: &Path) -> Result<Cache, CacheError> {
        Self::open_with_artwork_limit(dir, DEFAULT_ARTWORK_LIMIT)
    }

    pub fn open_with_artwork_limit(dir: &Path, limit: u64) -> Result<Cache, CacheError> {
        std::fs::create_dir_all(dir)?;
        let conn = Arc::new(Mutex::new(open_conn(dir)?));
        let artwork = ArtworkStore { dir: dir.join("artwork"), conn: conn.clone(), limit };
        artwork.prune_orphans();
        Ok(Cache { conn, artwork })
    }

    /// `$XDG_CACHE_HOME/atemusic` o `~/.cache/atemusic`.
    pub fn open_default() -> Result<Cache, CacheError> {
        let base = std::env::var_os("XDG_CACHE_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
            .ok_or_else(|| std::io::Error::other("neither XDG_CACHE_HOME nor HOME is set"))?;
        Self::open(&base.join("atemusic"))
    }

    pub fn put_entity<T: Serialize>(&self, kind: &str, id: &str, v: &T) -> Result<(), CacheError> {
        let json = serde_json::to_string(v)?;
        self.conn.lock().expect("mutex envenenado").execute(
            "INSERT OR REPLACE INTO entities(kind, id, json, updated_at) VALUES(?1, ?2, ?3, ?4)",
            params![kind, id, json, now_secs()],
        )?;
        Ok(())
    }

    /// Ejecuta `f` en una única transacción (un solo fsync, no uno por fila).
    /// Si `f` falla, se deshace todo. Bloquea el hilo: llamar desde `spawn_blocking`.
    pub fn transaction<R>(&self, f: impl FnOnce(&Tx<'_>) -> Result<R, CacheError>) -> Result<R, CacheError> {
        let mut conn = self.conn.lock().expect("mutex envenenado");
        let tx = conn.transaction()?;
        let r = f(&Tx { tx: &tx })?;
        tx.commit()?;
        Ok(r)
    }

    /// Guarda muchas entidades de un mismo `kind` en una sola transacción.
    pub fn put_entities_batch<'a, T: Serialize + 'a>(
        &self,
        kind: &str,
        items: impl IntoIterator<Item = (&'a str, &'a T)>,
    ) -> Result<(), CacheError> {
        self.transaction(|tx| {
            for (id, v) in items {
                tx.put_entity(kind, id, v)?;
            }
            Ok(())
        })
    }

    /// Lee varias entidades con consultas `IN` (por lotes). El resultado va alineado con `ids`.
    pub fn get_entities<T: DeserializeOwned>(
        &self,
        kind: &str,
        ids: &[String],
    ) -> Result<Vec<Option<Cached<T>>>, CacheError> {
        let mut rows: HashMap<String, (String, i64)> = HashMap::with_capacity(ids.len());
        {
            let conn = self.conn.lock().expect("mutex envenenado");
            for chunk in ids.chunks(IN_CHUNK) {
                let marks = vec!["?"; chunk.len()].join(",");
                let sql = format!("SELECT id, json, updated_at FROM entities WHERE kind = ?1 AND id IN ({marks})");
                let mut st = conn.prepare_cached(&sql)?;
                let args = std::iter::once(kind).chain(chunk.iter().map(String::as_str));
                let it = st.query_map(rusqlite::params_from_iter(args), |r| {
                    Ok((r.get::<_, String>(0)?, (r.get::<_, String>(1)?, r.get::<_, i64>(2)?)))
                })?;
                for row in it {
                    let (id, v) = row?;
                    rows.insert(id, v);
                }
            }
        }
        // El parseo se hace fuera del candado.
        ids.iter()
            .map(|id| match rows.get(id) {
                None => Ok(None),
                Some((j, updated_at)) => {
                    Ok(Some(Cached { value: serde_json::from_str(j)?, updated_at: *updated_at }))
                }
            })
            .collect()
    }

    pub fn get_entity<T: DeserializeOwned>(
        &self,
        kind: &str,
        id: &str,
    ) -> Result<Option<Cached<T>>, CacheError> {
        let row: Option<(String, i64)> = self
            .conn
            .lock()
            .expect("mutex envenenado")
            .query_row(
                "SELECT json, updated_at FROM entities WHERE kind = ?1 AND id = ?2",
                params![kind, id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        row.map(|(j, updated_at)| Ok(Cached { value: serde_json::from_str(&j)?, updated_at }))
            .transpose()
    }

    pub fn put_list(&self, key: &str, ids: &[String]) -> Result<(), CacheError> {
        let json = serde_json::to_string(ids)?;
        self.conn.lock().expect("mutex envenenado").execute(
            "INSERT OR REPLACE INTO lists(key, ids, updated_at) VALUES(?1, ?2, ?3)",
            params![key, json, now_secs()],
        )?;
        Ok(())
    }

    pub fn get_list(&self, key: &str) -> Result<Option<Cached<Vec<String>>>, CacheError> {
        let row: Option<(String, i64)> = self
            .conn
            .lock()
            .expect("mutex envenenado")
            .query_row(
                "SELECT ids, updated_at FROM lists WHERE key = ?1",
                params![key],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        row.map(|(j, updated_at)| Ok(Cached { value: serde_json::from_str(&j)?, updated_at }))
            .transpose()
    }

    pub fn clear(&self) -> Result<(), CacheError> {
        self.conn.lock().expect("mutex envenenado").execute_batch(
            "DELETE FROM entities; DELETE FROM lists; DELETE FROM artwork;",
        )?;
        self.artwork.clear_files();
        Ok(())
    }

    pub fn artwork(&self) -> &ArtworkStore {
        &self.artwork
    }
}
