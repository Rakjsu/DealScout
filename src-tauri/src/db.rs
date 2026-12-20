use crate::error::AppResult;
use rusqlite::{Connection, OptionalExtension, params};
use std::{path::Path, sync::Mutex};

pub struct Db {
    pub(crate) conn: Mutex<Connection>,
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS cache (key TEXT PRIMARY KEY, value TEXT NOT NULL, stored_at INTEGER NOT NULL);
-- Manual coupons were tried and dropped (stores' own vouchers come from IsThereAnyDeal).
DROP TABLE IF EXISTS coupons;
CREATE TABLE IF NOT EXISTS watch_state (
  appid INTEGER PRIMARY KEY, discount INTEGER NOT NULL, final INTEGER NOT NULL,
  currency TEXT NOT NULL, low_notified INTEGER NOT NULL DEFAULT 0,
  -- NULL = never judged for \"cheaper outside Steam\"; 0 = not cheaper; n = cheaper by n% (see watch).
  cheaper_pct INTEGER);
-- Every alert the price check raised, newest kept (see watch::LOG_KEEP).
CREATE TABLE IF NOT EXISTS alert_log (
  id INTEGER PRIMARY KEY AUTOINCREMENT, at INTEGER NOT NULL, appid INTEGER NOT NULL,
  name TEXT NOT NULL, kind TEXT NOT NULL, discount INTEGER NOT NULL, price INTEGER NOT NULL,
  currency TEXT NOT NULL, steam_price INTEGER, url TEXT);
";

/// Columns added after the first release: `CREATE TABLE IF NOT EXISTS` does not add them to an
/// existing database, so each one is added when missing.
const ADDED_COLUMNS: [(&str, &str, &str); 3] = [
    ("watch_state", "cheaper_pct", "INTEGER"),
    ("alert_log", "steam_price", "INTEGER"),
    ("alert_log", "url", "TEXT"),
];

fn migrate(conn: &Connection) -> AppResult<()> {
    for (table, column, ty) in ADDED_COLUMNS {
        let has: bool = conn.query_row(
            "SELECT COUNT(*) > 0 FROM pragma_table_info(?1) WHERE name = ?2",
            params![table, column],
            |r| r.get(0),
        )?;
        if !has {
            conn.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column} {ty}"))?;
        }
    }
    Ok(())
}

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
        migrate(&conn)?;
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
    /// The cached value and its age in seconds, however old; callers choose what is fresh.
    pub fn cache_get_aged(&self, key: &str) -> AppResult<Option<(String, i64)>> {
        Ok(self
            .conn
            .lock()
            .unwrap()
            .query_row(
                "SELECT value, unixepoch() - stored_at FROM cache WHERE key = ?1",
                [key],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?)
    }
    /// Unix seconds when the entry was stored, however old.
    pub fn cache_stored_at(&self, key: &str) -> AppResult<Option<i64>> {
        Ok(self
            .conn
            .lock()
            .unwrap()
            .query_row("SELECT stored_at FROM cache WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()?)
    }
    /// Every entry whose key starts with `prefix` (no `%`/`_` in prefixes: they are LIKE wildcards).
    pub fn cache_scan(&self, prefix: &str) -> AppResult<Vec<(String, String)>> {
        let conn = self.conn.lock().unwrap();
        let mut st = conn.prepare("SELECT key, value FROM cache WHERE key LIKE ?1 || '%'")?;
        let rows = st
            .query_map([prefix], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }
    /// Rewrites a value but keeps its age (format migrations must not make old data look fresh).
    pub fn cache_replace(&self, key: &str, value: &str) -> AppResult<()> {
        self.conn.lock().unwrap().execute(
            "UPDATE cache SET value = ?2 WHERE key = ?1",
            params![key, value],
        )?;
        Ok(())
    }
    pub fn cache_delete(&self, key: &str) -> AppResult<()> {
        self.conn
            .lock()
            .unwrap()
            .execute("DELETE FROM cache WHERE key = ?1", [key])?;
        Ok(())
    }
    /// Runs raw SQL (BEGIN/COMMIT around a bulk rewrite: one fsync instead of one per row).
    pub fn exec(&self, sql: &str) -> AppResult<()> {
        self.conn.lock().unwrap().execute_batch(sql)?;
        Ok(())
    }
    /// Returns freed pages to the OS (SQLite keeps them in the file otherwise).
    pub fn vacuum(&self) -> AppResult<()> {
        self.conn.lock().unwrap().execute_batch("VACUUM")?;
        Ok(())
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
    fn migration_adds_columns_to_an_old_database() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE watch_state (appid INTEGER PRIMARY KEY, discount INTEGER NOT NULL,
               final INTEGER NOT NULL, currency TEXT NOT NULL, low_notified INTEGER NOT NULL DEFAULT 0);
             CREATE TABLE alert_log (id INTEGER PRIMARY KEY AUTOINCREMENT, at INTEGER NOT NULL,
               appid INTEGER NOT NULL, name TEXT NOT NULL, kind TEXT NOT NULL,
               discount INTEGER NOT NULL, price INTEGER NOT NULL, currency TEXT NOT NULL);
             INSERT INTO watch_state VALUES(1, 10, 900, 'USD', 0);",
        )
        .unwrap();
        let db = Db::init(conn).unwrap();
        let c = db.conn.lock().unwrap();
        let cheaper: Option<i64> = c
            .query_row(
                "SELECT cheaper_pct FROM watch_state WHERE appid = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(cheaper, None, "existing rows start as never judged");
        c.execute(
            "INSERT INTO alert_log(at,appid,name,kind,discount,price,currency,steam_price,url)
             VALUES(1,1,'n','cheaper',20,800,'USD',1000,'https://x')",
            [],
        )
        .unwrap();
        // Running it again on a migrated database changes nothing.
        migrate(&c).unwrap();
    }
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
    #[test]
    fn aged_scan_replace_delete() {
        let db = Db::open_in_memory().unwrap();
        db.cache_put("a:1", "x").unwrap();
        db.cache_put("a:2", "y").unwrap();
        db.cache_put("b:1", "z").unwrap();
        db.conn
            .lock()
            .unwrap()
            .execute(
                "UPDATE cache SET stored_at = stored_at - 500 WHERE key = 'a:1'",
                [],
            )
            .unwrap();
        let (v, age) = db.cache_get_aged("a:1").unwrap().unwrap();
        assert_eq!(v, "x");
        assert!((500..510).contains(&age));
        let mut keys: Vec<String> = db
            .cache_scan("a:")
            .unwrap()
            .into_iter()
            .map(|(k, _)| k)
            .collect();
        keys.sort();
        assert_eq!(keys, vec!["a:1", "a:2"]);
        db.cache_replace("a:1", "new").unwrap();
        let (v, age) = db.cache_get_aged("a:1").unwrap().unwrap();
        assert_eq!(v, "new");
        assert!(age >= 500, "replace keeps the age");
        db.cache_delete("a:2").unwrap();
        assert_eq!(db.cache_get_aged("a:2").unwrap(), None);
        db.vacuum().unwrap();
    }
}
