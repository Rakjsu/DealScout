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
        ggdeals::{GgDeals, GgPrices},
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
const CHEAPER_SETTING: &str = "cheaper_pct";
pub const DEFAULT_HOURS: u32 = 6;
pub const HOURS: [u32; 4] = [3, 6, 12, 24];
/// Prices younger than this are reused (a page just loaded them).
const PRICE_AGE: i64 = 3600;

/// Price cache age accepted by a check: `fresh` (the "update prices" button) refetches all.
fn price_age(fresh: bool) -> i64 {
    if fresh { 0 } else { PRICE_AGE }
}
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
    /// "Cheaper outside Steam" state: None = never judged, Some(0) = not cheaper, Some(n) = cheaper by n%.
    pub cheaper: Option<u32>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum AlertKind {
    Sale,
    Low,
    /// An official store outside Steam is at least the chosen percent cheaper than Steam.
    Cheaper,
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
    /// Cheaper alerts only: the Steam price (final cents, same currency) it is compared with.
    #[serde(default)]
    pub steam_price: Option<i64>,
    /// Cheaper alerts only: the GG.deals page of the item (https).
    #[serde(default)]
    pub url: Option<String>,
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
        // Not judged here: the caller fills it from judge_cheaper (None keeps the stored one).
        cheaper: prev.and_then(|q| q.cheaper),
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

/// Re-alert while still cheaper when the gap grew by at least this many percentage points.
const CHEAPER_REALERT: u32 = 10;
/// Allowed "cheaper outside Steam" thresholds in percent; 0 = off.
pub const CHEAPER_CHOICES: [u32; 5] = [0, 10, 20, 30, 50];
pub const DEFAULT_CHEAPER: u32 = 20;

/// How much cheaper (whole percent, floored) the cheapest official store is than Steam. None when
/// it cannot be told: no GG.deals data, no known offer, another currency or no Steam price.
/// Some(0) when Steam itself is the cheapest.
pub fn cheaper_percent(steam: &Price, gg: Option<&GgPrices>) -> Option<u32> {
    let gg = gg.filter(|g| g.currency == steam.currency)?;
    let retail = gg.current_retail?;
    if steam.final_ <= 0 {
        return None;
    }
    if retail >= steam.final_ {
        return Some(0);
    }
    let pct = (steam.final_ - retail).max(0) * 100 / steam.final_;
    Some(pct as u32)
}

/// Decides the "cheaper outside Steam" alert for one wishlist item. `prev` is the stored state
/// (None = never judged: only records a baseline, so the feature never floods on arrival).
/// Returns (alert percent, new state). Alerts when the gap reaches `threshold` after being below
/// it, or while above it when it grew by CHEAPER_REALERT points over the stored value. Without
/// usable GG.deals data (or with the feature off) the stored state is kept.
pub fn judge_cheaper(
    prev: Option<u32>,
    steam: &Price,
    gg: Option<&GgPrices>,
    threshold: u32,
) -> (Option<u32>, Option<u32>) {
    if threshold == 0 {
        return (None, prev);
    }
    let Some(now) = cheaper_percent(steam, gg) else {
        return (None, prev);
    };
    // The real percent is stored even below the threshold, so changing the setting later compares
    // against what was true, not against a flattened 0 (no flood when the threshold is lowered).
    let Some(old) = prev else {
        return (None, Some(now));
    };
    if now < threshold {
        return (None, Some(now));
    }
    if old < threshold || now >= old + CHEAPER_REALERT {
        return (Some(now), Some(now));
    }
    (None, Some(old))
}

/// Which wishlist ids join the GG.deals lookup for the "cheaper" check: fresh wishlist items with
/// a Steam price, not already in `have` (the on-sale lookups, which keep priority), in appid order,
/// at most `room`. Returns (ids to add, how many were left out).
pub fn cheaper_extra_ids(
    items: &[(u32, i64)],
    wishlist: &HashSet<u32>,
    have: &HashSet<u32>,
    room: usize,
) -> (Vec<u32>, usize) {
    let mut extra: Vec<u32> = items
        .iter()
        .filter(|&&(id, price)| price > 0 && wishlist.contains(&id) && !have.contains(&id))
        .map(|&(id, _)| id)
        .collect();
    extra.sort_unstable();
    extra.dedup();
    let dropped = extra.len().saturating_sub(room);
    extra.truncate(room);
    (extra, dropped)
}

/// Setting that holds the muted list (JSON array of `Muted`).
const MUTED_SETTING: &str = "muted";
/// Most entries the muted list keeps.
pub const MAX_MUTED: usize = 2000;
const MAX_MUTED_NAME: usize = 200;

/// A game or item whose background alerts are silenced (the name is only for display).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Muted {
    pub appid: u32,
    pub name: String,
}

