use crate::error::AppResult;
use rusqlite::{Connection, OptionalExtension, params};
use std::{
    path::Path,
    sync::{Mutex, MutexGuard},
};

const SECS_PER_DAY: i64 = 86_400;
/// Rows older than this are deleted (two years).
const HISTORY_KEEP_DAYS: i64 = 730;
/// The chart shows at most this many days.
const HISTORY_SHOWN_DAYS: i64 = 365;

/// Currency and `(day, final, discount)` points of one item's stored history.
pub type StoredHistory = (String, Vec<(i64, i64, u32)>);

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
-- Last judged saving (percent) of each Steam bundle that completes a game (see watch::judge_bundle).
CREATE TABLE IF NOT EXISTS bundle_state (
  bundleid INTEGER NOT NULL, game_appid INTEGER NOT NULL, saving_pct INTEGER NOT NULL,
  PRIMARY KEY(bundleid, game_appid));
-- Whether an item was coming soon at the last check, to alert when it releases (see watch::judge_release).
CREATE TABLE IF NOT EXISTS release_state (appid INTEGER PRIMARY KEY, coming_soon INTEGER NOT NULL);
-- One Steam price per item per day (the day's latest), for the price chart.
CREATE TABLE IF NOT EXISTS price_history (
  appid INTEGER NOT NULL, day INTEGER NOT NULL, currency TEXT NOT NULL,
  final INTEGER NOT NULL, discount INTEGER NOT NULL, PRIMARY KEY(appid, day, currency));
";

/// Columns added after the first release: `CREATE TABLE IF NOT EXISTS` does not add them to an
/// existing database, so each one is added when missing.
const ADDED_COLUMNS: [(&str, &str, &str); 5] = [
    ("watch_state", "cheaper_pct", "INTEGER"),
    ("alert_log", "steam_price", "INTEGER"),
    ("alert_log", "url", "TEXT"),
    ("alert_log", "bundle_name", "TEXT"),
    ("alert_log", "low_price", "INTEGER"),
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
    /// The connection, even after a panic poisoned the lock (see `guard`).
    pub(crate) fn lock_conn(&self) -> MutexGuard<'_, Connection> {
        crate::guard::lock(&self.conn)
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
            .lock_conn()
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()?)
    }
    pub fn set_setting(&self, key: &str, value: &str) -> AppResult<()> {
        self.lock_conn().execute(
            "INSERT INTO settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }
    pub fn cache_get(&self, key: &str, max_age_secs: i64) -> AppResult<Option<String>> {
        Ok(self
            .lock_conn()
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
            .lock_conn()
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
            .lock_conn()
            .query_row("SELECT stored_at FROM cache WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()?)
    }
    /// Every entry whose key starts with `prefix` (no `%`/`_` in prefixes: they are LIKE wildcards).
    pub fn cache_scan(&self, prefix: &str) -> AppResult<Vec<(String, String)>> {
        let conn = self.lock_conn();
        let mut st = conn.prepare("SELECT key, value FROM cache WHERE key LIKE ?1 || '%'")?;
        let rows = st
            .query_map([prefix], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }
    /// Rewrites a value but keeps its age (format migrations must not make old data look fresh).
    pub fn cache_replace(&self, key: &str, value: &str) -> AppResult<()> {
        self.lock_conn().execute(
            "UPDATE cache SET value = ?2 WHERE key = ?1",
            params![key, value],
        )?;
        Ok(())
    }
    pub fn cache_delete(&self, key: &str) -> AppResult<()> {
        self.lock_conn()
            .execute("DELETE FROM cache WHERE key = ?1", [key])?;
        Ok(())
    }
    /// Runs raw SQL (BEGIN/COMMIT around a bulk rewrite: one fsync instead of one per row).
    pub fn exec(&self, sql: &str) -> AppResult<()> {
        self.lock_conn().execute_batch(sql)?;
        Ok(())
    }
    /// Returns freed pages to the OS (SQLite keeps them in the file otherwise).
    pub fn vacuum(&self) -> AppResult<()> {
        self.lock_conn().execute_batch("VACUUM")?;
        Ok(())
    }
    /// Stores today's Steam price of each `(appid, currency, final, discount)` (the day's latest
    /// replaces earlier ones) in one transaction, and drops rows past the retention once a day.
    pub fn record_prices(&self, rows: &[(u32, String, i64, u32)], now: i64) -> AppResult<()> {
        if rows.is_empty() {
            return Ok(());
        }
        let day = now.div_euclid(SECS_PER_DAY);
        let mut conn = self.lock_conn();
        let tx = conn.transaction()?;
        {
            let mut st = tx.prepare_cached(
                "INSERT OR REPLACE INTO price_history(appid,day,currency,final,discount)
                 VALUES(?1,?2,?3,?4,?5)",
            )?;
            for (appid, currency, final_, discount) in rows {
                st.execute(params![appid, day, currency, final_, discount])?;
            }
        }
        let pruned: Option<String> = tx
            .query_row(
                "SELECT value FROM settings WHERE key = 'price_history_pruned'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        if pruned.as_deref() != Some(day.to_string().as_str()) {
            tx.execute(
                "DELETE FROM price_history WHERE day < ?1",
                [day - HISTORY_KEEP_DAYS],
            )?;
            tx.execute(
                "INSERT OR REPLACE INTO settings(key,value) VALUES('price_history_pruned', ?1)",
                [day.to_string()],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
    /// The stored prices of one item, oldest first, last `HISTORY_SHOWN_DAYS` days, in the currency
    /// of its most recent row. Returns `(currency, [(day, final, discount)])`.
    pub fn price_history(&self, appid: u32, now: i64) -> AppResult<Option<StoredHistory>> {
        let conn = self.lock_conn();
        let currency: Option<String> = conn
            .query_row(
                "SELECT currency FROM price_history WHERE appid = ?1 ORDER BY day DESC, rowid DESC LIMIT 1",
                [appid],
                |r| r.get(0),
            )
            .optional()?;
        let Some(currency) = currency else {
            return Ok(None);
        };
        let since = now.div_euclid(SECS_PER_DAY) - HISTORY_SHOWN_DAYS;
        let mut st = conn.prepare(
            "SELECT day, final, discount FROM price_history
             WHERE appid = ?1 AND currency = ?2 AND day >= ?3 ORDER BY day",
        )?;
        let points = st
            .query_map(params![appid, currency, since], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Some((currency, points)))
    }
    pub fn cache_put(&self, key: &str, value: &str) -> AppResult<()> {
        self.lock_conn().execute(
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
        let c = db.lock_conn();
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
        c.execute(
            "INSERT INTO alert_log(at,appid,name,kind,discount,price,currency,low_price)
             VALUES(2,1,'n','sale',20,800,'USD',500)",
            [],
        )
        .unwrap();
        // Running it again on a migrated database changes nothing.
        migrate(&c).unwrap();
    }
    #[test]
    fn the_database_survives_a_panic_while_it_is_locked() {
        let db = std::sync::Arc::new(Db::open_in_memory().unwrap());
        db.set_setting("k", "v").unwrap();
        let d2 = std::sync::Arc::clone(&db);
        let _ = std::thread::spawn(move || {
            let _c = d2.lock_conn();
            panic!("poisoning on purpose");
        })
        .join();
        assert!(db.conn.is_poisoned());
        assert_eq!(db.get_setting("k").unwrap().as_deref(), Some("v"));
        db.set_setting("k", "w").unwrap();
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
        db.lock_conn()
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
        db.lock_conn()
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
    fn row(appid: u32, cur: &str, f: i64, d: u32) -> (u32, String, i64, u32) {
        (appid, cur.into(), f, d)
    }
    #[test]
    fn record_prices_keeps_the_days_latest_and_adds_other_days() {
        let db = Db::open_in_memory().unwrap();
        let t = 100 * SECS_PER_DAY + 5;
        db.record_prices(&[row(1, "BRL", 5000, 0)], t).unwrap();
        db.record_prices(&[row(1, "BRL", 2500, 50), row(2, "BRL", 100, 0)], t + 3600)
            .unwrap();
        db.record_prices(&[row(1, "BRL", 4000, 20)], t + SECS_PER_DAY)
            .unwrap();
        let (cur, pts) = db.price_history(1, t + SECS_PER_DAY).unwrap().unwrap();
        assert_eq!(cur, "BRL");
        assert_eq!(pts, vec![(100, 2500, 50), (101, 4000, 20)]);
        assert_eq!(db.price_history(3, t).unwrap(), None);
    }
    #[test]
    fn old_rows_are_pruned_and_the_query_is_capped() {
        let db = Db::open_in_memory().unwrap();
        let now = 2000 * SECS_PER_DAY;
        {
            let c = db.lock_conn();
            for day in [1000, 1269, 1270, 1635, 1999] {
                c.execute(
                    "INSERT INTO price_history VALUES(1, ?1, 'USD', 1000, 0)",
                    [day],
                )
                .unwrap();
            }
        }
        // 1635 is exactly 365 days before 2000: shown. 1269 is older than 730 days: pruned.
        db.record_prices(&[row(1, "USD", 900, 10)], now).unwrap();
        let (_, pts) = db.price_history(1, now).unwrap().unwrap();
        let days: Vec<i64> = pts.iter().map(|p| p.0).collect();
        assert_eq!(days, vec![1635, 1999, 2000]);
        let stored: i64 = db
            .lock_conn()
            .query_row("SELECT COUNT(*) FROM price_history", [], |r| r.get(0))
            .unwrap();
        assert_eq!(stored, 4, "1000 and 1269 were pruned, 1270 kept");
    }
    #[test]
    fn history_uses_the_most_recent_currency() {
        let db = Db::open_in_memory().unwrap();
        let t = 100 * SECS_PER_DAY;
        db.record_prices(&[row(1, "USD", 10, 0)], t).unwrap();
        db.record_prices(&[row(1, "BRL", 50, 0)], t + SECS_PER_DAY)
            .unwrap();
        db.record_prices(&[row(1, "BRL", 40, 0)], t + 2 * SECS_PER_DAY)
            .unwrap();
        let (cur, pts) = db.price_history(1, t + 2 * SECS_PER_DAY).unwrap().unwrap();
        assert_eq!(cur, "BRL");
        assert_eq!(pts.len(), 2);
    }
    #[test]
    fn history_currency_tie_on_the_same_day_picks_the_last_written() {
        let db = Db::open_in_memory().unwrap();
        let t = 100 * SECS_PER_DAY;
        db.record_prices(&[row(1, "USD", 10, 0)], t).unwrap();
        db.record_prices(&[row(1, "BRL", 50, 0)], t).unwrap();
        let (cur, pts) = db.price_history(1, t).unwrap().unwrap();
        assert_eq!(cur, "BRL");
        assert_eq!(pts.len(), 1);
    }
}
