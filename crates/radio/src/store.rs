use crate::model::station_of;
use crate::model::{Station, StationSource};
use http_source::{ResolvedAudio, UrlResolver};
use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ToSql, ToSqlOutput, ValueRef};
use rusqlite::{params, Connection, OptionalExtension, Row};
use std::path::Path;
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

const USER_VERSION: i64 = 1;

const DDL: &str = "
CREATE TABLE stations(id TEXT PRIMARY KEY, name TEXT NOT NULL, url TEXT NOT NULL,
    homepage TEXT, favicon_url TEXT, codec TEXT, bitrate INTEGER, country TEXT,
    source TEXT NOT NULL, favorite INTEGER NOT NULL DEFAULT 0, added_at INTEGER NOT NULL);
";

const COLS: &str = "id, name, url, homepage, favicon_url, codec, bitrate, country, source, favorite, added_at";

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    /// La base es de otra versión: no se toca ni se recrea.
    #[error("unknown schema (user_version = {0}); database left untouched")]
    UnknownSchema(i64),
    #[error(transparent)]
    Sql(#[from] rusqlite::Error),
}
pub type Result<T> = std::result::Result<T, StoreError>;

pub struct Store {
    conn: Mutex<Connection>,
}

impl StationSource {
    fn as_str(self) -> &'static str {
        match self {
            StationSource::RadioBrowser => "radio-browser",
            StationSource::Url => "url",
        }
    }
}

impl ToSql for StationSource {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        Ok(ToSqlOutput::from(self.as_str()))
    }
}

impl FromSql for StationSource {
    fn column_result(v: ValueRef<'_>) -> FromSqlResult<Self> {
        match v.as_str()? {
            "radio-browser" => Ok(StationSource::RadioBrowser),
            "url" => Ok(StationSource::Url),
            other => Err(FromSqlError::Other(format!("unknown origin: {other}").into())),
        }
    }
}

fn station_row(r: &Row) -> rusqlite::Result<Station> {
    Ok(Station {
        id: r.get(0)?,
        name: r.get(1)?,
        url: r.get(2)?,
        homepage: r.get(3)?,
        favicon_url: r.get(4)?,
        codec: r.get(5)?,
        bitrate: r.get::<_, Option<i64>>(6)?.map(|b| b.clamp(0, u32::MAX as i64) as u32),
        country: r.get(7)?,
        source: r.get(8)?,
        favorite: r.get::<_, i64>(9)? != 0,
        added_at: r.get(10)?,
    })
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

impl Store {
    pub fn open(path: &Path) -> Result<Store> {
        Self::init(Connection::open(path)?, true)
    }

    pub fn open_in_memory() -> Result<Store> {
        Self::init(Connection::open_in_memory()?, false)
    }

    fn init(conn: Connection, wal: bool) -> Result<Store> {
        let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        let tables: i64 = conn.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get(0))?;
        if version == USER_VERSION {
            // esquema conocido
        } else if version == 0 && tables == 0 {
            conn.execute_batch(DDL)?;
            conn.pragma_update(None, "user_version", USER_VERSION)?;
        } else {
            return Err(StoreError::UnknownSchema(version));
        }
        if wal {
            conn.query_row("PRAGMA journal_mode=WAL", [], |_| Ok(()))?;
        }
        Ok(Store { conn: Mutex::new(conn) })
    }

    fn lock(&self) -> MutexGuard<'_, Connection> {
        // Un pánico en otro hilo no deja la base inconsistente.
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Inserta la emisora. En un upsert posterior conserva `favorite` y `added_at`
    /// (`added_at` lo fija la base en el primer upsert).
    pub fn upsert(&self, s: &Station) -> Result<()> {
        self.lock().execute(
            "INSERT INTO stations(id, name, url, homepage, favicon_url, codec, bitrate, country,
               source, favorite, added_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)
             ON CONFLICT(id) DO UPDATE SET name=excluded.name, url=excluded.url,
               homepage=excluded.homepage, favicon_url=excluded.favicon_url, codec=excluded.codec,
               bitrate=excluded.bitrate, country=excluded.country, source=excluded.source",
            params![
                s.id,
                s.name,
                s.url,
                s.homepage,
                s.favicon_url,
                s.codec,
                s.bitrate.map(i64::from),
                s.country,
                s.source,
                s.favorite as i64,
                now_secs(),
            ],
        )?;
        Ok(())
    }

    pub fn set_favorite(&self, id: &str, favorite: bool) -> Result<()> {
        self.lock().execute(
            "UPDATE stations SET favorite = ?2 WHERE id = ?1",
            params![id, favorite as i64],
        )?;
        Ok(())
    }

    /// Favoritas, por nombre.
    pub fn favorites(&self) -> Result<Vec<Station>> {
        let conn = self.lock();
        let mut q = conn.prepare(&format!(
            "SELECT {COLS} FROM stations WHERE favorite = 1 ORDER BY name COLLATE NOCASE, id"
        ))?;
        let rows = q.query_map([], station_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn station(&self, id: &str) -> Result<Option<Station>> {
        Ok(self
            .lock()
            .query_row(&format!("SELECT {COLS} FROM stations WHERE id = ?1"), [id], station_row)
            .optional()?)
    }

    pub fn remove(&self, id: &str) -> Result<()> {
        self.lock().execute("DELETE FROM stations WHERE id = ?1", [id])?;
        Ok(())
    }
}

/// `radio:<id>` → la URL de la emisora guardada. Cualquier otro id no es de radio.
impl UrlResolver for Store {
    fn resolve(&self, id: &str) -> Option<ResolvedAudio> {
        let station = self.station(station_of(id)?).ok()??;
        Some(ResolvedAudio {
            url: station.url,
            duration_hint: None,
        })
    }
}