pub fn muted_list(db: &Db) -> AppResult<Vec<Muted>> {
    let Some(raw) = db.get_setting(MUTED_SETTING)? else {
        return Ok(Vec::new());
    };
    Ok(serde_json::from_str(&raw).unwrap_or_else(|e| {
        eprintln!("muted list is damaged, treating it as empty: {e}");
        Vec::new()
    }))
}

/// Adds or removes one entry and returns the new list. Muting an already muted id only renames it.
pub fn set_muted(db: &Db, appid: u32, name: &str, muted: bool) -> AppResult<Vec<Muted>> {
    let name: String = name.trim().chars().take(MAX_MUTED_NAME).collect();
    if appid == 0 || (muted && name.is_empty()) {
        return Err(AppError::InvalidInput);
    }
    let mut list = muted_list(db)?;
    list.retain(|m| m.appid != appid);
    if muted {
        if list.len() >= MAX_MUTED {
            return Err(AppError::InvalidInput);
        }
        list.push(Muted { appid, name });
    }
    db.set_setting(MUTED_SETTING, &serde_json::to_string(&list)?)?;
    Ok(list)
}

/// An item is muted when its own id or its base game's id is in the set.
pub fn is_muted(muted: &HashSet<u32>, d: &AppDetails) -> bool {
    muted.contains(&d.appid) || d.parent.is_some_and(|p| muted.contains(&p))
}

/// The items a check may look up and alert on: everything except muted items.
pub fn audible<'a>(items: &[&'a AppDetails], muted: &HashSet<u32>) -> Vec<&'a AppDetails> {
    items
        .iter()
        .copied()
        .filter(|d| !is_muted(muted, d))
        .collect()
}

/// The stored state of a muted item after a check. No GG.deals lookup is made for it, so a running
/// sale counts as already seen and the "cheaper outside Steam" state is reset to "never judged":
/// the first check after unmuting then records a baseline instead of alerting on what changed
/// while it was muted.
pub fn silence_state(mut next: Prev, discount: u32) -> Prev {
    if discount > 0 {
        next.low_notified = true;
    }
    next.cheaper = None;
    next
}

