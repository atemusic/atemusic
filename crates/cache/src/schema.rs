use rusqlite::Connection;

pub const USER_VERSION: i64 = 1;

const DDL: &str = "
CREATE TABLE entities(kind TEXT NOT NULL, id TEXT NOT NULL, json TEXT NOT NULL,
    updated_at INTEGER NOT NULL, PRIMARY KEY(kind, id));
CREATE TABLE lists(key TEXT PRIMARY KEY, ids TEXT NOT NULL, updated_at INTEGER NOT NULL);
CREATE TABLE artwork(file TEXT PRIMARY KEY, bytes INTEGER NOT NULL, last_used INTEGER NOT NULL);
";

pub enum Opened {
    Ready,
    /// Existe contenido de otro esquema: hay que recrear.
    Mismatch,
}

/// Configura la conexión y crea el esquema si la base está vacía.
pub fn init(conn: &Connection) -> rusqlite::Result<Opened> {
    // Falla con NotADatabase si el fichero es basura.
    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    let tables: i64 =
        conn.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get(0))?;
    if version == USER_VERSION {
        conn.query_row("PRAGMA journal_mode=WAL", [], |_| Ok(()))?;
        return Ok(Opened::Ready);
    }
    if tables > 0 {
        return Ok(Opened::Mismatch);
    }
    conn.query_row("PRAGMA journal_mode=WAL", [], |_| Ok(()))?;
    conn.execute_batch(DDL)?;
    conn.pragma_update(None, "user_version", USER_VERSION)?;
    Ok(Opened::Ready)
}
