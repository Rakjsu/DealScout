//! Background price check (default every 6 h while the app or its tray icon runs): refreshes the
//! Steam price of the wishlist and of the missing DLCs found by the last scan, and reports items
//! that went on sale or reached their lowest price ever (GG.deals history). The notification text
//! is built by the UI (i18n); this module only emits `price-alerts`.
use crate::{
    db::Db,
    error::{AppError, AppResult},
    scan::ScanState,
    secrets,
    sources::{
        ggdeals::GgDeals,
        steam::{AppDetails, Price, Steam},
    },
};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

/// Missing DLC ids of the last finished scan (JSON array), so checks work after a restart.
pub const DLC_KEY: &str = "watch:dlcs";
pub const LANG_SETTING: &str = "steam_lang";
const INTERVAL_SETTING: &str = "check_hours";
const NOTIFY_SETTING: &str = "notify";
pub const TRAY_SETTING: &str = "keep_in_tray";
const LAST_SETTING: &str = "last_check";
pub const DEFAULT_HOURS: u32 = 6;
pub const HOURS: [u32; 4] = [3, 6, 12, 24];
/// Prices younger than this are reused (a page just loaded them).
const PRICE_AGE: i64 = 3600;
/// GG.deals quota: history is looked up for at most this many on-sale items per check.
const MAX_LOW_LOOKUPS: usize = 500;
const STARTUP_DELAY: Duration = Duration::from_secs(90);
const RETRY_AFTER_FAILURE: i64 = 30 * 60;
const BUSY_RETRY: Duration = Duration::from_secs(5 * 60);
/// The loop wakes at least this often, so a changed interval takes effect.
const MAX_SLEEP: i64 = 15 * 60;

#[derive(Clone, Debug, PartialEq)]
pub struct Prev {
    pub discount: u32,
    pub final_: i64,
    pub currency: String,
    pub low_notified: bool,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum AlertKind {
    Sale,
    Low,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Alert {
    pub appid: u32,
    pub name: String,
    pub kind: AlertKind,
    pub discount: u32,
    /// Cents of `currency`.
    pub price: i64,
    pub currency: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CheckSummary {
    /// Unix seconds.
    pub at: i64,
    pub checked: u32,
    pub failed: u32,
    pub alerts: Vec<Alert>,
    /// Set when the check could not run or a source failed (the rest is still reported).
    pub error: Option<String>,
    /// Why there was nothing to check: "noAccount" (no SteamID saved) or "nothingToWatch" (empty
    /// wishlist and no scan yet). None when items were checked.
    #[serde(default)]
    pub empty: Option<String>,
}

/// Decides the alert for one item and its new remembered state. First sighting (or a currency
/// change) only records a baseline, so turning the feature on never floods notifications. A sale
/// alerts when the discount appears or grows; "lowest ever" alerts once per sale.
pub fn judge(
    prev: Option<&Prev>,
    p: &Price,
    history_low: Option<i64>,
) -> (Option<AlertKind>, Prev) {
    let on_sale = p.discount_percent > 0;
    let is_low = on_sale && history_low.is_some_and(|h| p.final_ <= h);
    let mut next = Prev {
        discount: p.discount_percent,
        final_: p.final_,
        currency: p.currency.clone(),
        low_notified: false,
    };
    let Some(prev) = prev.filter(|q| q.currency == p.currency) else {
        // A sale already running at the first sighting never alerts "lowest", even when its
        // history was not looked up this time (it would look new on a later check).
        next.low_notified = is_low || (on_sale && history_low.is_none());
        return (None, next);
    };
    // Kept while the sale lasts; a new sale may alert again.
    next.low_notified = on_sale && (prev.low_notified || is_low);
    if is_low && !prev.low_notified {
        return (Some(AlertKind::Low), next);
    }
    if on_sale && p.discount_percent > prev.discount {
        return (Some(AlertKind::Sale), next);
    }
    (None, next)
}

/// How many alerts the history keeps (oldest dropped first).
pub const LOG_KEEP: i64 = 500;

/// An alert as kept in the history, with when the check raised it (Unix seconds).
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LoggedAlert {
    pub at: i64,
    #[serde(flatten)]
    pub alert: Alert,
}

fn kind_str(k: AlertKind) -> &'static str {
    match k {
        AlertKind::Sale => "sale",
        AlertKind::Low => "low",
    }
}

/// Adds a check's alerts to the history (kept even when notifications are off), trimming it.
pub fn log_alerts(db: &Db, at: i64, alerts: &[Alert]) -> AppResult<()> {
    if alerts.is_empty() {
        return Ok(());
    }
    let mut conn = db.conn.lock().unwrap();
    let tx = conn.transaction()?;
    {
        let mut st = tx.prepare(
            "INSERT INTO alert_log(at, appid, name, kind, discount, price, currency)
             VALUES(?1,?2,?3,?4,?5,?6,?7)",
        )?;
        for a in alerts {
            st.execute(params![
                at,
                a.appid,
                a.name,
                kind_str(a.kind),
                a.discount,
                a.price,
                a.currency
            ])?;
        }
    }
    tx.execute(
        "DELETE FROM alert_log WHERE id NOT IN (SELECT id FROM alert_log ORDER BY id DESC LIMIT ?1)",
        [LOG_KEEP],
    )?;
    tx.commit()?;
    Ok(())
}

/// The history, newest first (same order inside one check as its notification).
pub fn alert_log(db: &Db) -> AppResult<Vec<LoggedAlert>> {
    let conn = db.conn.lock().unwrap();
    let mut st = conn.prepare(
        "SELECT at, appid, name, kind, discount, price, currency FROM alert_log ORDER BY at DESC, id ASC",
    )?;
    let mut out = Vec::new();
    for row in st.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, u32>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, u32>(4)?,
            r.get::<_, i64>(5)?,
            r.get::<_, String>(6)?,
        ))
    })? {
        let (at, appid, name, kind, discount, price, currency) = row?;
        let kind = match kind.as_str() {
            "low" => AlertKind::Low,
            _ => AlertKind::Sale,
        };
        out.push(LoggedAlert {
            at,
            alert: Alert {
                appid,
                name,
                kind,
                discount,
                price,
                currency,
            },
        });
    }
    Ok(out)
}

