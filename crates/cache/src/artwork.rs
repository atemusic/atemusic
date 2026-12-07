use crate::{now_micros, CacheError};
use rusqlite::{params, Connection};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::io::Write;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Escribe y fuerza a disco antes de que el `rename` lo publique.
fn write_synced(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut f = std::fs::File::create(path)?;
    f.write_all(bytes)?;
    f.sync_all()
}

pub struct ArtworkStore {
    pub(crate) dir: PathBuf,
    pub(crate) conn: Arc<Mutex<Connection>>,
    pub(crate) limit: u64,
}

impl ArtworkStore {
    fn file_name(url_template: &str, px: u32) -> String {
        let hash = Sha256::digest(url_template.as_bytes());
        let hex: String = hash.iter().map(|b| format!("{b:02x}")).collect();
        format!("{hex}_{px}.jpg")
    }

    pub fn path_for(&self, url_template: &str, px: u32) -> PathBuf {
        self.dir.join(Self::file_name(url_template, px))
    }

    /// Devuelve la ruta si existe y marca el uso reciente.
    pub fn get(&self, url_template: &str, px: u32) -> Option<PathBuf> {
        let name = Self::file_name(url_template, px);
        let path = self.dir.join(&name);
        if !path.is_file() {
            return None;
        }
        let conn = self.conn.lock().ok()?;
        let n = conn
            .execute(
                "UPDATE artwork SET last_used = ?2 WHERE file = ?1",
                params![name, next_stamp(&conn).ok()?],
            )
            .ok()?;
        (n > 0).then_some(path)
    }

    pub fn put(&self, url_template: &str, px: u32, bytes: &[u8]) -> Result<PathBuf, CacheError> {
        self.put_inner(url_template, px, bytes, false)
    }

    /// Solo para tests: simula un fallo tras escribir el temporal y antes del rename.
    #[doc(hidden)]
    pub fn put_failing_before_rename(
        &self,
        url_template: &str,
        px: u32,
        bytes: &[u8],
    ) -> Result<PathBuf, CacheError> {
        self.put_inner(url_template, px, bytes, true)
    }

    fn put_inner(
        &self,
        url_template: &str,
        px: u32,
        bytes: &[u8],
        fail_before_rename: bool,
    ) -> Result<PathBuf, CacheError> {
        std::fs::create_dir_all(&self.dir)?;
        let name = Self::file_name(url_template, px);
        let final_path = self.dir.join(&name);
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp = self.dir.join(format!("{name}.{}.{seq}.tmp", std::process::id()));
        let written = write_synced(&tmp, bytes).and_then(|_| {
            if fail_before_rename {
                Err(std::io::Error::other("simulated failure before rename"))
            } else {
                std::fs::rename(&tmp, &final_path)
            }
        });
        if let Err(e) = written {
            let _ = std::fs::remove_file(&tmp);
            return Err(e.into());
        }
        let conn = self.conn.lock().expect("mutex envenenado");
        conn.execute(
            "INSERT OR REPLACE INTO artwork(file, bytes, last_used) VALUES(?1, ?2, ?3)",
            params![name, bytes.len() as i64, next_stamp(&conn)?],
        )?;
        self.prune(&conn, &name)?;
        Ok(final_path)
    }

    /// Si se supera el límite, borra las menos usadas hasta el 80 %, sin tocar `keep`.
    fn prune(&self, conn: &Connection, keep: &str) -> Result<(), CacheError> {
        let mut total: i64 =
            conn.query_row("SELECT COALESCE(SUM(bytes),0) FROM artwork", [], |r| r.get(0))?;
        if total as u64 <= self.limit {
            return Ok(());
        }
        let target = (self.limit / 10 * 8) as i64;
        let victims: Vec<(String, i64)> = {
            let mut st = conn.prepare(
                "SELECT file, bytes FROM artwork WHERE file != ?1 ORDER BY last_used ASC",
            )?;
            let rows = st.query_map([keep], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.collect::<Result<_, _>>()?
        };
        for (file, bytes) in victims {
            if total <= target {
                break;
            }
            let _ = std::fs::remove_file(self.dir.join(&file));
            conn.execute("DELETE FROM artwork WHERE file = ?1", [&file])?;
            total -= bytes;
        }
        Ok(())
    }

    /// Al abrir: borra ficheros sin fila (temporales huérfanos, restos) y filas sin fichero.
    pub(crate) fn prune_orphans(&self) {
        let Ok(conn) = self.conn.lock() else { return };
        let known: std::collections::HashSet<String> = conn
            .prepare("SELECT file FROM artwork")
            .and_then(|mut st| st.query_map([], |r| r.get(0))?.collect::<Result<_, _>>())
            .unwrap_or_default();
        let mut present = std::collections::HashSet::new();
        if let Ok(rd) = std::fs::read_dir(&self.dir) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if known.contains(&name) {
                    present.insert(name);
                } else {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
        for f in known.difference(&present) {
            let _ = conn.execute("DELETE FROM artwork WHERE file = ?1", [f]);
        }
    }

    pub(crate) fn clear_files(&self) {
        if let Ok(rd) = std::fs::read_dir(&self.dir) {
            for e in rd.flatten() {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
}

/// Marca monótona estrictamente creciente (microsegundos), para desempatar el LRU.
fn next_stamp(conn: &Connection) -> rusqlite::Result<i64> {
    let max: i64 = conn.query_row("SELECT COALESCE(MAX(last_used),0) FROM artwork", [], |r| r.get(0))?;
    Ok(now_micros().max(max + 1))
}
