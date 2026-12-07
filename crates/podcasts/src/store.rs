use crate::feed::ParsedFeed;
use crate::model::{Episode, Progress, Show};
use crate::rules::is_played_at;
use rusqlite::{params, Connection, OptionalExtension, Row};
use std::collections::HashSet;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

const USER_VERSION: i64 = 1;

const DDL: &str = "
CREATE TABLE shows(id TEXT PRIMARY KEY, feed_url TEXT NOT NULL, title TEXT NOT NULL,
    author TEXT NOT NULL, description TEXT NOT NULL, artwork_url TEXT,
    subscribed INTEGER NOT NULL DEFAULT 0, updated_at INTEGER NOT NULL);
CREATE TABLE episodes(id TEXT PRIMARY KEY, show_id TEXT NOT NULL, guid TEXT,
    title TEXT NOT NULL, published_at INTEGER NOT NULL, duration_ms INTEGER,
    audio_url TEXT NOT NULL, mime TEXT, artwork_url TEXT, description TEXT NOT NULL,
    ord INTEGER NOT NULL);
CREATE INDEX episodes_show ON episodes(show_id, published_at DESC, ord);
CREATE TABLE progress(episode_id TEXT PRIMARY KEY, position_ms INTEGER NOT NULL,
    played INTEGER NOT NULL);
";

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

fn ms(d: Duration) -> i64 {
    d.as_millis().min(i64::MAX as u128) as i64
}

fn show_row(r: &Row) -> rusqlite::Result<Show> {
    Ok(Show {
        id: r.get(0)?,
        feed_url: r.get(1)?,
        title: r.get(2)?,
        author: r.get(3)?,
        description: r.get(4)?,
        artwork_url: r.get(5)?,
        subscribed: r.get::<_, i64>(6)? != 0,
        updated_at: r.get(7)?,
    })
}

const SHOW_COLS: &str = "id, feed_url, title, author, description, artwork_url, subscribed, updated_at";
const EP_COLS: &str = "id, show_id, guid, title, published_at, duration_ms, audio_url, mime, artwork_url, description";