/// The alerts of one item: none when it is muted (its state is still judged and stored by the
/// caller). `cheaper` is the "cheaper outside Steam" percent with the GG.deals data it came from.
pub fn item_alerts(
    d: &AppDetails,
    p: &Price,
    silent: bool,
    kind: Option<AlertKind>,
    cheaper: Option<(u32, &GgPrices)>,
) -> Vec<Alert> {
    let mut out = Vec::new();
    if silent {
        return out;
    }
    if let Some(kind) = kind {
        out.push(Alert {
            appid: d.appid,
            name: d.name.clone(),
            kind,
            discount: p.discount_percent,
            price: p.final_,
            currency: p.currency.clone(),
            steam_price: None,
            url: None,
        });
    }
    if let Some((pct, g)) = cheaper
        && let Some(retail) = g.current_retail
    {
        out.push(Alert {
            appid: d.appid,
            name: d.name.clone(),
            kind: AlertKind::Cheaper,
            discount: pct,
            price: retail,
            currency: g.currency.clone(),
            steam_price: Some(p.final_),
            url: Some(g.url.clone()).filter(|u| !u.is_empty()),
        });
    }
    out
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
        AlertKind::Cheaper => "cheaper",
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
            "INSERT INTO alert_log(at, appid, name, kind, discount, price, currency, steam_price, url)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
        )?;
        for a in alerts {
            st.execute(params![
                at,
                a.appid,
                a.name,
                kind_str(a.kind),
                a.discount,
                a.price,
                a.currency,
                a.steam_price,
                a.url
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
        "SELECT at, appid, name, kind, discount, price, currency, steam_price, url FROM alert_log ORDER BY at DESC, id ASC",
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
            r.get::<_, Option<i64>>(7)?,
            r.get::<_, Option<String>>(8)?,
        ))
    })? {
        let (at, appid, name, kind, discount, price, currency, steam_price, url) = row?;
        let kind = match kind.as_str() {
            "low" => AlertKind::Low,
            "cheaper" => AlertKind::Cheaper,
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
                steam_price,
                url,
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
    let mut st = conn.prepare(
        "SELECT appid, discount, final, currency, low_notified, cheaper_pct FROM watch_state",
    )?;
    let rows = st
        .query_map([], |r| {
            Ok((
                r.get::<_, u32>(0)?,
                Prev {
                    discount: r.get(1)?,
                    final_: r.get(2)?,
                    currency: r.get(3)?,
                    low_notified: r.get::<_, i64>(4)? != 0,
                    cheaper: r.get::<_, Option<u32>>(5)?,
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
            "INSERT INTO watch_state(appid, discount, final, currency, low_notified, cheaper_pct)
             VALUES(?1,?2,?3,?4,?5,?6) ON CONFLICT(appid) DO UPDATE SET discount=excluded.discount,
             final=excluded.final, currency=excluded.currency, low_notified=excluded.low_notified,
             cheaper_pct=COALESCE(excluded.cheaper_pct, watch_state.cheaper_pct)",
        )?;
        for (id, s) in states {
            st.execute(params![
                id,
                s.discount,
                s.final_,
                s.currency,
                s.low_notified as i64,
                s.cheaper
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
/// The "cheaper outside Steam" threshold in percent (0 = off).
pub fn cheaper_pct(db: &Db) -> u32 {
    db.get_setting(CHEAPER_SETTING)
        .ok()
        .flatten()
        .and_then(|h| h.parse().ok())
        .filter(|h| CHEAPER_CHOICES.contains(h))
        .unwrap_or(DEFAULT_CHEAPER)
}
pub fn save_settings(
    db: &Db,
    hours: u32,
    notify: bool,
    keep_in_tray: bool,
    cheaper: u32,
) -> AppResult<()> {
    if !HOURS.contains(&hours) || !CHEAPER_CHOICES.contains(&cheaper) {
        return Err(AppError::InvalidInput);
    }
    db.set_setting(CHEAPER_SETTING, &cheaper.to_string())?;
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

async fn check(app: &AppHandle, fresh: bool) -> CheckSummary {
    let db = app.state::<Db>();
    let mut s = CheckSummary {
        at: now(),
        ..Default::default()
    };
    if let Err(e) = check_into(app, &db, &mut s, fresh).await {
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

async fn check_into(app: &AppHandle, db: &Db, s: &mut CheckSummary, fresh: bool) -> AppResult<()> {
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
    let mut wishlist: HashSet<u32> = HashSet::new();
    if let Some(steamid) = steam_id {
        match steam.wishlist(db, &steamid, fresh).await {
            Ok(w) => {
                wishlist.extend(w.iter().copied());
                ids.extend(w)
            }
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
        .items_details(db, &ids, &cc, &lang, price_age(fresh), |_, _| {})
        .await?;
    s.failed = found.failed.len() as u32;
    // A failed batch keeps its last known price: never judge an item on it.
    let failed: HashSet<u32> = found.failed.iter().copied().collect();
    let fresh: Vec<&AppDetails> = found
        .items
        .values()
        .filter(|d| !failed.contains(&d.appid))
        .collect();
    crate::sources::steam::record_history(db, fresh.iter().copied());
    let prev = load_prev(db)?;
    // Muted items are still judged and stored (unmuting must not fire stale alerts) but raise no
    // alerts and stay out of the GG.deals lookups.
    let muted: HashSet<u32> = muted_list(db)?.into_iter().map(|m| m.appid).collect();
    // History only matters for items on sale that have not alerted "lowest" yet; the biggest
    // discounts first (and a stable order) when the quota cap applies.
    let mut on_sale: Vec<(u32, u32)> = audible(&fresh, &muted)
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
    let gg_key = secrets::get(secrets::GGDEALS_KEY)?;
    let threshold = cheaper_pct(db);
    let mut extra_lookups: Vec<u32> = Vec::new();
    if threshold > 0 && gg_key.is_some() {
        // Wishlist items with a Steam price are also compared with other official stores; the
        // on-sale lookups above keep priority when the quota cap applies.
        let have: HashSet<u32> = lookups.iter().copied().collect();
        let items: Vec<(u32, i64)> = audible(&fresh, &muted)
            .iter()
            .filter_map(|d| Some((d.appid, d.price.as_ref()?.final_)))
            .collect();
        let room = MAX_LOW_LOOKUPS.saturating_sub(lookups.len());
        let (extra, dropped) = cheaper_extra_ids(&items, &wishlist, &have, room);
        if dropped > 0 {
            eprintln!(
                "price check: {dropped} wishlist items left out of the GG.deals lookup (cap {MAX_LOW_LOOKUPS})"
            );
        }
        extra_lookups = extra;
    }
    let mut lows = HashMap::new();
    // Two separate lookups: a failure in the extra wishlist part must not drop the lowest-ever
    // data of the on-sale items (they are cached for 6h, so the second call is cheap on retry).
    if let Some(key) = &gg_key {
        for ids in [&lookups, &extra_lookups] {
            if ids.is_empty() {
                continue;
            }
            match app
                .state::<GgDeals>()
                .prices(db, key, ids, &cc, false)
                .await
            {
                Ok(m) => lows.extend(m),
                Err(e) => errors.push(e.to_string()),
            }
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
        let silent = is_muted(&muted, d);
        let (alert, mut next) = judge(prev.get(&d.appid), p, low);
        let mut cheaper_alert = None;
        let gg = lows.get(&d.appid).and_then(|g| g.as_ref());
        if silent {
            next = silence_state(next, p.discount_percent);
        } else if wishlist.contains(&d.appid) {
            let (cheaper, state) = judge_cheaper(next.cheaper, p, gg, threshold);
            next.cheaper = state;
            cheaper_alert = cheaper.zip(gg);
        }
        s.alerts
            .extend(item_alerts(d, p, silent, alert, cheaper_alert));
        states.push((d.appid, next));
    }
    store_prev(db, &states)?;
    if s.failed > 0 {
        errors.push(format!("steam: {} items not checked", s.failed));
    }
    // Lowest-ever first, then cheaper-outside-Steam, then sales; bigger discounts first inside a
    // kind, appid last so the order is the same on every run.
    let rank = |k: AlertKind| match k {
        AlertKind::Low => 0,
        AlertKind::Cheaper => 1,
        AlertKind::Sale => 2,
    };
    s.alerts.sort_by(|a, b| {
        rank(a.kind)
            .cmp(&rank(b.kind))
            .then(b.discount.cmp(&a.discount))
            .then(a.appid.cmp(&b.appid))
    });
    if !errors.is_empty() {
        s.error = Some(errors.join("; "));
    }
    Ok(())
}

/// Runs one check unless one is already running; stores the summary, emits `price-alerts` (when
/// notifications are on and something changed) and `watch-updated`.
pub async fn run_and_emit(app: &AppHandle, fresh: bool) -> AppResult<CheckSummary> {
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
    let summary = check(app, fresh).await;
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
            if let Err(e) = run_and_emit(&app, false).await {
                eprintln!("price check skipped: {e}");
                tokio::time::sleep(BUSY_RETRY).await;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn details(appid: u32, parent: Option<u32>) -> AppDetails {
        AppDetails {
            appid,
            name: format!("Item {appid}"),
            kind: "dlc".into(),
            is_free: false,
            dlc: vec![],
            price: None,
            header_image: None,
            parent,
            region_locked: false,
        }
    }

    #[test]
    fn muting_a_base_game_mutes_its_dlcs() {
        let set: HashSet<u32> = [10].into_iter().collect();
        assert!(is_muted(&set, &details(10, None)));
        assert!(is_muted(&set, &details(11, Some(10))));
        assert!(!is_muted(&set, &details(12, Some(99))));
        assert!(!is_muted(&set, &details(13, None)));
    }

    #[test]
    fn muted_items_leave_the_lookups() {
        let (a, b, c) = (details(1, None), details(2, Some(10)), details(3, None));
        let all = [&a, &b, &c];
        let muted: HashSet<u32> = [10].into_iter().collect();
        let ids: Vec<u32> = audible(&all, &muted).iter().map(|d| d.appid).collect();
        assert_eq!(ids, vec![1, 3]);
    }

    #[test]
    fn silence_state_marks_the_sale_seen_and_resets_cheaper() {
        let prev = Prev {
            discount: 50,
            final_: 500,
            currency: "BRL".into(),
            low_notified: false,
            cheaper: Some(5),
        };
        let s = silence_state(prev.clone(), 50);
        assert!(s.low_notified);
        assert_eq!(s.cheaper, None);
        // Not on sale: low_notified is left alone.
        assert!(!silence_state(prev, 0).low_notified);
        // After unmuting, a big gap only records a baseline.
        let (alert, state) = judge_cheaper(None, &price(0, 5000), None, 20);
        assert_eq!((alert, state), (None, None));
    }

    #[test]
    fn muted_items_raise_no_alerts() {
        let d = details(11, Some(10));
        let p = price(50, 5000);
        let gg = GgPrices {
            title: "T".into(),
            url: "https://gg.deals/x".into(),
            currency: "BRL".into(),
            current_retail: Some(3000),
            current_keyshops: None,
            historical_retail: None,
            historical_keyshops: None,
        };
        let loud = item_alerts(&d, &p, false, Some(AlertKind::Sale), Some((40, &gg)));
        assert_eq!(loud.len(), 2);
        assert!(item_alerts(&d, &p, true, Some(AlertKind::Sale), Some((40, &gg))).is_empty());
    }

    #[test]
    fn muted_list_roundtrip_and_validation() {
        let db = Db::open_in_memory().unwrap();
        assert!(muted_list(&db).unwrap().is_empty());
        let l = set_muted(&db, 7, "  Game  ", true).unwrap();
        assert_eq!(
            l,
            vec![Muted {
                appid: 7,
                name: "Game".into()
            }]
        );
        // Muting again renames, never duplicates.
        assert_eq!(set_muted(&db, 7, "Game 2", true).unwrap().len(), 1);
        assert!(set_muted(&db, 0, "x", true).is_err());
        assert!(set_muted(&db, 8, "   ", true).is_err());
        let long = "a".repeat(500);
        let l = set_muted(&db, 9, &long, true).unwrap();
        assert_eq!(l.iter().find(|m| m.appid == 9).unwrap().name.len(), 200);
        assert_eq!(set_muted(&db, 7, "", false).unwrap().len(), 1);
        assert_eq!(muted_list(&db).unwrap().len(), 1);
    }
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
            cheaper: None,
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
            steam_price: None,
            url: None,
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
        save_settings(&db, 12, false, false, 30).unwrap();
        assert_eq!(interval_hours(&db).unwrap(), 12);
        assert!(!notify_enabled(&db) && !flag(&db, TRAY_SETTING));
        assert!(save_settings(&db, 5, true, true, 20).is_err());
        assert!(save_settings(&db, 6, true, true, 15).is_err());
        assert_eq!(cheaper_pct(&db), 30, "a refused save changes nothing");
    }

    fn gg(currency: &str, retail: Option<i64>) -> GgPrices {
        GgPrices {
            title: "G".into(),
            url: "https://gg.deals/game/g/".into(),
            currency: currency.into(),
            current_retail: retail,
            current_keyshops: None,
            historical_retail: None,
            historical_keyshops: None,
        }
    }
    /// Steam at 100.00 BRL; the store price decides the gap.
    fn cheaper_now(prev: Option<u32>, retail: i64, threshold: u32) -> (Option<u32>, Option<u32>) {
        judge_cheaper(
            prev,
            &price(0, 10000),
            Some(&gg("BRL", Some(retail))),
            threshold,
        )
    }

    #[test]
    fn cheaper_percent_is_floored_and_needs_same_currency() {
        let steam = price(0, 10000);
        assert_eq!(
            cheaper_percent(&steam, Some(&gg("BRL", Some(7001)))),
            Some(29)
        );
        assert_eq!(
            cheaper_percent(&steam, Some(&gg("BRL", Some(7000)))),
            Some(30)
        );
        assert_eq!(cheaper_percent(&steam, Some(&gg("USD", Some(100)))), None);
        assert_eq!(cheaper_percent(&steam, Some(&gg("BRL", None))), None);
        assert_eq!(cheaper_percent(&steam, None), None);
        assert_eq!(
            cheaper_percent(&price(0, 0), Some(&gg("BRL", Some(0)))),
            None
        );
        // Steam itself is the cheapest (or tied): not cheaper.
        assert_eq!(
            cheaper_percent(&steam, Some(&gg("BRL", Some(10000)))),
            Some(0)
        );
        assert_eq!(
            cheaper_percent(&steam, Some(&gg("BRL", Some(12000)))),
            Some(0)
        );
    }

    #[test]
    fn cheaper_first_sighting_is_a_baseline_never_an_alert() {
        assert_eq!(cheaper_now(None, 5000, 20), (None, Some(50)));
        assert_eq!(cheaper_now(None, 9500, 20), (None, Some(5)));
    }

    #[test]
    fn cheaper_alerts_when_crossing_the_threshold() {
        assert_eq!(cheaper_now(Some(0), 7500, 20), (Some(25), Some(25)));
        assert_eq!(cheaper_now(Some(0), 8000, 20), (Some(20), Some(20)));
        assert_eq!(cheaper_now(Some(0), 8100, 20), (None, Some(19)));
    }

    #[test]
    fn cheaper_does_not_repeat_but_realerts_when_it_grows_by_ten_points() {
        assert_eq!(cheaper_now(Some(25), 7500, 20), (None, Some(25)));
        assert_eq!(cheaper_now(Some(25), 7000, 20), (None, Some(25)));
        assert_eq!(cheaper_now(Some(25), 6500, 20), (Some(35), Some(35)));
        // Dipping but still above the threshold keeps the stored value.
        assert_eq!(cheaper_now(Some(40), 7800, 20), (None, Some(40)));
    }

    #[test]
    fn cheaper_resets_below_the_threshold_and_alerts_again() {
        let (a, state) = cheaper_now(Some(30), 9500, 20);
        assert_eq!((a, state), (None, Some(5)));
        assert_eq!(cheaper_now(state, 7000, 20), (Some(30), Some(30)));
        // Steam became the cheapest: reset as well.
        assert_eq!(cheaper_now(Some(30), 10000, 20), (None, Some(0)));
    }

    #[test]
    fn lowering_the_threshold_does_not_flood_alerts() {
        // Judged at threshold 50 with a 30% gap: the real percent is stored.
        let (a, state) = cheaper_now(Some(30), 7000, 50);
        assert_eq!((a, state), (None, Some(30)));
        // Threshold lowered to 20: already that cheaper, no alert without a real change.
        assert_eq!(cheaper_now(state, 7000, 20), (None, Some(30)));
        // A first judgement below the threshold also keeps the real value.
        assert_eq!(cheaper_now(None, 7000, 50), (None, Some(30)));
        // Raising the threshold: crossing it later still alerts.
        assert_eq!(cheaper_now(Some(30), 4000, 50), (Some(60), Some(60)));
    }

    #[test]
    fn cheaper_lookup_ids_dedupe_cap_and_wishlist_gate() {
        let wishlist: HashSet<u32> = [1, 2, 3, 4, 5].into();
        let have: HashSet<u32> = [2].into();
        // 9 is not in the wishlist (DLC only), 3 has no price, 2 is already looked up.
        let items = [
            (5, 100),
            (1, 100),
            (2, 100),
            (3, 0),
            (9, 100),
            (4, 100),
            (1, 100),
        ];
        assert_eq!(
            cheaper_extra_ids(&items, &wishlist, &have, 10),
            (vec![1, 4, 5], 0)
        );
        // Cap: the lowest appids stay, the rest is counted as dropped.
        assert_eq!(
            cheaper_extra_ids(&items, &wishlist, &have, 2),
            (vec![1, 4], 1)
        );
        assert_eq!(cheaper_extra_ids(&items, &wishlist, &have, 0), (vec![], 3));
    }

    #[test]
    fn cheaper_keeps_state_without_usable_data_and_is_off_at_zero() {
        let steam = price(0, 10000);
        assert_eq!(judge_cheaper(Some(30), &steam, None, 20), (None, Some(30)));
        assert_eq!(judge_cheaper(None, &steam, None, 20), (None, None));
        let none = gg("BRL", None);
        assert_eq!(
            judge_cheaper(Some(30), &steam, Some(&none), 20),
            (None, Some(30))
        );
        let usd = gg("USD", Some(10));
        assert_eq!(
            judge_cheaper(Some(0), &steam, Some(&usd), 20),
            (None, Some(0))
        );
        assert_eq!(cheaper_now(Some(0), 1000, 0), (None, Some(0)));
        assert_eq!(cheaper_now(None, 1000, 0), (None, None));
    }

    #[test]
    fn cheaper_state_roundtrips_and_is_kept_for_items_not_judged() {
        let db = Db::open_in_memory().unwrap();
        let mut p = prev(10, false);
        p.cheaper = Some(35);
        store_prev(&db, &[(7, p.clone()), (8, prev(0, false))]).unwrap();
        let loaded = load_prev(&db).unwrap();
        assert_eq!(loaded[&7].cheaper, Some(35));
        assert_eq!(loaded[&8].cheaper, None, "never judged stays NULL");
        // A later check that did not judge the item (cheaper None) must not erase the state.
        let mut again = prev(20, true);
        again.cheaper = None;
        store_prev(&db, &[(7, again)]).unwrap();
        let loaded = load_prev(&db).unwrap();
        assert_eq!(loaded[&7].cheaper, Some(35));
        assert_eq!(loaded[&7].discount, 20);
        // Judged again: replaced, including a reset to 0.
        let mut reset = prev(20, true);
        reset.cheaper = Some(0);
        store_prev(&db, &[(7, reset)]).unwrap();
        assert_eq!(load_prev(&db).unwrap()[&7].cheaper, Some(0));
    }

    #[test]
    fn judge_carries_the_stored_cheaper_state() {
        let mut p = prev(0, false);
        p.cheaper = Some(25);
        assert_eq!(judge(Some(&p), &price(0, 10000), None).1.cheaper, Some(25));
        assert_eq!(judge(None, &price(0, 10000), None).1.cheaper, None);
    }

    #[test]
    fn cheaper_alerts_round_trip_through_the_history() {
        let db = Db::open_in_memory().unwrap();
        let cheaper = Alert {
            appid: 9,
            name: "Game 9".into(),
            kind: AlertKind::Cheaper,
            discount: 30,
            price: 7000,
            currency: "BRL".into(),
            steam_price: Some(10000),
            url: Some("https://gg.deals/game/g/".into()),
        };
        let sale = Alert {
            kind: AlertKind::Sale,
            steam_price: None,
            url: None,
            ..cheaper.clone()
        };
        log_alerts(&db, 100, &[cheaper.clone(), sale.clone()]).unwrap();
        let log = alert_log(&db).unwrap();
        assert_eq!(log[0].alert, cheaper);
        assert_eq!(log[1].alert, sale);
        let json = serde_json::to_value(&log[0]).unwrap();
        assert_eq!(json["kind"], "cheaper");
        assert_eq!(json["steamPrice"], 10000);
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
