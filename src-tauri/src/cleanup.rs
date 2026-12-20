//! Automatic cache cleanup (item 75).
//!
//! The only cache is the `cache` table: `key` (`prefix:...`), `value`, `stored_at` (unix seconds).
//! Nothing deleted it by age, so entries of items that left the lists stayed forever. Once a day
//! (on the price-check loop, at most every 24 h, remembered in `settings`) the rows stored more than
//! `KEEP_DAYS` ago are deleted, except the protected prefixes.
//!
//! Why this is safe:
//! * `KEEP_DAYS` (120) is longer than every TTL the code uses: the longest are the ITAD id (90 days)
//!   and a game's DLC list (30 to 59 days, `steam::game_ttl`). A row older than that is expired for
//!   its reader already, so deleting it only saves space; the readers that ignore the TTL (the
//!   "last known" fallbacks, `cache_get_aged`) read protected keys only.
//! * Protected prefixes (never deleted, whatever the age): `last:` (last scan/wishlist shown while
//!   offline), `watch:` (DLC list the price check judges against), `owned:` and `wishlist:` (the
//!   user's lists, one row per Steam id, tiny), and `price:`, `aug:`, `itad:id:` (read as an offline
//!   fallback with no TTL).
//! * Only the `cache` table is touched: muted items, alert history, price history, the alert
//!   baseline (`watch_state`, `bundle_state`, `release_state`) and settings are other tables.
//! * Rows of items that left the lists are NOT picked by "is it still listed": the lists live in the
//!   cache itself and a failed fetch would make everything look orphaned. Age alone decides.
//!
//! After a big deletion the freed pages are returned: `incremental_vacuum` when the database uses
//! incremental auto-vacuum, otherwise `VACUUM` only when at least `VACUUM_MIN_FREE_BYTES` and a tenth
//! of the file is free (a few MB database: well under a second under the lock). It never runs during
//! a backup (`BackupState::exclusive`).

use crate::{
    backup::{BackupState, now_secs},
    db::Db,
    error::{AppError, AppResult, Code},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use tauri::{AppHandle, Manager};

/// Rows stored longer ago than this are deleted (longer than any TTL; see the module docs).
pub const KEEP_DAYS: i64 = 120;
/// Key prefixes the cleanup never touches.
pub const PROTECTED_PREFIXES: [&str; 7] = [
    "last:",
    "watch:",
    "owned:",
    "wishlist:",
    "price:",
    "aug:",
    "itad:id:",
];
/// The automatic cleanup runs at most this often.
pub const MIN_GAP_SECS: i64 = 86_400;
/// Free space below this is not worth a `VACUUM`.
const VACUUM_MIN_FREE_BYTES: i64 = 1_048_576;
const CLEANED_AT: &str = "cache_cleaned_at";
const CLEANED_COUNT: &str = "cache_cleaned_count";

fn internal(e: impl ToString) -> AppError {
    AppError::coded(Code::Internal, None, e.to_string())
}

/// True when the automatic cleanup is due: never ran, 24 h passed, or the stored date is in the
/// future (a wrong clock when it was written must not stop cleanups for good).
pub fn is_due(last: Option<i64>, now: i64) -> bool {
    match last {
        None => true,
        Some(t) => t > now || now - t >= MIN_GAP_SECS,
    }
}

/// `DELETE` of the unprotected rows older than the cutoff. The prefixes are constants, never input.
fn delete_sql() -> String {
    let mut sql = String::from("DELETE FROM cache WHERE stored_at < ?1");
    for p in PROTECTED_PREFIXES {
        sql.push_str(&format!(" AND substr(key, 1, {}) <> '{p}'", p.len()));
    }
    sql
}

/// Deletes the expired, unprotected cache rows; returns how many.
pub fn prune_cache(conn: &Connection, now: i64) -> AppResult<usize> {
    let cutoff = now - KEEP_DAYS * 86_400;
    Ok(conn.execute(&delete_sql(), params![cutoff])?)
}

fn pragma_i64(conn: &Connection, name: &str) -> AppResult<i64> {
    Ok(conn.query_row(&format!("PRAGMA {name}"), [], |r| r.get(0))?)
}

/// Size of the database file in bytes (pages in use plus free ones; the WAL is separate).
pub fn db_bytes(conn: &Connection) -> AppResult<i64> {
    Ok(pragma_i64(conn, "page_count")? * pragma_i64(conn, "page_size")?)
}

/// Gives freed pages back to the file when it is worth it. Returns true if it compacted.
pub fn reclaim(conn: &Connection) -> AppResult<bool> {
    let free = pragma_i64(conn, "freelist_count")?;
    if free == 0 {
        return Ok(false);
    }
    // 2 = incremental auto-vacuum: returns the free pages without rewriting the file.
    if pragma_i64(conn, "auto_vacuum")? == 2 {
        conn.execute_batch("PRAGMA incremental_vacuum")?;
        return Ok(true);
    }
    let page = pragma_i64(conn, "page_size")?;
    let total = pragma_i64(conn, "page_count")?;
    if free * page >= VACUUM_MIN_FREE_BYTES && free * 10 >= total {
        conn.execute_batch("VACUUM")?;
        return Ok(true);
    }
    Ok(false)
}

fn setting(conn: &Connection, key: &str) -> AppResult<Option<i64>> {
    let v: Option<String> = conn
        .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| {
            r.get(0)
        })
        .optional()?;
    Ok(v.and_then(|s| s.parse().ok()))
}