fn episode_row(r: &Row) -> rusqlite::Result<Episode> {
    Ok(Episode {
        id: r.get(0)?,
        show_id: r.get(1)?,
        guid: r.get(2)?,
        title: r.get(3)?,
        published_at: r.get(4)?,
        duration: r.get::<_, Option<i64>>(5)?.map(|v| Duration::from_millis(v.max(0) as u64)),
        audio_url: r.get(6)?,
        mime: r.get(7)?,
        artwork_url: r.get(8)?,
        description: r.get(9)?,
    })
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
        // Un pánico en otro hilo no deja la base inconsistente (hay transacciones).
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Inserta o actualiza el programa y sus episodios. Conserva `subscribed` y
    /// el progreso; borra los episodios que ya no están en el feed.
    pub fn upsert_feed(&self, f: &ParsedFeed) -> Result<()> {
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        let s = &f.show;
        tx.execute(
            "INSERT INTO shows(id, feed_url, title, author, description, artwork_url, subscribed, updated_at)
             VALUES(?1,?2,?3,?4,?5,?6,0,?7)
             ON CONFLICT(id) DO UPDATE SET feed_url=excluded.feed_url, title=excluded.title,
               author=excluded.author, description=excluded.description,
               artwork_url=COALESCE(excluded.artwork_url, shows.artwork_url), updated_at=excluded.updated_at",
            params![s.id, s.feed_url, s.title, s.author, s.description, s.artwork_url, s.updated_at],
        )?;
        {
            let mut up = tx.prepare(
                "INSERT INTO episodes(id, show_id, guid, title, published_at, duration_ms, audio_url,
                   mime, artwork_url, description, ord) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)
                 ON CONFLICT(id) DO UPDATE SET show_id=excluded.show_id, guid=excluded.guid,
                   title=excluded.title, published_at=excluded.published_at,
                   duration_ms=excluded.duration_ms, audio_url=excluded.audio_url,
                   mime=excluded.mime, artwork_url=excluded.artwork_url,
                   description=excluded.description, ord=excluded.ord",
            )?;
            for (i, e) in f.episodes.iter().enumerate() {
                up.execute(params![
                    e.id, e.show_id, e.guid, e.title, e.published_at,
                    e.duration.map(ms), e.audio_url, e.mime, e.artwork_url, e.description, i as i64
                ])?;
            }
        }
        let keep: HashSet<&str> = f.episodes.iter().map(|e| e.id.as_str()).collect();
        let existing: Vec<String> = {
            let mut q = tx.prepare("SELECT id FROM episodes WHERE show_id = ?1")?;
            let rows = q.query_map([&s.id], |r| r.get(0))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        for id in existing.iter().filter(|id| !keep.contains(id.as_str())) {
            tx.execute("DELETE FROM episodes WHERE id = ?1", [id])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn set_subscribed(&self, show_id: &str, subscribed: bool) -> Result<()> {
        self.lock().execute(
            "UPDATE shows SET subscribed = ?2 WHERE id = ?1",
            params![show_id, subscribed as i64],
        )?;
        Ok(())
    }

    /// Programas suscritos, por título.
    pub fn subscribed_shows(&self) -> Result<Vec<Show>> {
        let conn = self.lock();
        let mut q = conn.prepare(&format!(
            "SELECT {SHOW_COLS} FROM shows WHERE subscribed = 1 ORDER BY title COLLATE NOCASE, id"
        ))?;
        let rows = q.query_map([], show_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn show(&self, id: &str) -> Result<Option<Show>> {
        Ok(self
            .lock()
            .query_row(&format!("SELECT {SHOW_COLS} FROM shows WHERE id = ?1"), [id], show_row)
            .optional()?)
    }

    /// Del más nuevo al más antiguo.
    pub fn episodes(&self, show_id: &str) -> Result<Vec<Episode>> {
        let conn = self.lock();
        let mut q = conn.prepare(&format!(
            "SELECT {EP_COLS} FROM episodes WHERE show_id = ?1 ORDER BY published_at DESC, ord"
        ))?;
        let rows = q.query_map([show_id], episode_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn episode(&self, id: &str) -> Result<Option<Episode>> {
        Ok(self
            .lock()
            .query_row(&format!("SELECT {EP_COLS} FROM episodes WHERE id = ?1"), [id], episode_row)
            .optional()?)
    }

    pub fn progress(&self, episode_id: &str) -> Result<Progress> {
        let p = self
            .lock()
            .query_row(
                "SELECT position_ms, played FROM progress WHERE episode_id = ?1",
                [episode_id],
                |r| {
                    Ok(Progress {
                        position: Duration::from_millis(r.get::<_, i64>(0)?.max(0) as u64),
                        played: r.get::<_, i64>(1)? != 0,
                    })
                },
            )
            .optional()?;
        Ok(p.unwrap_or_default())
    }

    /// Guarda la posición y aplica `is_played_at`. Una vez escuchado, sigue
    /// escuchado aunque la posición baje.
    pub fn save_position(
        &self,
        episode_id: &str,
        pos: Duration,
        duration: Option<Duration>,
    ) -> Result<()> {
        let reached = duration
            .filter(|d| !d.is_zero())
            .is_some_and(|d| is_played_at(pos, d));
        // Un solo UPSERT: `played = played OR reached`.
        self.lock().execute(
            "INSERT INTO progress(episode_id, position_ms, played) VALUES(?1, ?2, ?3)
             ON CONFLICT(episode_id) DO UPDATE SET position_ms = excluded.position_ms,
               played = progress.played OR excluded.played",
            params![episode_id, ms(pos), reached as i64],
        )?;
        Ok(())
    }

    /// `false` además devuelve la posición a 0.
    pub fn set_played(&self, episode_id: &str, played: bool) -> Result<()> {
        if played {
            self.lock().execute(
                "INSERT INTO progress(episode_id, position_ms, played) VALUES(?1, 0, 1)
                 ON CONFLICT(episode_id) DO UPDATE SET played = 1",
                [episode_id],
            )?;
        } else {
            self.lock().execute(
                "INSERT INTO progress(episode_id, position_ms, played) VALUES(?1, 0, 0)
                 ON CONFLICT(episode_id) DO UPDATE SET position_ms = 0, played = 0",
                [episode_id],
            )?;
        }
        Ok(())
    }
}