pub fn clear_alert_log(db: &Db) -> AppResult<()> {
    db.conn
        .lock()
        .unwrap()
        .execute("DELETE FROM alert_log", [])?;
    Ok(())
}

fn load_prev(db: &Db) -> AppResult<HashMap<u32, Prev>> {
    let conn = db.conn.lock().unwrap();
    let mut st =
        conn.prepare("SELECT appid, discount, final, currency, low_notified FROM watch_state")?;
    let rows = st
        .query_map([], |r| {
            Ok((
                r.get::<_, u32>(0)?,
                Prev {
                    discount: r.get(1)?,
                    final_: r.get(2)?,
                    currency: r.get(3)?,
                    low_notified: r.get::<_, i64>(4)? != 0,
                },
            ))
        })?
        .collect::<Result<HashMap<_, _>, _>>()?;
    Ok(rows)
}

fn store_prev(db: &Db, states: &[(u32, Prev)]) -> AppResult<()> {
    let mut conn = db.conn.lock().unwrap();
    let tx = conn.transaction()?;
    {
        let mut st = tx.prepare(
            "INSERT INTO watch_state(appid, discount, final, currency, low_notified)
             VALUES(?1,?2,?3,?4,?5) ON CONFLICT(appid) DO UPDATE SET discount=excluded.discount,
             final=excluded.final, currency=excluded.currency, low_notified=excluded.low_notified",
        )?;
        for (id, s) in states {
            st.execute(params![
                id,
                s.discount,
                s.final_,
                s.currency,
                s.low_notified as i64
            ])?;
        }
    }
    tx.commit()?;
    Ok(())
}

