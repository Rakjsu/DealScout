use crate::error::AppResult;
use rusqlite::{Connection, OptionalExtension, params};
use std::{path::Path, sync::Mutex};

pub struct Db {
    pub(crate) conn: Mutex<Connection>,
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS cache (key TEXT PRIMARY KEY, value TEXT NOT NULL, stored_at INTEGER NOT NULL);
";

impl Db {
    pub fn open(path: &Path) -> AppResult<Db> {
        Self::init(Connection::open(path)?)
    }
    #[cfg(test)]
    pub fn open_in_memory() -> AppResult<Db> {
        Self::init(Connection::open_in_memory()?)
    }
    fn init(conn: Connection) -> AppResult<Db> {
        conn.execute_batch(SCHEMA)?;
        Ok(Db {
            conn: Mutex::new(conn),
        })
    }

    pub fn get_setting(&self, key: &str) -> AppResult<Option<String>> {
        Ok(self
            .conn
            .lock()
            .unwrap()
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()?)
    }
    pub fn set_setting(&self, key: &str, value: &str) -> AppResult<()> {
        self.conn.lock().unwrap().execute(
            "INSERT INTO settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }
    pub fn cache_get(&self, key: &str, max_age_secs: i64) -> AppResult<Option<String>> {
        Ok(self
            .conn
            .lock()
            .unwrap()
            .query_row(
                "SELECT value FROM cache WHERE key = ?1 AND stored_at >= unixepoch() - ?2",
                params![key, max_age_secs],
                |r| r.get(0),
            )
            .optional()?)
    }
    pub fn cache_put(&self, key: &str, value: &str) -> AppResult<()> {
        self.conn.lock().unwrap().execute(
            "INSERT INTO cache(key,value,stored_at) VALUES(?1,?2,unixepoch())
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, stored_at = excluded.stored_at",
            params![key, value],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_roundtrip() {
        let db = Db::open_in_memory().unwrap();
        assert_eq!(db.get_setting("region").unwrap(), None);
        db.set_setting("region", "br").unwrap();
        db.set_setting("region", "us").unwrap();
        assert_eq!(db.get_setting("region").unwrap().as_deref(), Some("us"));
    }
    #[test]
    fn cache_respects_max_age() {
        let db = Db::open_in_memory().unwrap();
        db.cache_put("k", "v").unwrap();
        assert_eq!(db.cache_get("k", 60).unwrap().as_deref(), Some("v"));
        db.conn
            .lock()
            .unwrap()
            .execute("UPDATE cache SET stored_at = stored_at - 120", [])
            .unwrap();
        assert_eq!(db.cache_get("k", 60).unwrap(), None);
    }
}