fn put_setting(conn: &Connection, key: &str, v: i64) -> AppResult<()> {
    conn.execute(
        "INSERT INTO settings(key,value) VALUES(?1,?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, v.to_string()],
    )?;
    Ok(())
}

/// One cleanup: prune, reclaim space, remember when and how much. Returns the rows deleted.
pub fn clean(conn: &Connection, now: i64) -> AppResult<usize> {
    let removed = prune_cache(conn, now)?;
    if removed > 0 {
        reclaim(conn)?;
    }
    put_setting(conn, CLEANED_AT, now)?;
    put_setting(conn, CLEANED_COUNT, removed as i64)?;
    Ok(removed)
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CacheStatus {
    pub db_bytes: i64,
    /// Unix seconds of the last cleanup (automatic or by the button).
    pub last_cleaned: Option<i64>,
    /// Rows the last cleanup deleted.
    pub last_removed: i64,
}

pub fn status(conn: &Connection) -> AppResult<CacheStatus> {
    Ok(CacheStatus {
        db_bytes: db_bytes(conn)?,
        last_cleaned: setting(conn, CLEANED_AT)?,
        last_removed: setting(conn, CLEANED_COUNT)?.unwrap_or(0),
    })
}

/// The daily cleanup when due and no backup is running. Blocking.
fn auto_blocking(app: &AppHandle) {
    let (Some(db), Some(backup)) = (app.try_state::<Db>(), app.try_state::<BackupState>()) else {
        return;
    };
    let now = now_secs();
    let ran = backup.exclusive(|| -> AppResult<()> {
        let conn = db.lock_conn();
        if is_due(setting(&conn, CLEANED_AT)?, now) {
            let n = clean(&conn, now)?;
            log::info!("cache cleanup: {n} old entries removed");
        }
        Ok(())
    });
    if let Some(Err(e)) = ran {
        log::warn!("cache cleanup failed: {e}");
    }
}

pub async fn auto(app: &AppHandle) {
    let app = app.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || auto_blocking(&app)).await;
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> AppResult<T> + Send + 'static,
) -> AppResult<T> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(internal)?
}

#[tauri::command]
pub async fn get_cache_status(app: AppHandle) -> AppResult<CacheStatus> {
    blocking(move || status(&app.state::<Db>().lock_conn())).await
}

/// Result of the "Clean old cache now" button.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanNow {
    /// `false`: a backup was running and nothing was cleaned.
    pub ran: bool,
    pub removed: usize,
    pub status: CacheStatus,
}