pub fn interval_hours(db: &Db) -> AppResult<u32> {
    Ok(db
        .get_setting(INTERVAL_SETTING)?
        .and_then(|h| h.parse().ok())
        .filter(|h| HOURS.contains(h))
        .unwrap_or(DEFAULT_HOURS))
}
/// On unless the user turned it off.
pub fn flag(db: &Db, key: &str) -> bool {
    db.get_setting(key).ok().flatten().as_deref() != Some("0")
}
pub fn notify_enabled(db: &Db) -> bool {
    flag(db, NOTIFY_SETTING)
}
pub fn save_settings(db: &Db, hours: u32, notify: bool, keep_in_tray: bool) -> AppResult<()> {
    if !HOURS.contains(&hours) {
        return Err(AppError::InvalidInput);
    }
    db.set_setting(INTERVAL_SETTING, &hours.to_string())?;
    db.set_setting(NOTIFY_SETTING, if notify { "1" } else { "0" })?;
    db.set_setting(TRAY_SETTING, if keep_in_tray { "1" } else { "0" })
}
pub fn last_summary(db: &Db) -> AppResult<Option<CheckSummary>> {
    Ok(db
        .get_setting(LAST_SETTING)?
        .and_then(|s| serde_json::from_str(&s).ok()))
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// When the next check is due: after the interval, or 30 min after a check where anything failed.
pub fn next_due(last: Option<&CheckSummary>, hours: u32) -> i64 {
    match last {
        None => 0,
        // Anything failed: retry soon (prices fetched in the last hour are reused, so it's cheap).
        Some(s) if s.error.is_some() => s.at + RETRY_AFTER_FAILURE.min(i64::from(hours) * 3600),
        Some(s) => s.at + i64::from(hours) * 3600,
    }
}

#[derive(Default)]
pub struct WatchState {
    running: AtomicBool,
}
impl WatchState {
    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Acquire)
    }
}
struct Running<'a>(&'a AtomicBool);
impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

async fn check(app: &AppHandle) -> CheckSummary {
    let db = app.state::<Db>();
    let mut s = CheckSummary {
        at: now(),
        ..Default::default()
    };
    if let Err(e) = check_into(app, &db, &mut s).await {
        s.error = Some(e.to_string());
    }
    s
}

fn empty_reason(has_account: bool) -> &'static str {
    if has_account {
        "nothingToWatch"
    } else {
        "noAccount"
    }
}

async fn check_into(app: &AppHandle, db: &Db, s: &mut CheckSummary) -> AppResult<()> {
    let steam = app.state::<Steam>();
    let cc = db.get_setting("region")?.unwrap_or_else(|| "us".into());
    let lang = db
        .get_setting(LANG_SETTING)?
        .filter(|l| l == "english" || l == "brazilian")
        .unwrap_or_else(|| "english".into());
    let mut ids: Vec<u32> = db
        .cache_get_aged(DLC_KEY)?
        .and_then(|(v, _)| serde_json::from_str(&v).ok())
        .unwrap_or_default();
    let mut errors = Vec::new();
    let steam_id = db.get_setting("steam_id")?;
    let has_account = steam_id.is_some();
    if let Some(steamid) = steam_id {
        match steam.wishlist(db, &steamid).await {
            Ok(w) => ids.extend(w),
            Err(e) => errors.push(format!("wishlist: {e}")),
        }
    }
    ids.sort_unstable();
    ids.dedup();
    if ids.is_empty() {
        s.error = errors.into_iter().next();
        if s.error.is_none() {
            s.empty = Some(empty_reason(has_account).into());
        }
        return Ok(());
    }
    let found = steam
        .items_details(db, &ids, &cc, &lang, PRICE_AGE, |_, _| {})
        .await?;
    s.failed = found.failed.len() as u32;
    // A failed batch keeps its last known price: never judge an item on it.
    let failed: HashSet<u32> = found.failed.iter().copied().collect();
    let fresh: Vec<&AppDetails> = found
        .items
        .values()
        .filter(|d| !failed.contains(&d.appid))
        .collect();
    let prev = load_prev(db)?;
    // History only matters for items on sale that have not alerted "lowest" yet; the biggest
    // discounts first (and a stable order) when the quota cap applies.
    let mut on_sale: Vec<(u32, u32)> = fresh
        .iter()
        .filter_map(|d| Some((d.appid, d.price.as_ref()?.discount_percent)))
        .filter(|&(id, disc)| disc > 0 && prev.get(&id).is_none_or(|q| !q.low_notified))
        .collect();
    on_sale.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let lookups: Vec<u32> = on_sale
        .into_iter()
        .take(MAX_LOW_LOOKUPS)
        .map(|(id, _)| id)
        .collect();
    let mut lows = HashMap::new();
    if !lookups.is_empty()
        && let Some(key) = secrets::get(secrets::GGDEALS_KEY)?
    {
        match app.state::<GgDeals>().prices(db, &key, &lookups, &cc).await {
            Ok(m) => lows = m,
            Err(e) => errors.push(e.to_string()),
        }
    }
    let mut states = Vec::new();
    for d in fresh {
        let Some(p) = &d.price else { continue };
        s.checked += 1;
        let low = lows
            .get(&d.appid)
            .and_then(|g| g.as_ref())
            .filter(|g| g.currency == p.currency)
            .and_then(|g| g.historical_retail);
        let (alert, next) = judge(prev.get(&d.appid), p, low);
        if let Some(kind) = alert {
            s.alerts.push(Alert {
                appid: d.appid,
                name: d.name.clone(),
                kind,
                discount: p.discount_percent,
                price: p.final_,
                currency: p.currency.clone(),
            });
        }
        states.push((d.appid, next));
    }
    store_prev(db, &states)?;
    if s.failed > 0 {
        errors.push(format!("steam: {} items not checked", s.failed));
    }
    // Lowest-ever first, then bigger discounts.
    s.alerts.sort_by(|a, b| {
        (b.kind == AlertKind::Low)
            .cmp(&(a.kind == AlertKind::Low))
            .then(b.discount.cmp(&a.discount))
    });
    if !errors.is_empty() {
        s.error = Some(errors.join("; "));
    }
    Ok(())
}

