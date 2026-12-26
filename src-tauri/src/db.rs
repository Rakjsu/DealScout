use crate::error::{AppError, AppResult};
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

/// Version of the database layout, kept in `PRAGMA user_version` (item 93). Raise it whenever the
/// schema changes (a table, a column, a rewrite of data): the test `the_schema_matches_its_version`
/// fails until the frozen list in it is updated too. A database with a higher version was used by a
/// newer DealScout and is refused untouched. Version 0 is every database made before this existed.
pub const SCHEMA_VERSION: i64 = 1;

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

/// Adds the columns that are missing (idempotent; runs on every open, so forgetting to raise
/// `SCHEMA_VERSION` never leaves a column absent).
fn add_columns(conn: &Connection) -> AppResult<()> {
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

fn user_version(conn: &Connection) -> AppResult<i64> {
    Ok(conn.query_row("PRAGMA user_version", [], |r| r.get(0))?)
}

/// Whether the database already holds any table (a brand-new or empty file has none).
fn has_tables(conn: &Connection) -> AppResult<bool> {
    Ok(conn.query_row(
        "SELECT COUNT(*) > 0 FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
        [],
        |r| r.get(0),
    )?)
}

impl Db {
    pub fn open(path: &Path) -> AppResult<Db> {
        Self::init(Connection::open(path)?, path.parent())
    }
    #[cfg(test)]
    pub fn open_in_memory() -> AppResult<Db> {
        Self::init(Connection::open_in_memory()?, None)
    }
    /// The connection, even after a panic poisoned the lock (see `guard`).
    pub(crate) fn lock_conn(&self) -> MutexGuard<'_, Connection> {
        crate::guard::lock(&self.conn)
    }
    /// `data_dir`: where the `backups` folder lives (None: in memory, no safety copy).
    fn init(conn: Connection, data_dir: Option<&Path>) -> AppResult<Db> {
        // Read before anything is written: a newer database must stay byte for byte as it is.
        let version = user_version(&conn)?;
        if version > SCHEMA_VERSION {
            log::error!(
                "the database has schema version {version}, this DealScout knows up to {SCHEMA_VERSION}"
            );
            return Err(AppError::Other(format!(
                "Este banco de dados foi usado por uma versão mais nova do DealScout. Instale a versão mais nova; seus dados não foram alterados.\n\nThis database was used by a newer version of DealScout (schema {version}, this version understands up to {SCHEMA_VERSION}). Install the newest DealScout; your data was not changed."
            )));
        }
        let must_migrate = version < SCHEMA_VERSION;
        let had_data = must_migrate && has_tables(&conn)?;
        let db = Db {
            conn: Mutex::new(conn),
        };
        if had_data && let Some(dir) = data_dir {
            // A safety copy before the layout changes (goes into the "-update" group). If it fails
            // the migration still runs: version 0 -> 1 only creates tables and columns and never
            // deletes user data. WHOEVER ADDS A DESTRUCTIVE MIGRATION (dropping or rewriting user
            // data) MUST make this failure stop the start instead.
            if let Err(e) = crate::backup::create(
                &db,
                &dir.join(crate::backup::DIR_NAME),
                crate::backup::now_secs(),
                crate::backup::Kind::Update,
            ) {
                log::warn!("could not back up the database before the migration: {e}");
            }
        }
        {
            // The layout and the version number change together or not at all. SCHEMA and
            // ADDED_COLUMNS are idempotent and run every time.
            let mut conn = db.lock_conn();
            let tx = conn.transaction()?;
            tx.execute_batch(SCHEMA)?;
            add_columns(&tx)?;
            if must_migrate {
                tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
            }
            tx.commit()?;
        }
        Ok(db)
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
    /// Like `cache_scan`, but a key RANGE instead of LIKE, so it walks the primary-key index and
    /// costs the matches, not the whole table (LIKE cannot use the index on a plain TEXT key).
    pub fn cache_scan_prefix(&self, prefix: &str) -> AppResult<Vec<(String, String)>> {
        let upper = format!("{prefix}{}", char::MAX);
        let conn = self.lock_conn();
        let mut st = conn.prepare("SELECT key, value FROM cache WHERE key >= ?1 AND key < ?2")?;
        let rows = st
            .query_map([prefix, upper.as_str()], |r| Ok((r.get(0)?, r.get(1)?)))?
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
    /// Rewrites several values at once, each only if it still is `old`, keeping their ages. All or
    /// nothing: false (and no change) when any was replaced or deleted since it was read.
    pub fn cache_swap(&self, rows: &[(&str, String, String)]) -> AppResult<bool> {
        let mut conn = self.lock_conn();
        let tx = conn.transaction()?;
        for (key, old, new) in rows {
            let n = tx.execute(
                "UPDATE cache SET value = ?3 WHERE key = ?1 AND value = ?2",
                params![key, old, new],
            )?;
            if n == 0 {
                return Ok(false);
            }
        }
        tx.commit()?;
        Ok(true)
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
        let db = Db::init(conn, None).unwrap();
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
        add_columns(&c).unwrap();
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
    #[test]
    fn swap_keeps_the_ages_and_is_all_or_nothing() {
        let db = Db::open_in_memory().unwrap();
        db.cache_put("a", "1").unwrap();
        db.cache_put("b", "2").unwrap();
        db.lock_conn()
            .execute("UPDATE cache SET stored_at = stored_at - 500", [])
            .unwrap();
        let row = |k, old: &str, new: &str| (k, old.to_string(), new.to_string());
        assert!(
            db.cache_swap(&[row("a", "1", "x"), row("b", "2", "y")])
                .unwrap()
        );
        for (key, want) in [("a", "x"), ("b", "y")] {
            let (v, age) = db.cache_get_aged(key).unwrap().unwrap();
            assert_eq!(v, want);
            assert!((500..510).contains(&age));
        }
        // One changed since it was read, or gone: the other is not written either.
        for (key, old) in [("b", "2"), ("c", "")] {
            assert!(
                !db.cache_swap(&[row("a", "x", "z"), row(key, old, "w")])
                    .unwrap()
            );
        }
        assert_eq!(db.cache_get_aged("a").unwrap().unwrap().0, "x");
        assert_eq!(db.cache_get_aged("c").unwrap(), None);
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

    /// A unique empty folder, removed on drop.
    struct Tmp(std::path::PathBuf);
    impl Tmp {
        fn new() -> Tmp {
            use std::sync::atomic::{AtomicU32, Ordering};
            static N: AtomicU32 = AtomicU32::new(0);
            let p = std::env::temp_dir().join(format!(
                "dealscout-dbtest-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).unwrap();
            Tmp(p)
        }
    }
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn version_of(path: &Path) -> i64 {
        user_version(&Connection::open(path).unwrap()).unwrap()
    }
    fn update_copies(dir: &Path) -> Vec<std::path::PathBuf> {
        std::fs::read_dir(dir.join(crate::backup::DIR_NAME))
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.to_string_lossy().ends_with("-update.db"))
            .collect()
    }

    /// A database as the first releases made it: version 0, old columns only, with data.
    fn old_db(path: &Path) {
        let conn = Connection::open(path).unwrap();
        conn.execute_batch(
            "CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE watch_state (appid INTEGER PRIMARY KEY, discount INTEGER NOT NULL,
               final INTEGER NOT NULL, currency TEXT NOT NULL, low_notified INTEGER NOT NULL DEFAULT 0);
             CREATE TABLE alert_log (id INTEGER PRIMARY KEY AUTOINCREMENT, at INTEGER NOT NULL,
               appid INTEGER NOT NULL, name TEXT NOT NULL, kind TEXT NOT NULL,
               discount INTEGER NOT NULL, price INTEGER NOT NULL, currency TEXT NOT NULL);
             INSERT INTO settings VALUES('muted','1,2,3');
             INSERT INTO watch_state VALUES(1, 10, 900, 'USD', 0);
             INSERT INTO watch_state VALUES(2, 20, 800, 'USD', 1);
             INSERT INTO alert_log(at,appid,name,kind,discount,price,currency) VALUES(5,1,'g','sale',10,900,'USD');",
        )
        .unwrap();
    }

    #[test]
    fn an_old_database_becomes_version_one_keeps_its_rows_and_gets_one_copy() {
        let t = Tmp::new();
        let path = t.0.join("dealscout.db");
        old_db(&path);
        assert_eq!(version_of(&path), 0);
        let db = Db::open(&path).unwrap();
        assert_eq!(user_version(&db.lock_conn()).unwrap(), SCHEMA_VERSION);
        assert_eq!(db.get_setting("muted").unwrap().as_deref(), Some("1,2,3"));
        let n: i64 = db
            .lock_conn()
            .query_row("SELECT COUNT(*) FROM watch_state", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 2);
        let copies = update_copies(&t.0);
        assert_eq!(copies.len(), 1, "one safety copy before the migration");
        assert_eq!(version_of(&copies[0]), 0, "the copy is the old database");
        drop(db);
        // A second open: already at the current version, so no new copy.
        let again = Db::open(&path).unwrap();
        drop(again);
        assert_eq!(update_copies(&t.0).len(), 1);
        assert_eq!(version_of(&path), SCHEMA_VERSION);
    }

    #[test]
    fn a_new_database_is_born_at_the_current_version_without_a_copy() {
        let t = Tmp::new();
        let path = t.0.join("dealscout.db");
        drop(Db::open(&path).unwrap());
        assert_eq!(version_of(&path), SCHEMA_VERSION);
        assert!(!t.0.join(crate::backup::DIR_NAME).exists());
        // An empty file that already exists counts as new too.
        let empty = t.0.join("empty.db");
        std::fs::write(&empty, b"").unwrap();
        drop(Db::open(&empty).unwrap());
        assert_eq!(version_of(&empty), SCHEMA_VERSION);
        assert!(!t.0.join(crate::backup::DIR_NAME).exists());
    }

    #[test]
    fn a_database_from_a_newer_version_is_refused_and_left_byte_for_byte() {
        let t = Tmp::new();
        let path = t.0.join("dealscout.db");
        old_db(&path);
        Connection::open(&path)
            .unwrap()
            .pragma_update(None, "user_version", 99)
            .unwrap();
        let before = std::fs::read(&path).unwrap();
        let err = Db::open(&path).err().expect("must refuse");
        assert!(
            err.to_string().contains("newer version of DealScout"),
            "{err}"
        );
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert!(!t.0.join(crate::backup::DIR_NAME).exists());
        assert_eq!(
            std::fs::read_dir(&t.0).unwrap().flatten().count(),
            1,
            "no side files"
        );
    }

    #[test]
    fn a_failed_safety_copy_does_not_stop_the_migration() {
        let t = Tmp::new();
        let path = t.0.join("dealscout.db");
        old_db(&path);
        // "backups" is a file, so no copy can be made.
        std::fs::write(t.0.join(crate::backup::DIR_NAME), "x").unwrap();
        let db = Db::open(&path).unwrap();
        assert_eq!(user_version(&db.lock_conn()).unwrap(), SCHEMA_VERSION);
        assert_eq!(db.get_setting("muted").unwrap().as_deref(), Some("1,2,3"));
    }

    #[test]
    fn vacuum_into_keeps_the_schema_version_in_the_copy() {
        let t = Tmp::new();
        let db = Db::open(&t.0.join("dealscout.db")).unwrap();
        let copy = crate::backup::create(
            &db,
            &t.0.join(crate::backup::DIR_NAME),
            1_797_775_503,
            crate::backup::Kind::Manual,
        )
        .unwrap();
        assert_eq!(version_of(&copy), SCHEMA_VERSION);
    }

    /// Every table with its columns, as `table(col TYPE, ...)`, sorted.
    fn describe(conn: &Connection) -> Vec<String> {
        let tables: Vec<String> = conn
            .prepare("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' ORDER BY name")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        tables
            .into_iter()
            .map(|t| {
                let cols: Vec<String> = conn
                    .prepare("SELECT name, type FROM pragma_table_info(?1) ORDER BY name")
                    .unwrap()
                    .query_map([&t], |r| {
                        Ok(format!(
                            "{} {}",
                            r.get::<_, String>(0)?,
                            r.get::<_, String>(1)?
                        ))
                    })
                    .unwrap()
                    .map(Result::unwrap)
                    .collect();
                format!("{t}({})", cols.join(", "))
            })
            .collect()
    }

    /// The layout of `SCHEMA_VERSION` 1. When this test fails the schema changed: raise
    /// `SCHEMA_VERSION`, write the migration if data must change, and update this list.
    const FROZEN_V1: &[&str] = &[
        "alert_log(appid INTEGER, at INTEGER, bundle_name TEXT, currency TEXT, discount INTEGER, id INTEGER, kind TEXT, low_price INTEGER, name TEXT, price INTEGER, steam_price INTEGER, url TEXT)",
        "bundle_state(bundleid INTEGER, game_appid INTEGER, saving_pct INTEGER)",
        "cache(key TEXT, stored_at INTEGER, value TEXT)",
        "price_history(appid INTEGER, currency TEXT, day INTEGER, discount INTEGER, final INTEGER)",
        "release_state(appid INTEGER, coming_soon INTEGER)",
        "settings(key TEXT, value TEXT)",
        "watch_state(appid INTEGER, cheaper_pct INTEGER, currency TEXT, discount INTEGER, final INTEGER, low_notified INTEGER)",
    ];

    #[test]
    fn the_schema_matches_its_version() {
        let db = Db::open_in_memory().unwrap();
        let now = describe(&db.lock_conn());
        assert_eq!(
            SCHEMA_VERSION, 1,
            "FROZEN_V1 describes version 1: add a FROZEN_V{SCHEMA_VERSION} list for the new version"
        );
        assert_eq!(
            now, FROZEN_V1,
            "the database schema changed: raise SCHEMA_VERSION in db.rs (and add a migration if data must change), then update FROZEN_V1"
        );
    }
}