#[tauri::command]
pub async fn clean_cache_now(app: AppHandle) -> AppResult<CleanNow> {
    blocking(move || {
        let db = app.state::<Db>();
        let now = now_secs();
        let out = app
            .state::<BackupState>()
            .exclusive(|| -> AppResult<usize> { clean(&db.lock_conn(), now) });
        let (ran, removed) = match out {
            Some(r) => (true, r?),
            None => (false, 0),
        };
        Ok(CleanNow {
            ran,
            removed,
            status: status(&db.lock_conn())?,
        })
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 2_000_000_000;
    const DAY: i64 = 86_400;

    fn put(conn: &Connection, key: &str, age_days: i64) {
        conn.execute(
            "INSERT INTO cache(key,value,stored_at) VALUES(?1,'v',?2)",
            params![key, NOW - age_days * DAY],
        )
        .unwrap();
    }
    fn keys(conn: &Connection) -> Vec<String> {
        let mut st = conn.prepare("SELECT key FROM cache ORDER BY key").unwrap();
        st.query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }
    fn count(conn: &Connection, table: &str) -> i64 {
        conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
            .unwrap()
    }

    #[test]
    fn due_once_a_day() {
        assert!(is_due(None, NOW));
        assert!(!is_due(Some(NOW - 3_600), NOW));
        assert!(!is_due(Some(NOW - MIN_GAP_SECS + 1), NOW));
        assert!(is_due(Some(NOW - MIN_GAP_SECS), NOW));
        // A date in the future (wrong clock) does not block cleanups for good.
        assert!(is_due(Some(NOW + DAY), NOW));
    }

    #[test]
    fn keeps_longer_than_every_ttl() {
        // The longest TTLs: ITAD id 90 days, a game's DLC list 59 days.
        const { assert!(KEEP_DAYS > 90) };
        let longest_game_ttl = crate::sources::steam::game_ttl(29) / DAY;
        assert!(KEEP_DAYS > longest_game_ttl);
    }

    #[test]
    fn deletes_only_old_unprotected_rows() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.lock_conn();
        put(&conn, "gg:2:br", 200);
        put(&conn, "appdetails:1:br:en", 121);
        put(&conn, "gg:1:br", 119);
        put(&conn, "price:2:br", 1);
        put(&conn, "itad:id:5", 89); // still within its 90-day TTL
        assert_eq!(prune_cache(&conn, NOW).unwrap(), 2);
        assert_eq!(
            keys(&conn),
            ["gg:1:br", "itad:id:5", "price:2:br"].map(String::from)
        );
    }

    #[test]
    fn protected_prefixes_survive_any_age() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.lock_conn();
        for k in [
            "last:scan",
            "last:wishlist",
            "watch:dlcs",
            "owned:1",
            "wishlist:1",
            "price:9:br",
            "aug:9",
            "itad:id:9",
        ] {
            put(&conn, k, 1000);
        }
        put(&conn, "lastly:x", 1000); // a longer word is not the `last:` prefix... and is not protected
        put(&conn, "gg:9:br", 1000);
        assert_eq!(prune_cache(&conn, NOW).unwrap(), 2);
        assert_eq!(
            keys(&conn),
            [
                "aug:9",
                "itad:id:9",
                "last:scan",
                "last:wishlist",
                "owned:1",
                "price:9:br",
                "watch:dlcs",
                "wishlist:1"
            ]
            .map(String::from)
        );
    }

    #[test]
    fn other_tables_are_never_touched() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.lock_conn();
        put(&conn, "gg:1:br", 500);
        conn.execute_batch(
            "INSERT INTO settings(key,value) VALUES('muted','[1]'),('lang','pt-BR');
             INSERT INTO watch_state(appid,discount,final,currency) VALUES(1,50,500,'BRL');
             INSERT INTO alert_log(at,appid,name,kind,discount,price,currency) VALUES(1,1,'a','sale',50,500,'BRL');
             INSERT INTO bundle_state VALUES(1,2,30);
             INSERT INTO release_state VALUES(1,1);
             INSERT INTO price_history VALUES(1,1,'BRL',500,50);",
        )
        .unwrap();
        let before: Vec<i64> = [
            "settings",
            "watch_state",
            "alert_log",
            "bundle_state",
            "release_state",
            "price_history",
        ]
        .iter()
        .map(|t| count(&conn, t))
        .collect();
        assert_eq!(clean(&conn, NOW).unwrap(), 1);
        let after: Vec<i64> = [
            "settings",
            "watch_state",
            "alert_log",
            "bundle_state",
            "release_state",
            "price_history",
        ]
        .iter()
        .map(|t| count(&conn, t))
        .collect();
        // Only the two bookkeeping settings were added by the cleanup itself.
        assert_eq!(after[0], before[0] + 2);
        assert_eq!(&after[1..], &before[1..]);
        let muted: String = conn
            .query_row("SELECT value FROM settings WHERE key='muted'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(muted, "[1]");
    }

    #[test]
    fn clean_remembers_when_and_how_much() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.lock_conn();
        assert_eq!(status(&conn).unwrap().last_cleaned, None);
        put(&conn, "gg:1:br", 300);
        put(&conn, "gg:2:br", 300);
        assert_eq!(clean(&conn, NOW).unwrap(), 2);
        let s = status(&conn).unwrap();
        assert_eq!(s.last_cleaned, Some(NOW));
        assert_eq!(s.last_removed, 2);
        assert!(s.db_bytes > 0);
        assert!(!is_due(s.last_cleaned, NOW + 3_600));
        assert!(is_due(s.last_cleaned, NOW + MIN_GAP_SECS));
    }

    #[test]
    fn reclaims_space_after_a_big_deletion() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.lock_conn();
        let big = "x".repeat(8_000);
        for i in 0..400 {
            conn.execute(
                "INSERT INTO cache(key,value,stored_at) VALUES(?1,?2,?3)",
                params![format!("gg:{i}:br"), big, NOW - 300 * DAY],
            )
            .unwrap();
        }
        let before = db_bytes(&conn).unwrap();
        assert_eq!(prune_cache(&conn, NOW).unwrap(), 400);
        assert!(reclaim(&conn).unwrap());
        assert!(db_bytes(&conn).unwrap() < before / 2);
        // Nothing free any more: nothing to do.
        assert!(!reclaim(&conn).unwrap());
    }

    #[test]
    fn exclusive_skips_while_a_backup_runs() {
        let state = BackupState::new(None);
        assert_eq!(state.exclusive(|| 1), Some(1));
        // Nested: the flag is taken, so the inner call does not run.
        assert_eq!(state.exclusive(|| state.exclusive(|| 2)), Some(None));
        assert_eq!(state.exclusive(|| 3), Some(3));
    }

    #[test]
    fn exclusive_marks_the_busy_flag_as_a_cleanup() {
        let state = BackupState::new(None);
        assert!(!state.is_cleaning());
        assert_eq!(state.exclusive(|| state.is_cleaning()), Some(true));
        assert!(!state.is_cleaning());
    }
}