/// Runs one check unless one is already running; stores the summary, emits `price-alerts` (when
/// notifications are on and something changed) and `watch-updated`.
pub async fn run_and_emit(app: &AppHandle) -> AppResult<CheckSummary> {
    let state = app.state::<WatchState>();
    if state
        .running
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return Err(AppError::CheckInProgress);
    }
    let _guard = Running(&state.running);
    let _ = app.emit("watch-updated", ());
    let summary = check(app).await;
    let db = app.state::<Db>();
    db.set_setting(LAST_SETTING, &serde_json::to_string(&summary)?)?;
    // The history is a convenience: failing to write it must not lose the summary or the alert.
    if let Err(e) = log_alerts(&db, summary.at, &summary.alerts) {
        eprintln!("could not add alerts to the history: {e}");
    }
    if !summary.alerts.is_empty() && notify_enabled(&db) {
        let _ = app.emit("price-alerts", &summary.alerts);
    }
    drop(_guard);
    let _ = app.emit("watch-updated", ());
    Ok(summary)
}

/// The periodic loop, started once at app setup.
pub fn spawn(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(STARTUP_DELAY).await;
        loop {
            let db = app.state::<Db>();
            let hours = interval_hours(&db).unwrap_or(DEFAULT_HOURS);
            let due = next_due(last_summary(&db).ok().flatten().as_ref(), hours);
            let wait = due - now();
            if wait > 0 {
                tokio::time::sleep(Duration::from_secs(wait.min(MAX_SLEEP) as u64)).await;
                continue;
            }
            // A scan uses the same Steam rate limit; wait for it to finish.
            if app.state::<ScanState>().is_running() {
                tokio::time::sleep(BUSY_RETRY).await;
                continue;
            }
            if let Err(e) = run_and_emit(&app).await {
                eprintln!("price check skipped: {e}");
                tokio::time::sleep(BUSY_RETRY).await;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    fn price(discount: u32, final_: i64) -> Price {
        Price {
            currency: "BRL".into(),
            initial: 10000,
            final_,
            discount_percent: discount,
        }
    }
    fn prev(discount: u32, low_notified: bool) -> Prev {
        Prev {
            discount,
            final_: 10000,
            currency: "BRL".into(),
            low_notified,
        }
    }

    #[test]
    fn first_sighting_is_a_silent_baseline() {
        // On sale but history not looked up: the running sale never alerts "lowest" later.
        assert!(judge(None, &price(50, 5000), None).1.low_notified);
        assert!(!judge(None, &price(50, 5000), Some(4000)).1.low_notified);
        assert!(!judge(None, &price(0, 10000), None).1.low_notified);
        let (a, n) = judge(None, &price(50, 5000), Some(5000));
        assert_eq!(a, None);
        assert!(
            n.low_notified,
            "already at its low: no alert later for this sale"
        );
        let (a, _) = judge(Some(&prev(0, false)), &price(50, 5000), None);
        assert_eq!(a, Some(AlertKind::Sale));
    }

    #[test]
    fn alert_history_keeps_newest_first_and_trims() {
        let db = Db::open_in_memory().unwrap();
        let a = |appid: u32, kind| Alert {
            appid,
            name: format!("Game {appid}"),
            kind,
            discount: 50,
            price: 1990,
            currency: "BRL".into(),
        };
        log_alerts(&db, 100, &[a(1, AlertKind::Low), a(2, AlertKind::Sale)]).unwrap();
        log_alerts(&db, 200, &[a(3, AlertKind::Sale)]).unwrap();
        log_alerts(&db, 300, &[]).unwrap();
        let log = alert_log(&db).unwrap();
        let ids: Vec<(i64, u32)> = log.iter().map(|l| (l.at, l.alert.appid)).collect();
        assert_eq!(ids, vec![(200, 3), (100, 1), (100, 2)]);
        assert_eq!(log[1].alert, a(1, AlertKind::Low));
        let many: Vec<Alert> = (0..LOG_KEEP as u32 + 5)
            .map(|i| a(i, AlertKind::Sale))
            .collect();
        log_alerts(&db, 400, &many).unwrap();
        let log = alert_log(&db).unwrap();
        assert_eq!(log.len() as i64, LOG_KEEP);
        // The oldest went first; the last check is kept whole, in its own order.
        assert_eq!(log[0].alert.appid, 5);
        clear_alert_log(&db).unwrap();
        assert!(alert_log(&db).unwrap().is_empty());
    }

    #[test]
    fn sale_alerts_when_discount_appears_or_grows_only() {
        assert_eq!(judge(Some(&prev(0, false)), &price(0, 10000), None).0, None);
        assert_eq!(
            judge(Some(&prev(20, false)), &price(40, 6000), None).0,
            Some(AlertKind::Sale)
        );
        assert_eq!(
            judge(Some(&prev(40, false)), &price(40, 6000), None).0,
            None
        );
        assert_eq!(
            judge(Some(&prev(40, false)), &price(20, 8000), None).0,
            None
        );
    }

    #[test]
    fn lowest_ever_alerts_once_per_sale() {
        let (a, n) = judge(Some(&prev(0, false)), &price(75, 2500), Some(2500));
        assert_eq!(a, Some(AlertKind::Low));
        assert!(n.low_notified);
        let (a, n) = judge(Some(&n), &price(75, 2500), Some(2500));
        assert_eq!(a, None);
        assert!(n.low_notified);
        // Not looked up this time (None): the flag is kept while on sale.
        let (_, n) = judge(Some(&n), &price(75, 2500), None);
        assert!(n.low_notified);
        // Sale over: the flag resets, so the next sale may alert again.
        let (_, n) = judge(Some(&n), &price(0, 10000), None);
        assert!(!n.low_notified);
        assert_eq!(
            judge(Some(&n), &price(75, 2500), Some(2500)).0,
            Some(AlertKind::Low)
        );
    }

    #[test]
    fn above_history_is_only_a_sale_and_currency_change_is_a_baseline() {
        assert_eq!(
            judge(Some(&prev(0, false)), &price(10, 9000), Some(5000)).0,
            Some(AlertKind::Sale)
        );
        let mut usd = prev(0, false);
        usd.currency = "USD".into();
        assert_eq!(judge(Some(&usd), &price(50, 5000), Some(5000)).0, None);
    }

    #[test]
    fn state_roundtrip_and_settings() {
        let db = Db::open_in_memory().unwrap();
        store_prev(&db, &[(7, prev(30, true))]).unwrap();
        store_prev(&db, &[(7, prev(10, false))]).unwrap();
        assert_eq!(load_prev(&db).unwrap()[&7], prev(10, false));
        assert_eq!(interval_hours(&db).unwrap(), 6);
        assert!(notify_enabled(&db) && flag(&db, TRAY_SETTING));
        save_settings(&db, 12, false, false).unwrap();
        assert_eq!(interval_hours(&db).unwrap(), 12);
        assert!(!notify_enabled(&db) && !flag(&db, TRAY_SETTING));
        assert!(save_settings(&db, 5, true, true).is_err());
    }

    #[test]
    fn due_time() {
        assert_eq!(next_due(None, 6), 0);
        let ok = CheckSummary {
            at: 1000,
            checked: 3,
            ..Default::default()
        };
        assert_eq!(next_due(Some(&ok), 6), 1000 + 6 * 3600);
        let failed = CheckSummary {
            at: 1000,
            error: Some("x".into()),
            ..Default::default()
        };
        assert_eq!(next_due(Some(&failed), 6), 1000 + RETRY_AFTER_FAILURE);
        let partial = CheckSummary {
            at: 1000,
            checked: 50,
            error: Some("wishlist".into()),
            ..Default::default()
        };
        assert_eq!(next_due(Some(&partial), 6), 1000 + RETRY_AFTER_FAILURE);
    }
}
