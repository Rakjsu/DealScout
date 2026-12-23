//! Background price check (default every 6 h while the app or its tray icon runs): refreshes the
//! Steam price of the wishlist and of the missing DLCs found by the last scan, and reports items
//! that went on sale or reached their lowest price ever (GG.deals history). The notification text
//! is built by the UI (i18n); this module only emits `price-alerts`.
use crate::{
    db::Db,
    error::{AppError, AppResult, Code, ErrorInfo, Source},
    guard,
    scan::{GameBundle, ScanResult, ScanState},
    secrets,
    sources::{
        ggdeals::{GgDeals, GgPrices},
        steam::{AppDetails, Price, Steam, SteamBundle},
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
/// Seasonal-sale reminders (item 80): on unless the user turned it off. Decided by the front.
pub const SALES_NOTIFY_SETTING: &str = "notify_sales";
const LAST_SETTING: &str = "last_check";
const CHEAPER_SETTING: &str = "cheaper_pct";
/// Ordinary sales below this discount (percent) do not notify (item 81); 0 = every sale does.
const MIN_ALERT_SETTING: &str = "min_alert_discount";
/// Optional floor for missing DLCs only. Absent or invalid = "same as the list" (the general floor).
const MIN_DLC_ALERT_SETTING: &str = "min_dlc_alert_discount";
/// The first N items of the user's Steam wishlist order ignore the discount floor (item 82); 0 = off.
const TOP_PRIORITY_SETTING: &str = "top_priority_always";
/// Items set to "only lowest price ever" (JSON array of appids). Muted is the existing `muted` list.
const ONLY_LOW_SETTING: &str = "alert_only_low";
/// Setting holding the extra cost (percent) of buying outside Steam, e.g. IOF on a foreign card.
const EXTRA_COST_SETTING: &str = "extra_cost_pct";
pub const DEFAULT_HOURS: u32 = 6;
pub const HOURS: [u32; 4] = [3, 6, 12, 24];
/// Prices younger than this are reused (a page just loaded them).
const PRICE_AGE: i64 = 3600;

/// Price cache age accepted by a check: `fresh` (the "update prices" button) refetches all.
fn price_age(fresh: bool) -> i64 {
    if fresh { 0 } else { PRICE_AGE }
}
/// Seasonal-sale start check (item 94): this long after a sale starts (seconds), one extra check
/// runs so prices are not hours behind the start.
pub const SALE_CHECK_DELAY: i64 = 12 * 60;
/// A sale that started longer ago than this gets no extra check and no forced fresh prices.
const SALE_CHECK_WINDOW: i64 = 24 * 3600;
/// Most sale starts the front may send (the calendar has a handful of seasonal sales).
pub const MAX_SALE_STARTS: usize = 16;
/// Plausible Unix seconds of a sale start (2020-09-13 .. 2100-01-01).
const SALE_START_RANGE: std::ops::RangeInclusive<i64> = 1_600_000_000..=4_102_444_800;
/// GG.deals quota: history is looked up for at most this many on-sale items per check.
const MAX_LOW_LOOKUPS: usize = 500;
/// Of those, at most this many are kept for wishlist items waiting for the "cheaper outside Steam"
/// comparison (item 108); the on-sale candidates use the rest, and give back what they do not fill.
pub const WISH_RESERVE: usize = 100;
const STARTUP_DELAY: Duration = Duration::from_secs(90);
const RETRY_AFTER_FAILURE: i64 = 30 * 60;
/// `ErrorInfo.code` of a Steam rate-limit pause (see `AppError::SteamRateLimited`).
const RATE_LIMITED: &str = "steamRateLimited";
/// Setting holding the "checks are stalled" episode (JSON of `StallState`; no personal data).
const STALL_SETTING: &str = "stall_state";
/// Failed checks in a row (nothing priced) before the "can't check" notification.
pub const STALL_ERRORS: u32 = 3;
/// Without a new price for this long, a failing check raises the same notification.
pub const STALL_SECS: i64 = 24 * 3600;
/// Failures only count as a stuck period when they span at least this long (one retry after a
/// failure), so a flaky wake-up or a few manual clicks in a row never warn.
pub const STALL_MIN_SPAN: i64 = 30 * 60;
/// Seconds after the end of a Steam pause when the rescheduled check runs.
const RESUME_MARGIN: i64 = 5;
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
    /// A paid item is free right now (100% off a base price above zero); replaces the plain sale or
    /// lowest-price alert of the same check.
    Free,
    /// An official store outside Steam is at least the chosen percent cheaper than Steam.
    Cheaper,
    /// A Steam bundle completes a game for less than buying its missing items one by one.
    Bundle,
    /// A "coming soon" item was released (`price` 0 and an empty `currency` when it has no price yet).
    Released,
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
    /// Bundle alerts only: the bundle's name (`name` is then the game it completes, `price` what
    /// Steam charges for the missing items through the bundle, `steam_price` buying them separately
    /// and `discount` the saving in percent).
    #[serde(default)]
    pub bundle_name: Option<String>,
    /// Sale alerts only (item 88): the lowest price ever (GG.deals `historical_retail`, same
    /// currency, cents) when it is known and below the current price. None without the data.
    #[serde(default)]
    pub low_price: Option<i64>,
    /// Wishlist bundle alerts only (item 95): how many wishlist items the bundle holds (`name` is
    /// then the dearest of them). Not stored in the history.
    #[serde(default)]
    pub bundle_items: Option<u32>,
    /// Cheaper alerts only (item 111): Unix seconds when that GG.deals price was fetched, so the
    /// notification can say how old it is. Not stored in the history.
    #[serde(default)]
    pub outside_at: Option<i64>,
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
    pub error: Option<ErrorInfo>,
    /// Why there was nothing to check: "noAccount" (no SteamID saved) or "nothingToWatch" (empty
    /// wishlist and no scan yet). None when items were checked.
    #[serde(default)]
    pub empty: Option<String>,
    /// How many failures besides `error` (the first one) the check hit; `error` keeps one object.
    #[serde(default)]
    pub more_errors: u32,
    /// On-sale items whose lowest-price history was not looked up in this check (over the GG.deals
    /// budget; the rotation reaches them in later checks).
    #[serde(default)]
    pub unchecked_lows: u32,
    /// Wishlist items with a price left for the next checks' comparison with other stores (item
    /// 108; they take turns, oldest comparison first). 0 when none; None without a GG.deals key or
    /// with the alert off, and in older summaries.
    #[serde(default)]
    pub unchecked_wishes: Option<u32>,
    /// Priced, non-muted items with a discount in this check (the tray tooltip's "on sale"). None in
    /// summaries saved before this field existed, so the tooltip says nothing instead of "0".
    #[serde(default)]
    pub on_sale: Option<u32>,
    /// Of those, the ones at or below their lowest price ever (item 99): the lowest price the app
    /// knows (the same one the lists' "Lowest price ever" tag uses: the stored GG.deals / Augmented
    /// Steam answers) plus the lookups of this check, same rule as the tag (same currency, on sale).
    /// Items never looked up are in `low_unknown`, so this is a lower bound.
    #[serde(default)]
    pub at_low: Option<u32>,
    /// On-sale items with no known lowest price: never looked up (no stored answer at all). "Looked
    /// up and the source does not know it" is not unknown. None in older summaries.
    #[serde(default)]
    pub low_unknown: Option<u32>,
    /// When prices were last fetched: this check's `at` if it priced anything, else carried over from
    /// the previous summary (so a failed attempt does not look like fresh prices). None until a check
    /// priced something.
    #[serde(default)]
    pub price_at: Option<i64>,
    /// Consecutive checks that ended on a Steam pause (429); drives the back-off in `next_due`.
    #[serde(default)]
    pub throttled_in_a_row: u32,
    /// Priced, non-muted WISHLIST items with a discount in this check (item 94; `on_sale` also counts
    /// missing DLCs). None when the wishlist could not be read, and in summaries saved before this
    /// field existed.
    #[serde(default)]
    pub wishlist_on_sale: Option<u32>,
    /// Of the wishlist items on sale, the ones at their lowest price ever (same rule as `at_low`).
    /// None when the wishlist could not be read, and in older summaries.
    #[serde(default)]
    pub wishlist_at_low: Option<u32>,
    /// Wishlist items on sale with no known lowest price (same rule as `low_unknown`).
    #[serde(default)]
    pub wishlist_low_unknown: Option<u32>,
}

/// Decides the alert for one item and its new remembered state. First sighting (or a currency
/// change) only records a baseline, so turning the feature on never floods notifications. A sale
/// alerts when the discount appears or grows; "lowest ever" alerts once per sale.
#[cfg(test)]
pub fn judge(
    prev: Option<&Prev>,
    p: &Price,
    history_low: Option<i64>,
) -> (Option<AlertKind>, Prev) {
    judge_with(prev, p, history_low, false)
}

/// `judge` with one extra rule (item 77): when `announce_new` is set, an item never seen before
/// (no stored state at all, not merely another currency) that is on sale at its lowest price ever
/// alerts "lowest" once. A new item on an ordinary sale still only records the baseline.
pub fn judge_with(
    prev: Option<&Prev>,
    p: &Price,
    history_low: Option<i64>,
    announce_new: bool,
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
    let is_new = prev.is_none();
    let Some(prev) = prev.filter(|q| q.currency == p.currency) else {
        // A sale already running at the first sighting never alerts "lowest" again, even when its
        // history was not looked up this time (it would look new on a later check).
        next.low_notified = is_low || (on_sale && history_low.is_none());
        let alert = (is_new && announce_new && is_low).then_some(AlertKind::Low);
        return (alert, next);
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

/// Most "new item at its lowest price" alerts one check may raise; the rest only record the baseline.
pub const MAX_NEW_ALERTS: usize = 10;
/// Set to "1" by a restore from a backup older than a day (item 96): the first check that prices
/// anything only records the new state and raises no alert for discounts that already existed.
pub const QUIET_SETTING: &str = "quiet_next_check";
/// Setting written when the first successful baseline of this install exists.
pub const BASELINE_SETTING: &str = "baseline_done_at";

/// Allowance for the "new item at its lowest" alerts of one check.
#[derive(Debug)]
pub struct NewBudget {
    /// False before the install has a baseline (the very first check stays silent).
    pub enabled: bool,
    pub left: usize,
    /// New items at their lowest that were over the cap (silent, never re-alerted).
    pub dropped: u32,
}

impl NewBudget {
    pub fn new(enabled: bool, cap: usize) -> Self {
        Self {
            enabled,
            left: cap,
            dropped: 0,
        }
    }
}

/// `judge_with` under the per-check cap. Muted items (`silent`) never use the allowance.
pub fn judge_capped(
    prev: Option<&Prev>,
    p: &Price,
    history_low: Option<i64>,
    silent: bool,
    budget: &mut NewBudget,
) -> (Option<AlertKind>, Prev) {
    let announce = budget.enabled && !silent && budget.left > 0;
    let (alert, next) = judge_with(prev, p, history_low, announce);
    if prev.is_none() && budget.enabled && !silent {
        if alert.is_some() {
            budget.left -= 1;
        } else if !announce && p.discount_percent > 0 && history_low.is_some_and(|h| p.final_ <= h)
        {
            budget.dropped += 1;
        }
    }
    (alert, next)
}

/// A paid item that costs nothing right now: 100% off a base price above zero. Free-to-play items
/// (`is_free`) and items sold for 0 all along (initial 0) are not "free now".
pub fn is_free_now(d: &AppDetails, p: &Price) -> bool {
    !d.is_free && p.discount_percent == 100 && p.final_ == 0 && p.initial > 0
}

/// A sale or lowest-price alert of an item that is free now becomes the single "free now" alert, so
/// one check never raises both for the same item. Other kinds (and no alert) pass through.
pub fn free_alert(kind: Option<AlertKind>, d: &AppDetails, p: &Price) -> Option<AlertKind> {
    match kind {
        Some(AlertKind::Sale | AlertKind::Low) if is_free_now(d, p) => Some(AlertKind::Free),
        k => k,
    }
}

/// "Coming soon" → released: alerts when an item seen unreleased is now out. The first sighting is
/// only a baseline (None), and an item first seen already released never alerts. Returns the alert
/// and the state to store (None = nothing to remember).
pub fn judge_release(prev: Option<bool>, coming_soon: bool) -> (bool, Option<bool>) {
    match prev {
        Some(true) if !coming_soon => (true, Some(false)),
        Some(_) => (false, Some(coming_soon)),
        None if coming_soon => (false, Some(true)),
        None => (false, None),
    }
}

/// The alert for a released item, none when muted.
pub fn release_alert(d: &AppDetails, silent: bool) -> Option<Alert> {
    if silent {
        return None;
    }
    let (price, currency, discount) = d.price.as_ref().map_or((0, String::new(), 0), |p| {
        (p.final_, p.currency.clone(), p.discount_percent)
    });
    Some(Alert {
        appid: d.appid,
        name: d.name.clone(),
        kind: AlertKind::Released,
        discount,
        price,
        currency,
        steam_price: None,
        url: None,
        bundle_name: None,
        low_price: None,
        bundle_items: None,
        outside_at: None,
    })
}

/// Judges the release state of every checked item; returns the alerts and the states to store.
pub fn release_step(
    items: &[&AppDetails],
    prev: &HashMap<u32, bool>,
    muted: &HashSet<u32>,
) -> (Vec<Alert>, Vec<(u32, bool)>) {
    let mut alerts = Vec::new();
    let mut states = Vec::new();
    for d in items {
        let (alert, next) = judge_release(prev.get(&d.appid).copied(), d.coming_soon);
        if alert {
            alerts.extend(release_alert(d, is_muted(muted, d)));
        }
        if let Some(n) = next {
            states.push((d.appid, n));
        }
    }
    (alerts, states)
}

fn load_release_state(db: &Db) -> AppResult<HashMap<u32, bool>> {
    let conn = db.lock_conn();
    let mut st = conn.prepare("SELECT appid, coming_soon FROM release_state")?;
    let rows = st
        .query_map([], |r| Ok((r.get::<_, u32>(0)?, r.get::<_, i64>(1)? != 0)))?
        .collect::<Result<HashMap<_, _>, _>>()?;
    Ok(rows)
}

fn store_release_state(db: &Db, states: &[(u32, bool)]) -> AppResult<()> {
    let mut conn = db.lock_conn();
    let tx = conn.transaction()?;
    {
        let mut st = tx.prepare(
            "INSERT INTO release_state(appid, coming_soon) VALUES(?1,?2)
             ON CONFLICT(appid) DO UPDATE SET coming_soon=excluded.coming_soon",
        )?;
        for (id, c) in states {
            st.execute(params![id, *c as i64])?;
        }
    }
    tx.commit()?;
    Ok(())
}

/// Re-alert while still cheaper when the gap grew by at least this many percentage points.
const CHEAPER_REALERT: u32 = 10;
/// Allowed "cheaper outside Steam" thresholds in percent; 0 = off.
pub const CHEAPER_CHOICES: [u32; 5] = [0, 10, 20, 30, 50];
pub const DEFAULT_CHEAPER: u32 = 20;

/// Largest accepted extra cost of buying outside Steam, in percent (steps of 0.5).
pub const EXTRA_COST_MAX: f64 = 20.0;

/// The price actually paid outside Steam: `amount` (cents) plus the extra cost `extra_pct` percent,
/// rounded to the cent. The ONE place that does this sum on the Rust side (the front has its twin
/// `outsidePrice` in compare.ts, same rounding). Steam prices never go through it.
pub fn outside_price(amount: i64, extra_pct: f64) -> i64 {
    let permille = (extra_pct * 10.0).round() as i64;
    (amount * (1000 + permille) + 500).div_euclid(1000)
}

/// How much cheaper (whole percent, floored) the cheapest official store is than Steam, counting
/// the extra cost of paying outside Steam. None when it cannot be told: no GG.deals data, no known
/// offer, another currency or no Steam price. Some(0) when Steam itself is the cheapest.
pub fn cheaper_percent(steam: &Price, gg: Option<&GgPrices>, extra_pct: f64) -> Option<u32> {
    let gg = gg.filter(|g| g.currency == steam.currency)?;
    let retail = outside_price(gg.current_retail?, extra_pct);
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
    extra_pct: f64,
) -> (Option<u32>, Option<u32>) {
    if threshold == 0 {
        return (None, prev);
    }
    let Some(now) = cheaper_percent(steam, gg, extra_pct) else {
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

/// Setting holding the rotation cursor: JSON map appid -> unix seconds of the last lowest-price lookup.
const LOOKUP_AT_SETTING: &str = "low_lookup_at";
/// Cursor entries older than this are dropped (the item is treated as never looked up).
const LOOKUP_AT_KEEP: i64 = 90 * 86_400;

/// An on-sale item that may need a lowest-price lookup this check.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LowCandidate {
    pub appid: u32,
    pub discount: u32,
    /// Never seen by a check before: its baseline is decided now, so it goes first.
    pub is_new: bool,
}

/// Picks the GG.deals lowest-price lookups of one check, at most `budget`. Half of the budget
/// (rounded up) goes to the top of the list (new items, then the biggest discounts); the rest goes
/// to the items looked up longest ago (never looked up first), so every on-sale item is reached
/// after enough checks. Returns (ids to look up, how many candidates were left out).
pub fn pick_lookups(
    cands: &[LowCandidate],
    last_at: &HashMap<u32, i64>,
    budget: usize,
) -> (Vec<u32>, usize) {
    let mut top: Vec<LowCandidate> = cands.to_vec();
    top.sort_by(|a, b| {
        b.is_new
            .cmp(&a.is_new)
            .then(b.discount.cmp(&a.discount))
            .then(a.appid.cmp(&b.appid))
    });
    top.dedup_by_key(|c| c.appid);
    let total = top.len();
    if total <= budget {
        return (top.into_iter().map(|c| c.appid).collect(), 0);
    }
    let top_n = budget.div_ceil(2);
    let mut rest = top.split_off(top_n);
    rest.sort_by(|a, b| {
        let (la, lb) = (
            last_at.get(&a.appid).copied().unwrap_or(i64::MIN),
            last_at.get(&b.appid).copied().unwrap_or(i64::MIN),
        );
        la.cmp(&lb)
            .then(b.discount.cmp(&a.discount))
            .then(a.appid.cmp(&b.appid))
    });
    rest.truncate(budget - top_n);
    let mut ids: Vec<u32> = top.iter().map(|c| c.appid).collect();
    ids.extend(rest.iter().map(|c| c.appid));
    (ids, total - budget)
}

/// Ids the previous check already looked at (stored or not), so an item that only now has a state
/// (its batch failed before) is not mistaken for a newly added one.
const SEEN_IDS_SETTING: &str = "seen_ids";

fn load_seen(db: &Db) -> HashSet<u32> {
    db.get_setting(SEEN_IDS_SETTING)
        .ok()
        .flatten()
        .map(|s| s.split(',').filter_map(|x| x.parse().ok()).collect())
        .unwrap_or_default()
}

/// Merges `ids` into the stored set: a degraded check (wishlist fetch failed) must not make
/// items that still have no state look new again.
fn store_seen(db: &Db, ids: &[u32]) {
    let mut all = load_seen(db);
    all.extend(ids.iter().copied());
    let mut all: Vec<u32> = all.into_iter().collect();
    all.sort_unstable();
    let joined = all.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
    let _ = db.set_setting(SEEN_IDS_SETTING, &joined);
}

/// A first sighting that was not looked up (over the budget, or the lookup failed) has no history
/// to compare, so it must stay eligible for the rotation instead of being marked as "already low".
pub fn reopen_unlooked(next: &mut Prev, first_sighting: bool, looked_up: bool) {
    if first_sighting && !looked_up {
        next.low_notified = false;
    }
}

/// Order in which items spend the per-check alert allowance: free first, then bigger discounts,
/// appid last so it is the same on every run.
fn new_alert_order(a: &AppDetails, b: &AppDetails) -> std::cmp::Ordering {
    let key = |d: &AppDetails| {
        let p = d.price.as_ref();
        (
            p.is_some_and(|p| is_free_now(d, p)),
            p.map_or(0, |p| p.discount_percent),
        )
    };
    key(b).cmp(&key(a)).then(a.appid.cmp(&b.appid))
}

/// Setting holding the wishlist comparison cursor (item 108): JSON map appid -> unix seconds of the
/// last "cheaper" lookup GG.deals really answered. Apart from `LOOKUP_AT_SETTING`, so a game that
/// just went on sale is not pushed to the end of the lowest-price rotation by a comparison.
const CHEAPER_AT_SETTING: &str = "cheaper_lookup_at";

fn load_lookup_at(db: &Db) -> HashMap<u32, i64> {
    load_stamps(db, LOOKUP_AT_SETTING)
}

fn load_stamps(db: &Db, setting: &str) -> HashMap<u32, i64> {
    db.get_setting(setting)
        .ok()
        .flatten()
        .and_then(|j| serde_json::from_str(&j).ok())
        .unwrap_or_default()
}

/// Stamps `ids` as looked up at `at` and drops stale entries; a failed write only costs rotation order.
fn store_lookup_at(db: &Db, map: HashMap<u32, i64>, ids: &[u32], at: i64) {
    store_stamps(db, LOOKUP_AT_SETTING, map, ids, at);
}

fn store_stamps(db: &Db, setting: &str, mut map: HashMap<u32, i64>, ids: &[u32], at: i64) {
    for &id in ids {
        map.insert(id, at);
    }
    map.retain(|_, t| at - *t < LOOKUP_AT_KEEP);
    if let Ok(j) = serde_json::to_string(&map) {
        let _ = db.set_setting(setting, &j);
    }
}

/// Whether this install already has its first baseline: the marker setting, or (installs from
/// before the marker existed) any stored item state.
fn baseline_done(db: &Db, prev: &HashMap<u32, Prev>) -> bool {
    !prev.is_empty() || db.get_setting(BASELINE_SETTING).ok().flatten().is_some()
}

/// The candidates' lookup (paced, minutes long) runs before the wishlist one: an answer that would
/// expire within this margin is not counted as free, or it would be fetched again over the quota.
const CACHE_MARGIN: i64 = 10 * 60;

/// Whether the cache holds a GG.deals answer for `id` (price or "not found") still valid at `at`.
fn gg_answer_valid(db: &Db, id: u32, region: &str, at: i64) -> bool {
    crate::sources::ggdeals::fetched_at(db, id, region)
        .ok()
        .flatten()
        .is_some_and(|t| at - t < crate::sources::ggdeals::PRICE_TTL)
}

/// The wishlist items that join the GG.deals lookup for the "cheaper" check (item 108): wishlist
/// items with a Steam price that are not on-sale candidates (`skip`, served by their own rotation).
/// Returns (`free`, `queue`): `free` have a GG.deals answer still valid in the cache, so judging
/// them costs no quota; `queue` need a real lookup, longest without a comparison first (never
/// compared before everyone; `last_at` is the newest lookup of any kind), appid breaks ties.
pub fn wish_queue(
    items: &[(u32, i64)],
    wishlist: &HashSet<u32>,
    skip: &HashSet<u32>,
    cached: &HashSet<u32>,
    last_at: &HashMap<u32, i64>,
) -> (Vec<u32>, Vec<u32>) {
    let mut ids: Vec<u32> = items
        .iter()
        .filter(|&&(id, price)| price > 0 && wishlist.contains(&id) && !skip.contains(&id))
        .map(|&(id, _)| id)
        .collect();
    ids.sort_unstable();
    ids.dedup();
    let (free, mut queue): (Vec<u32>, Vec<u32>) =
        ids.into_iter().partition(|id| cached.contains(id));
    queue.sort_by_key(|id| (last_at.get(id).copied().unwrap_or(i64::MIN), *id));
    (free, queue)
}

/// How the quota of `MAX_LOW_LOOKUPS` is split: the budget of the on-sale candidates, leaving
/// `WISH_RESERVE` (or fewer, when fewer wait) to the wishlist queue. Without a queue the candidates
/// keep it all.
pub fn low_budget(waiting: usize) -> usize {
    MAX_LOW_LOOKUPS - waiting.min(WISH_RESERVE)
}

/// Merges the stamps of both rotations: the newest lookup of any kind per item.
pub fn newest_stamps(a: &HashMap<u32, i64>, b: &HashMap<u32, i64>) -> HashMap<u32, i64> {
    let mut m = a.clone();
    for (&id, &t) in b {
        let e = m.entry(id).or_insert(t);
        *e = (*e).max(t);
    }
    m
}

/// Re-alert a bundle while it still saves when the saving grew by at least this many points.
const BUNDLE_REALERT: u32 = 10;

/// What completing a game through a Steam bundle costs, against buying the same missing items one
/// by one at their current Steam prices (all cents of `currency`).
#[derive(Clone, Debug, PartialEq)]
pub struct BundleCost {
    /// Missing items that are not free.
    pub count: u32,
    /// Sum of their current Steam prices.
    pub separate: i64,
    /// What Steam charges for them through the bundle: the whole bundle price when it is sold only
    /// whole, otherwise the same items with the bundle discount (the "complete the set" rule).
    pub price: i64,
    pub currency: String,
    /// The comparison can be off (the bundle holds other unowned items, or some missing item has
    /// no usable current price): no alert is raised for it.
    pub incomplete: bool,
}

/// Port of `bundleValue` in `src/lib/bundleValue.ts`, with current prices from `items`. None when
/// no missing item has a price to compare. A missing item absent from `items` counts as unpriced.
pub fn bundle_cost(b: &GameBundle, items: &HashMap<u32, &AppDetails>) -> Option<BundleCost> {
    let mut seen = HashSet::new();
    let ids: Vec<u32> = b
        .missing
        .iter()
        .copied()
        .filter(|a| seen.insert(*a))
        .collect();
    let free = |id: &u32| items.get(id).is_some_and(|d| d.is_free);
    let paid: Vec<u32> = ids.into_iter().filter(|id| !free(id)).collect();
    let price_of = |id: &u32| items.get(id).and_then(|d| d.price.as_ref());
    let currency = paid.iter().find_map(&price_of)?.currency.clone();
    let separate: i64 = paid
        .iter()
        .filter_map(price_of)
        .filter(|p| p.currency == currency)
        .map(|p| p.final_)
        .sum();
    let priced = paid
        .iter()
        .filter_map(price_of)
        .filter(|p| p.currency == currency)
        .count();
    let unpriced = paid.len() - priced;
    let price = if b.must_purchase_as_set {
        b.final_price
    } else {
        (separate * i64::from(100 - b.bundle_discount_pct.min(100)) + 50) / 100
    };
    Some(BundleCost {
        count: paid.len() as u32,
        separate,
        price,
        currency,
        incomplete: b.other_unowned > 0 || unpriced > 0,
    })
}

/// How much the bundle saves over buying separately, in whole percent (floored); 0 when it does
/// not save anything or there is nothing to compare.
pub fn saving_percent(separate: i64, price: i64) -> u32 {
    if separate <= 0 || price >= separate {
        return 0;
    }
    ((separate - price) * 100 / separate) as u32
}

/// Decides the alert for one bundle, like `judge_cheaper`. `prev` is the stored saving (None =
/// never seen: only records a baseline, so the first check after an update never floods). Alerts
/// when the saving reaches `threshold` after being below it, or while above it when it grew by
/// BUNDLE_REALERT points over the stored value. Off at threshold 0 (the stored state is kept).
/// Returns (alert percent, new state).
pub fn judge_bundle(prev: Option<u32>, now: u32, threshold: u32) -> (Option<u32>, Option<u32>) {
    if threshold == 0 {
        return (None, prev);
    }
    let Some(old) = prev else {
        return (None, Some(now));
    };
    if now < threshold {
        return (None, Some(now));
    }
    if old < threshold || now >= old + BUNDLE_REALERT {
        return (Some(now), Some(now));
    }
    (None, Some(old))
}

pub fn bundle_url(bundleid: u32) -> String {
    format!("https://store.steampowered.com/bundle/{bundleid}/")
}

/// The scan's bundles with the price, discount and name Steam reports now. Bundles Steam did not
/// return (no longer sold, or the fetch failed) are left out: their state is kept untouched.
pub fn refresh_bundles(
    scanned: &[GameBundle],
    details: &HashMap<u32, SteamBundle>,
) -> Vec<GameBundle> {
    scanned
        .iter()
        .filter_map(|g| {
            let d = details.get(&g.bundleid)?;
            Some(GameBundle {
                name: d.name.clone(),
                final_price: d.final_price,
                bundle_discount_pct: d.bundle_discount_pct,
                must_purchase_as_set: d.must_purchase_as_set,
                ..g.clone()
            })
        })
        .collect()
}

/// Stored state of a bundle for one game: its saving in percent. Key = (bundleid, game appid).
pub type BundleKey = (u32, u32);

/// The bundle alerts of a check and the state changes to store (None = forget the bundle). Muted
/// games raise nothing and forget their bundles, so unmuting records a baseline again. Bundles
/// that cannot be compared reliably keep their stored state.
pub fn bundle_alerts(
    bundles: &[GameBundle],
    game_names: &HashMap<u32, String>,
    items: &HashMap<u32, &AppDetails>,
    prev: &HashMap<BundleKey, u32>,
    muted: &HashSet<u32>,
    threshold: u32,
) -> (Vec<Alert>, Vec<(BundleKey, Option<u32>)>) {
    let mut alerts = Vec::new();
    let mut states = Vec::new();
    for b in bundles {
        let key = (b.bundleid, b.game_appid);
        if muted.contains(&b.game_appid) {
            states.push((key, None));
            continue;
        }
        let Some(cost) = bundle_cost(b, items).filter(|c| !c.incomplete) else {
            continue;
        };
        let now = saving_percent(cost.separate, cost.price);
        let (alert, state) = judge_bundle(prev.get(&key).copied(), now, threshold);
        states.push((key, state));
        if let Some(pct) = alert {
            alerts.push(Alert {
                appid: b.game_appid,
                name: game_names
                    .get(&b.game_appid)
                    .cloned()
                    .unwrap_or_else(|| b.name.clone()),
                kind: AlertKind::Bundle,
                discount: pct,
                price: cost.price,
                currency: cost.currency,
                steam_price: Some(cost.separate),
                url: Some(bundle_url(b.bundleid)),
                bundle_name: Some(b.name.clone()),
                low_price: None,
                bundle_items: None,
                outside_at: None,
            });
        }
    }
    (alerts, states)
}

pub(crate) fn load_bundle_state(db: &Db) -> AppResult<HashMap<BundleKey, u32>> {
    let conn = db.lock_conn();
    let mut st = conn.prepare("SELECT bundleid, game_appid, saving_pct FROM bundle_state")?;
    let rows = st
        .query_map([], |r| {
            Ok((
                (r.get::<_, u32>(0)?, r.get::<_, u32>(1)?),
                r.get::<_, u32>(2)?,
            ))
        })?
        .collect::<Result<HashMap<_, _>, _>>()?;
    Ok(rows)
}

pub(crate) fn store_bundle_state(db: &Db, states: &[(BundleKey, Option<u32>)]) -> AppResult<()> {
    let mut conn = db.lock_conn();
    let tx = conn.transaction()?;
    for ((bundleid, game), pct) in states {
        match pct {
            Some(p) => tx.execute(
                "INSERT INTO bundle_state(bundleid, game_appid, saving_pct) VALUES(?1,?2,?3)
                 ON CONFLICT(bundleid, game_appid) DO UPDATE SET saving_pct=excluded.saving_pct",
                params![bundleid, game, p],
            )?,
            None => tx.execute(
                "DELETE FROM bundle_state WHERE bundleid=?1 AND game_appid=?2",
                params![bundleid, game],
            )?,
        };
    }
    tx.commit()?;
    Ok(())
}

/// A saved scan older than this is not trusted for bundle alerts: items bought since would still
/// be priced as missing.
/// The screen reads the same number (`scanMaxAge`), so the rule lives in one place.
pub const BUNDLE_SCAN_MAX_AGE: i64 = 14 * 86_400;

/// Whether a scan saved at `scanned_at` (0 = unknown, trusted) is still fresh enough at `now`.
pub fn scan_fresh_for_bundles(scanned_at: i64, now: i64) -> bool {
    scanned_at <= 0 || now - scanned_at <= BUNDLE_SCAN_MAX_AGE
}

/// Only the time of a saved scan: serde skips the rest of the (big) JSON without building it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ScanTime {
    #[serde(default)]
    scanned_at: i64,
}

/// Unix seconds of the scan in `json`; 0 when it has none or cannot be read.
pub fn scan_time_of(json: &str) -> i64 {
    serde_json::from_str::<ScanTime>(json).map_or(0, |s| s.scanned_at.max(0))
}

/// When the last saved scan ran (0 = no scan, or unknown). Never fails: the screen just says nothing.
pub fn stored_scan_at(db: &Db) -> i64 {
    db.cache_get_aged(crate::scan::LAST_SCAN_KEY)
        .ok()
        .flatten()
        .map_or(0, |(v, _)| scan_time_of(&v))
}

/// Prices of every item a bundle comparison may need: the DLCs saved with the scan (including the
/// covered and region-locked ones the price check does not follow) overridden by the fresh prices
/// of the check.
pub fn bundle_price_map<'a>(
    scan_items: &'a [crate::scan::MissingDlc],
    fresh: &HashMap<u32, &'a AppDetails>,
) -> HashMap<u32, &'a AppDetails> {
    let mut m: HashMap<u32, &AppDetails> =
        scan_items.iter().map(|i| (i.dlc.appid, &i.dlc)).collect();
    m.extend(fresh.iter().map(|(k, v)| (*k, *v)));
    m
}

/// Stored bundle states of the scan whose (bundle, game) is no longer in it: to forget. The
/// wishlist bundles (game 0, item 95) are another set and never touched here.
pub fn stale_bundle_states(
    prev: &HashMap<BundleKey, u32>,
    scanned: &[GameBundle],
) -> Vec<(BundleKey, Option<u32>)> {
    let keep: HashSet<BundleKey> = scanned.iter().map(|b| (b.bundleid, b.game_appid)).collect();
    let mut gone: Vec<BundleKey> = prev
        .keys()
        .filter(|k| k.1 != crate::wishbundle::WISH_GAME && !keep.contains(k))
        .copied()
        .collect();
    gone.sort_unstable();
    gone.into_iter().map(|k| (k, None)).collect()
}

/// Forgets every stored bundle saving (another account or region: they belong to the old one).
pub fn clear_bundle_state(db: &Db) -> AppResult<()> {
    db.lock_conn().execute("DELETE FROM bundle_state", [])?;
    Ok(())
}

/// Bundle alerts for the bundles of the last saved scan (no new discovery: only their prices are
/// refreshed, at most a day old, in batches). Does nothing when the threshold is off.
async fn bundle_step(
    steam: &Steam,
    db: &Db,
    cc: &str,
    items: &HashMap<u32, &AppDetails>,
    muted: &HashSet<u32>,
    threshold: u32,
) -> AppResult<Vec<Alert>> {
    if threshold == 0 {
        return Ok(Vec::new());
    }
    let scan: Option<ScanResult> = db
        .cache_get_aged(crate::scan::LAST_SCAN_KEY)?
        .and_then(|(v, _)| serde_json::from_str(&v).ok());
    let Some(scan) = scan.filter(|r| scan_fresh_for_bundles(r.scanned_at, now())) else {
        return Ok(Vec::new());
    };
    let prev = load_bundle_state(db)?;
    let mut states = stale_bundle_states(&prev, &scan.bundles);
    if scan.bundles.is_empty() {
        store_bundle_state(db, &states)?;
        return Ok(Vec::new());
    }
    let mut ids: Vec<u32> = scan.bundles.iter().map(|b| b.bundleid).collect();
    ids.sort_unstable();
    ids.dedup();
    let details = steam.bundle_details(db, &ids, cc, |_, _| {}).await?;
    let bundles = refresh_bundles(&scan.bundles, &details);
    let names: HashMap<u32, String> = scan
        .items
        .iter()
        .map(|m| (m.game_appid, m.game_name.clone()))
        .collect();
    let prices = bundle_price_map(&scan.items, items);
    let (alerts, changed) = bundle_alerts(&bundles, &names, &prices, &prev, muted, threshold);
    states.extend(changed);
    store_bundle_state(db, &states)?;
    Ok(alerts)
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
        log::warn!("muted list is damaged, treating it as empty: {e}");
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
    if muted {
        drop_only_low(db, &[appid])?;
    }
    Ok(list)
}

/// Takes items off the "only lowest price" list, so muting never leaves a stale mode behind that
/// would come back when the item is unmuted.
fn drop_only_low(db: &Db, appids: &[u32]) -> AppResult<()> {
    let mut low = only_low_list(db)?;
    let before = low.len();
    low.retain(|a| !appids.contains(a));
    if low.len() != before {
        db.set_setting(ONLY_LOW_SETTING, &serde_json::to_string(&low)?)?;
    }
    Ok(())
}

/// Mutes or unmutes several items in one write (one setting update, so all or nothing).
/// Muting renames entries already there; an invalid entry or a full list rejects the whole batch.
pub fn set_muted_many(db: &Db, items: &[Muted], muted: bool) -> AppResult<Vec<Muted>> {
    let mut list = muted_list(db)?;
    for it in items {
        let name: String = it.name.trim().chars().take(MAX_MUTED_NAME).collect();
        if it.appid == 0 || (muted && name.is_empty()) {
            return Err(AppError::InvalidInput);
        }
        list.retain(|m| m.appid != it.appid);
        if muted {
            list.push(Muted {
                appid: it.appid,
                name,
            });
        }
    }
    if list.len() > MAX_MUTED {
        return Err(AppError::InvalidInput);
    }
    db.set_setting(MUTED_SETTING, &serde_json::to_string(&list)?)?;
    if muted {
        let ids: Vec<u32> = items.iter().map(|m| m.appid).collect();
        drop_only_low(db, &ids)?;
    }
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
    extra_pct: f64,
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
            bundle_name: None,
            low_price: None,
            bundle_items: None,
            outside_at: None,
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
            price: outside_price(retail, extra_pct),
            currency: g.currency.clone(),
            steam_price: Some(p.final_),
            url: Some(g.url.clone()).filter(|u| !u.is_empty()),
            bundle_name: None,
            low_price: None,
            bundle_items: None,
            outside_at: None,
        });
    }
    out
}

/// Marks the "cheaper outside Steam" alerts of `appid` with when their GG.deals price was fetched
/// (item 111). Other kinds never carry it.
pub fn stamp_outside(alerts: &mut [Alert], appid: u32, at: Option<i64>) {
    for a in alerts
        .iter_mut()
        .filter(|a| a.appid == appid && a.kind == AlertKind::Cheaper)
    {
        a.outside_at = at.filter(|t| *t > 0);
    }
}

/// The lowest-price context of a plain sale alert (item 88): the lowest price ever, only when it
/// is known and below what the item costs now (equal or lower would be a "lowest" alert instead).
pub fn sale_low_context(kind: AlertKind, price: i64, low: Option<i64>) -> Option<i64> {
    low.filter(|l| kind == AlertKind::Sale && *l > 0 && *l < price)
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
        AlertKind::Free => "free",
        AlertKind::Cheaper => "cheaper",
        AlertKind::Bundle => "bundle",
        AlertKind::Released => "released",
    }
}

/// Adds a check's alerts to the history (kept even when notifications are off), trimming it.
pub fn log_alerts(db: &Db, at: i64, alerts: &[Alert]) -> AppResult<()> {
    if alerts.is_empty() {
        return Ok(());
    }
    let mut conn = db.lock_conn();
    let tx = conn.transaction()?;
    {
        let mut st = tx.prepare(
            "INSERT INTO alert_log(at, appid, name, kind, discount, price, currency, steam_price, url, bundle_name, low_price)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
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
                a.url,
                a.bundle_name,
                a.low_price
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
    let conn = db.lock_conn();
    let mut st = conn.prepare(
        "SELECT at, appid, name, kind, discount, price, currency, steam_price, url, bundle_name, low_price FROM alert_log ORDER BY at DESC, id ASC",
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
            r.get::<_, Option<String>>(9)?,
            r.get::<_, Option<i64>>(10)?,
        ))
    })? {
        let (
            at,
            appid,
            name,
            kind,
            discount,
            price,
            currency,
            steam_price,
            url,
            bundle_name,
            low_price,
        ) = row?;
        let kind = match kind.as_str() {
            "low" => AlertKind::Low,
            "free" => AlertKind::Free,
            "cheaper" => AlertKind::Cheaper,
            "bundle" => AlertKind::Bundle,
            "released" => AlertKind::Released,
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
                bundle_name,
                low_price,
                bundle_items: None,
                outside_at: None,
            },
        });
    }
    Ok(out)
}

pub fn clear_alert_log(db: &Db) -> AppResult<()> {
    db.lock_conn().execute("DELETE FROM alert_log", [])?;
    Ok(())
}

fn load_prev(db: &Db) -> AppResult<HashMap<u32, Prev>> {
    let conn = db.lock_conn();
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
    let mut conn = db.lock_conn();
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
pub fn save_sales_notify(db: &Db, on: bool) -> AppResult<()> {
    db.set_setting(SALES_NOTIFY_SETTING, if on { "1" } else { "0" })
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
/// Extra cost of buying outside Steam in percent (0 = off, the default). Invalid stored values count as 0.
pub fn extra_cost_pct(db: &Db) -> f64 {
    db.get_setting(EXTRA_COST_SETTING)
        .ok()
        .flatten()
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|v| valid_extra_cost(*v))
        .unwrap_or(0.0)
}
fn valid_extra_cost(v: f64) -> bool {
    (0.0..=EXTRA_COST_MAX).contains(&v) && (v * 2.0).fract() == 0.0
}
pub fn save_extra_cost(db: &Db, pct: f64) -> AppResult<()> {
    if !valid_extra_cost(pct) {
        return Err(AppError::InvalidInput);
    }
    db.set_setting(EXTRA_COST_SETTING, &pct.to_string())
}
/// Allowed values of the discount floor, in percent (0 = off, the default).
pub const MIN_ALERT_MAX: u32 = 95;
/// Allowed sizes of "always alert my first N", 0 = off.
pub const TOP_PRIORITY_CHOICES: [u32; 5] = [0, 10, 25, 50, 100];

/// How an item alerts. `Muted` is the existing mute list; this is only the part the alert rule
/// needs, so the stored mute mechanism is not duplicated.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum AlertMode {
    /// Follows the global rules (floor and top N).
    Any,
    /// Only the lowest price ever (and free now) alerts; ordinary sales never do.
    OnlyLow,
    /// Nothing alerts (the mute list).
    Muted,
}

/// Whether the wishlist position `rank` (1 = first, 0 = unordered; see `priority_ranks`) is among
/// the first `top_n`.
pub fn in_top_priority(rank: u32, top_n: u32) -> bool {
    top_n > 0 && (1..=top_n).contains(&rank)
}

/// Position of each ordered wishlist item (1 = first). Steam may leave gaps in `priority` after
/// removals, so the position in the order is used, not the raw value. Ties break by appid;
/// priority 0 (no order set) gets no rank.
pub fn priority_ranks(entries: &[crate::sources::steam::WishlistEntry]) -> HashMap<u32, u32> {
    let mut ordered: Vec<_> = entries.iter().filter(|e| e.priority > 0).collect();
    ordered.sort_by_key(|e| (e.priority, e.appid));
    ordered
        .iter()
        .zip(1u32..)
        .map(|(e, rank)| (e.appid, rank))
        .collect()
}

/// The one rule that says whether an item-level alert may notify (item 81/82). Only the ordinary
/// sale is held back by the floor: lowest price ever and free now always pass (unless the item is
/// muted, handled by the caller), and kinds that do not come from a Steam discount (cheaper
/// outside, bundle, released) have their own rules. `OnlyLow` blocks the ordinary sale even above
/// the floor or in the top N. The top N bypasses the floor only.
pub fn alert_passes(
    kind: AlertKind,
    discount: u32,
    floor: u32,
    mode: AlertMode,
    top_priority: bool,
) -> bool {
    match mode {
        AlertMode::Muted => false,
        _ if kind != AlertKind::Sale => true,
        AlertMode::OnlyLow => false,
        AlertMode::Any => top_priority || discount >= floor,
    }
}

pub fn min_alert_discount(db: &Db) -> u32 {
    db.get_setting(MIN_ALERT_SETTING)
        .ok()
        .flatten()
        .and_then(|v| v.parse().ok())
        .filter(|v| *v <= MIN_ALERT_MAX)
        .unwrap_or(0)
}
pub fn top_priority_always(db: &Db) -> u32 {
    db.get_setting(TOP_PRIORITY_SETTING)
        .ok()
        .flatten()
        .and_then(|v| v.parse().ok())
        .filter(|v| TOP_PRIORITY_CHOICES.contains(v))
        .unwrap_or(0)
}

/// The floor for missing DLCs alone. `None` (absent or invalid) = same as the list; `Some(0)` = any
/// sale, which is a different thing from absent.
pub fn min_dlc_alert_discount(db: &Db) -> Option<u32> {
    db.get_setting(MIN_DLC_ALERT_SETTING)
        .ok()
        .flatten()
        .and_then(|v| v.parse().ok())
        .filter(|v| *v <= MIN_ALERT_MAX)
}

/// Where an item came from, for choosing its floor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FloorClass {
    /// On the wishlist (even if also a missing DLC): follows the general floor.
    List,
    /// A missing DLC that is not on the wishlist.
    Dlc,
    /// A missing DLC while the wishlist could not be read at all: it may be a wishlist item.
    Unknown,
}

/// The class of one item. `listed`: on the wishlist, or on the last cached one when this check could
/// not read it. `wishlist_known` is false when neither was available.
pub fn floor_class(listed: bool, missing_dlc: bool, wishlist_known: bool) -> FloorClass {
    match (listed || !missing_dlc, wishlist_known) {
        (true, _) => FloorClass::List,
        (false, true) => FloorClass::Dlc,
        (false, false) => FloorClass::Unknown,
    }
}

/// The floor of one item (only the ordinary sale goes through it). Without a DLC floor everything
/// follows the general one; when the class is unknown the lower of the two wins, so nothing from
/// the wishlist is silently lost.
pub fn floor_for(general: u32, dlc: Option<u32>, class: FloorClass) -> u32 {
    match (dlc, class) {
        (None, _) | (_, FloorClass::List) => general,
        (Some(d), FloorClass::Dlc) => d,
        (Some(d), FloorClass::Unknown) => d.min(general),
    }
}

/// Only the stored numbers change: item states already hold the discount seen, so moving the floor
/// never raises an alert by itself (only a later increase of the discount can). `dlc_discount`
/// `None` removes the DLC floor ("same as the list").
pub fn save_alert_rules(
    db: &Db,
    min_discount: u32,
    top_n: u32,
    dlc_discount: Option<u32>,
) -> AppResult<()> {
    if min_discount > MIN_ALERT_MAX
        || dlc_discount.is_some_and(|d| d > MIN_ALERT_MAX)
        || !TOP_PRIORITY_CHOICES.contains(&top_n)
    {
        return Err(AppError::InvalidInput);
    }
    db.set_setting(MIN_ALERT_SETTING, &min_discount.to_string())?;
    db.set_setting(TOP_PRIORITY_SETTING, &top_n.to_string())?;
    // An empty value reads as invalid, i.e. absent.
    db.set_setting(
        MIN_DLC_ALERT_SETTING,
        &dlc_discount.map(|d| d.to_string()).unwrap_or_default(),
    )
}

/// Appids set to "only lowest price ever".
pub fn only_low_list(db: &Db) -> AppResult<Vec<u32>> {
    let Some(raw) = db.get_setting(ONLY_LOW_SETTING)? else {
        return Ok(Vec::new());
    };
    Ok(serde_json::from_str(&raw).unwrap_or_else(|e| {
        log::warn!("only-low list is damaged, treating it as empty: {e}");
        Vec::new()
    }))
}

/// Sets the mode of one item. Muted goes through the existing mute list (the name is only for
/// display there); "only low" is a separate list, and the two never hold the same item.
pub fn set_alert_mode(db: &Db, appid: u32, name: &str, mode: AlertMode) -> AppResult<()> {
    if appid == 0 {
        return Err(AppError::InvalidInput);
    }
    let mut low = only_low_list(db)?;
    let was_low = low.contains(&appid);
    low.retain(|a| *a != appid);
    if mode == AlertMode::OnlyLow {
        if low.len() >= MAX_MUTED {
            return Err(AppError::InvalidInput);
        }
        low.push(appid);
    }
    // Mute first: a full or invalid mute leaves the stored mode untouched.
    set_muted(db, appid, name, mode == AlertMode::Muted)?;
    if was_low || mode == AlertMode::OnlyLow {
        db.set_setting(ONLY_LOW_SETTING, &serde_json::to_string(&low)?)?;
    }
    Ok(())
}

/// The mode of an item: muted by its id or its base game's, else "only low" by its own id or its
/// base game's, else the global rules.
pub fn mode_of(muted: &HashSet<u32>, only_low: &HashSet<u32>, d: &AppDetails) -> AlertMode {
    if is_muted(muted, d) {
        AlertMode::Muted
    } else if only_low.contains(&d.appid) || d.parent.is_some_and(|p| only_low.contains(&p)) {
        AlertMode::OnlyLow
    } else {
        AlertMode::Any
    }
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

pub(crate) fn now() -> i64 {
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
        // Steam asked to stop: calling before it ends would only use the cache, so wait for it.
        Some(s) if s.error.as_ref().is_some_and(|e| e.code == RATE_LIMITED) => {
            let resume = s.error.as_ref().and_then(|e| e.params.until).unwrap_or(0);
            let cap = s.at + i64::from(hours) * 3600;
            // From the second pause in a row, do not probe Steam again before the usual retry
            // delay: a block with no `Retry-After` would otherwise be tried every minute.
            let floor = if s.throttled_in_a_row >= 2 {
                s.at + RETRY_AFTER_FAILURE.min(i64::from(hours) * 3600)
            } else {
                s.at + 1
            };
            (resume + RESUME_MARGIN).max(floor).clamp(s.at + 1, cap)
        }
        Some(s) if s.error.is_some() => s.at + RETRY_AFTER_FAILURE.min(i64::from(hours) * 3600),
        Some(s) => s.at + i64::from(hours) * 3600,
    }
}

/// Checks the start times (Unix seconds) the front sends: few, plausible; sorted, without repeats.
pub fn sanitize_sale_starts(mut starts: Vec<i64>) -> AppResult<Vec<i64>> {
    if starts.len() > MAX_SALE_STARTS || starts.iter().any(|s| !SALE_START_RANGE.contains(s)) {
        return Err(AppError::InvalidInput);
    }
    starts.sort_unstable();
    starts.dedup();
    Ok(starts)
}

/// When the next check is due with the seasonal-sale rule (item 94): the usual `next_due`, or
/// `start + SALE_CHECK_DELAY` of a confirmed sale when that comes first and the last check is older
/// than it. Never moves up a Steam pause (429), and ignores a sale that started over 24 h ago. Once
/// a check has run after that instant the usual rule applies again (also after a failure).
pub fn next_due_with_sales(
    last: Option<&CheckSummary>,
    hours: u32,
    starts: &[i64],
    now: i64,
) -> i64 {
    let base = next_due(last, hours);
    let Some(l) = last else { return base };
    if l.error.as_ref().is_some_and(|e| e.code == RATE_LIMITED) {
        return base;
    }
    starts
        .iter()
        .map(|s| s + SALE_CHECK_DELAY)
        .filter(|t| l.at < *t && now - (t - SALE_CHECK_DELAY) < SALE_CHECK_WINDOW)
        .fold(base, i64::min)
}

/// Whether a periodic check must refetch prices instead of reusing the 1 h cache (item 94): a sale
/// started less than 24 h ago and the last good prices are older than its start + the delay.
pub fn sale_needs_fresh(last: Option<&CheckSummary>, starts: &[i64], now: i64) -> bool {
    let price_at = last.and_then(|l| l.price_at).unwrap_or(0);
    starts
        .iter()
        .any(|s| *s <= now && now - s < SALE_CHECK_WINDOW && price_at < s + SALE_CHECK_DELAY)
}

#[derive(Default)]
pub struct WatchState {
    running: AtomicBool,
    /// Start of the confirmed seasonal sales (Unix seconds), sent by the front at startup. Memory only.
    sale_starts: std::sync::Mutex<Vec<i64>>,
}
impl WatchState {
    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Acquire)
    }
    pub fn sale_starts(&self) -> Vec<i64> {
        self.sale_starts
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }
    pub fn set_sale_starts(&self, starts: Vec<i64>) {
        if let Ok(mut g) = self.sale_starts.lock() {
            *g = starts;
        }
    }
}
struct Running<'a>(&'a AtomicBool);
impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

async fn check(app: AppHandle, fresh: bool) -> CheckSummary {
    let db = app.state::<Db>();
    let mut s = CheckSummary {
        at: now(),
        ..Default::default()
    };
    if let Err(e) = check_into(&app, &db, &mut s, fresh).await {
        log::warn!("price check failed: {e}");
        s.error = Some(e.info());
    }
    s
}

/// What one priced item adds to the summary counts (item 99).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SaleFlags {
    /// On sale now.
    pub on_sale: bool,
    /// On sale and at or below the lowest price known (same rule as the lists' tag).
    pub at_low: bool,
    /// On sale and never looked up: no known lowest price and no stored answer either.
    pub unknown: bool,
}

/// The lowest price the app knows for one item: the stored one (`cached`, any age) and the one
/// looked up in this check (`fresh`, already in the item's currency), the lower wins. Only amounts
/// in the item's own `currency` count, like the lists' tag.
pub fn known_low(
    currency: &str,
    cached: Option<&crate::sources::ggdeals::HistoryLow>,
    fresh: Option<i64>,
) -> Option<i64> {
    let stored = cached.filter(|c| c.currency == currency).map(|c| c.amount);
    [stored, fresh]
        .into_iter()
        .flatten()
        .filter(|&a| a > 0)
        .min()
}

/// `consulted`: the item has a stored or fresh answer (even "no low known"), so it is not unknown.
pub fn sale_flags(discount: u32, final_: i64, low: Option<i64>, consulted: bool) -> SaleFlags {
    let on_sale = discount > 0;
    SaleFlags {
        on_sale,
        at_low: on_sale && low.is_some_and(|h| final_ <= h),
        unknown: on_sale && low.is_none() && !consulted,
    }
}

/// The stored lowest prices for the region and the ids that have any stored answer, the same
/// sources and merge as the `history_lows` command (no network). A read failure counts as "nothing
/// stored": the counts then say "at least".
fn stored_lows(
    db: &Db,
    region: &str,
) -> (
    HashMap<u32, crate::sources::ggdeals::HistoryLow>,
    HashSet<u32>,
) {
    use crate::sources::{augmented, ggdeals};
    let (mut lows, mut seen) = ggdeals::cached_known(db, region).unwrap_or_default();
    if augmented::enabled(db) && matches!(secrets::get(secrets::ITAD_KEY), Ok(None)) {
        let (l, ids) = augmented::cached_known(db, region).unwrap_or_default();
        augmented::merge_lows(&mut lows, l);
        seen.extend(ids);
    }
    (lows, seen)
}

/// Sets `price_at`: this check's time when it priced something, else the previous one's (an old save
/// without the field counts as `at` if it priced anything).
pub fn carry_price_at(prev: Option<&CheckSummary>, s: &mut CheckSummary) {
    s.price_at = if s.checked > 0 {
        Some(s.at)
    } else {
        prev.and_then(|p| p.price_at.or((p.checked > 0).then_some(p.at)))
    };
}

/// Keeps a failed source for the summary and logs it (the log is where a hidden app can be inspected).
fn note_error(errors: &mut Vec<ErrorInfo>, e: AppError, source: Source) {
    let e = e.with_source(source);
    log::warn!("price check: {e}");
    errors.push(e.info());
}

fn empty_reason(has_account: bool) -> &'static str {
    if has_account {
        "nothingToWatch"
    } else {
        "noAccount"
    }
}

/// The Steam language the app last used (settings), "english" when none or unknown.
pub fn saved_lang(db: &Db) -> AppResult<String> {
    Ok(db
        .get_setting(LANG_SETTING)?
        .filter(|l| l == "english" || l == "brazilian")
        .unwrap_or_else(|| "english".into()))
}

async fn check_into(app: &AppHandle, db: &Db, s: &mut CheckSummary, fresh: bool) -> AppResult<()> {
    let steam = app.state::<Steam>();
    let cc = db.get_setting("region")?.unwrap_or_else(|| "us".into());
    let lang = saved_lang(db)?;
    let mut ids: Vec<u32> = db
        .cache_get_aged(DLC_KEY)?
        .and_then(|(v, _)| serde_json::from_str(&v).ok())
        .unwrap_or_default();
    let dlc_ids: HashSet<u32> = ids.iter().copied().collect();
    let mut wishlist_known = true;
    // The last cached wishlist, only when the fresh read failed or came back empty (Steam does that
    // for a moment sometimes). Used for the classification of floors only.
    let mut listed_fallback: HashSet<u32> = HashSet::new();
    let mut errors = Vec::new();
    let steam_id = db.get_setting("steam_id")?;
    let has_account = steam_id.is_some();
    let owner_id = steam_id.clone().unwrap_or_default();
    let mut wishlist: HashSet<u32> = HashSet::new();
    let mut wishlist_read = false;
    // The wishlist as read in this check (kept up to date in the saved copy at the end, item 109).
    let mut wishlist_entries: Vec<crate::sources::steam::WishlistEntry> = Vec::new();
    // Position in Steam's own wishlist order (1 = first), for the "always alert my first N" rule.
    let mut priorities: HashMap<u32, u32> = HashMap::new();
    if let Some(steamid) = steam_id {
        match steam.wishlist_entries(db, &steamid, fresh).await {
            Ok(w) => {
                wishlist_read = true;
                wishlist_entries = w.clone();
                wishlist.extend(w.iter().map(|e| e.appid));
                priorities.extend(priority_ranks(&w));
                ids.extend(w.iter().map(|e| e.appid));
                if w.is_empty() {
                    listed_fallback.extend(
                        crate::sources::steam::cached_wishlist_ids(db, &steamid)
                            .unwrap_or_default(),
                    );
                }
            }
            Err(e) => {
                note_error(&mut errors, e, Source::Steam);
                // Only to tell wishlist items from plain DLCs: the last list kept in cache.
                match crate::sources::steam::cached_wishlist_ids(db, &steamid) {
                    Some(c) => listed_fallback.extend(c),
                    None => wishlist_known = false,
                }
            }
        }
    }
    ids.sort_unstable();
    ids.dedup();
    if ids.is_empty() {
        set_errors(s, errors);
        if s.error.is_none() {
            s.empty = Some(empty_reason(has_account).into());
        }
        return Ok(());
    }
    let found = steam
        .items_details(db, &ids, &cc, &lang, price_age(fresh), |_, _| {})
        .await?;
    s.failed = found.failed.len() as u32;
    // Steam said to stop (429): the batches it cost are in `failed` (they keep their last price,
    // item 68). One clear error says why and when it resumes, instead of "N items not checked".
    errors.extend(throttle_error(s.failed, steam.paused_until()));
    // A failed batch keeps its last known price: never judge an item on it.
    let failed: HashSet<u32> = found.failed.iter().copied().collect();
    let fresh: Vec<&AppDetails> = found
        .items
        .values()
        .filter(|d| !failed.contains(&d.appid))
        .collect();
    crate::sources::steam::record_history(db, fresh.iter().copied());
    let prev = load_prev(db)?;
    let release_prev = load_release_state(db)?;
    // Muted items are still judged and stored (unmuting must not fire stale alerts) but raise no
    // alerts and stay out of the GG.deals lookups.
    let muted: HashSet<u32> = muted_list(db)?.into_iter().map(|m| m.appid).collect();
    let only_low: HashSet<u32> = only_low_list(db)?.into_iter().collect();
    let (floor, top_n) = (min_alert_discount(db), top_priority_always(db));
    let dlc_floor = min_dlc_alert_discount(db);
    // History only matters for items on sale that have not alerted "lowest" yet. Over the quota the
    // pick is half top (new, biggest discounts), half rotation by oldest lookup (item 78).
    let baseline = baseline_done(db, &prev);
    let seen = load_seen(db);
    let cands: Vec<LowCandidate> = audible(&fresh, &muted)
        .iter()
        .filter_map(|d| Some((d.appid, d.price.as_ref()?.discount_percent)))
        .filter(|&(id, disc)| disc > 0 && prev.get(&id).is_none_or(|q| !q.low_notified))
        .map(|(appid, discount)| LowCandidate {
            appid,
            discount,
            is_new: !prev.contains_key(&appid) && !seen.contains(&appid),
        })
        .collect();
    let lookup_at = load_lookup_at(db);
    let gg_key = secrets::get(secrets::GGDEALS_KEY)?;
    let threshold = cheaper_pct(db);
    let extra_cost = extra_cost_pct(db);
    // Wishlist items are also compared with other official stores (item 108). Candidates keep
    // priority, but WISH_RESERVE places are theirs while some wait, so the queue always advances.
    let compare_wishes = threshold > 0 && gg_key.is_some();
    let cheaper_at = load_stamps(db, CHEAPER_AT_SETTING);
    let (mut wish_free, wish_waiting): (Vec<u32>, Vec<u32>) = if compare_wishes {
        let skip: HashSet<u32> = cands.iter().map(|c| c.appid).collect();
        let items: Vec<(u32, i64)> = audible(&fresh, &muted)
            .iter()
            .filter_map(|d| Some((d.appid, d.price.as_ref()?.final_)))
            .collect();
        let cached: HashSet<u32> = items
            .iter()
            .map(|&(id, _)| id)
            .filter(|&id| gg_answer_valid(db, id, &cc, now() + CACHE_MARGIN))
            .collect();
        wish_queue(
            &items,
            &wishlist,
            &skip,
            &cached,
            &newest_stamps(&lookup_at, &cheaper_at),
        )
    } else {
        (Vec::new(), Vec::new())
    };
    let budget = if compare_wishes {
        low_budget(wish_waiting.len())
    } else {
        MAX_LOW_LOOKUPS
    };
    let (lookups, left_out) = pick_lookups(&cands, &lookup_at, budget);
    s.unchecked_lows = u32::try_from(left_out).unwrap_or(u32::MAX);
    if left_out > 0 {
        log::info!(
            "price check: {left_out} on-sale items left out of the lowest-price lookup (cap {budget}); rotation reaches them next"
        );
    }
    if gg_key.is_none() {
        // Nothing is looked up without a key, so nothing is "left out" either.
        s.unchecked_lows = 0;
    }
    let room = MAX_LOW_LOOKUPS.saturating_sub(lookups.len());
    let mut wish_paid = wish_waiting.clone();
    wish_paid.truncate(room);
    let extra_lookups: Vec<u32> = {
        wish_free.extend(wish_paid.iter().copied());
        wish_free
    };
    let mut lows = HashMap::new();
    let mut looked: HashSet<u32> = HashSet::new();
    let mut wish_answered: Vec<u32> = Vec::new();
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
                Ok(m) => {
                    looked.extend(m.keys().copied());
                    if std::ptr::eq(ids, &lookups) {
                        store_lookup_at(db, lookup_at.clone(), ids, s.at);
                    } else {
                        // Only what GG.deals really answered is stamped (an id missing from its
                        // answer is not cached and stays at its place in the queue).
                        wish_answered = wish_paid
                            .iter()
                            .copied()
                            .filter(|&id| gg_answer_valid(db, id, &cc, now()))
                            .collect();
                        store_stamps(
                            db,
                            CHEAPER_AT_SETTING,
                            cheaper_at.clone(),
                            &wish_answered,
                            s.at,
                        );
                    }
                    lows.extend(m)
                }
                Err(e) => note_error(&mut errors, e, Source::GgDeals),
            }
        }
    }
    if compare_wishes {
        let answered: HashSet<u32> = wish_answered.iter().copied().collect();
        let left = wish_waiting
            .iter()
            .filter(|id| !answered.contains(id))
            .count();
        s.unchecked_wishes = Some(u32::try_from(left).unwrap_or(u32::MAX));
        if left > 0 {
            log::info!(
                "price check: {left} wishlist items wait for the comparison with other stores; the rotation reaches them next"
            );
        }
    }
    if gg_key.is_some() {
        // What really went unchecked: candidates whose lookup did not come back (cap or failure).
        let missing = cands.iter().filter(|c| !looked.contains(&c.appid)).count();
        s.unchecked_lows = u32::try_from(missing).unwrap_or(u32::MAX);
    }
    let priced: HashMap<u32, &AppDetails> = fresh.iter().map(|d| (d.appid, *d)).collect();
    // Release alerts judge every item, priced or not (an unreleased item usually has no price).
    let (released, release_states) = release_step(&fresh, &release_prev, &muted);
    s.alerts.extend(released);
    store_release_state(db, &release_states)?;
    let mut states = Vec::new();
    let mut new_budget = NewBudget::new(baseline, MAX_NEW_ALERTS);
    let mut no_new_alerts = NewBudget::new(false, 0);
    let mut fresh = fresh;
    fresh.sort_by(|a, b| new_alert_order(a, b));
    (s.on_sale, s.at_low, s.low_unknown) = (Some(0), Some(0), Some(0));
    s.wishlist_on_sale = wishlist_read.then_some(0);
    s.wishlist_at_low = wishlist_read.then_some(0);
    s.wishlist_low_unknown = wishlist_read.then_some(0);
    // The stored lowest prices, read once per check (item 99): what the lists' tag shows.
    let (cached, consulted_ids) = stored_lows(db, &cc);
    for d in fresh {
        let Some(p) = &d.price else { continue };
        s.checked += 1;
        let low = lows
            .get(&d.appid)
            .and_then(|g| g.as_ref())
            .filter(|g| g.currency == p.currency)
            .and_then(|g| g.historical_retail);
        let silent = is_muted(&muted, d);
        if !silent {
            let known = known_low(&p.currency, cached.get(&d.appid), low);
            let consulted = consulted_ids.contains(&d.appid) || looked.contains(&d.appid);
            let f = sale_flags(p.discount_percent, p.final_, known, consulted);
            *s.on_sale.get_or_insert(0) += u32::from(f.on_sale);
            *s.at_low.get_or_insert(0) += u32::from(f.at_low);
            *s.low_unknown.get_or_insert(0) += u32::from(f.unknown);
            if wishlist.contains(&d.appid) {
                if let Some(n) = s.wishlist_on_sale.as_mut() {
                    *n += u32::from(f.on_sale);
                }
                if let Some(n) = s.wishlist_at_low.as_mut() {
                    *n += u32::from(f.at_low);
                }
                if let Some(n) = s.wishlist_low_unknown.as_mut() {
                    *n += u32::from(f.unknown);
                }
            }
        }
        let budget = if seen.contains(&d.appid) && !prev.contains_key(&d.appid) {
            &mut no_new_alerts
        } else {
            &mut new_budget
        };
        let (alert, mut next) = judge_capped(prev.get(&d.appid), p, low, silent, budget);
        if !silent {
            let had_state = prev.get(&d.appid).is_some_and(|q| q.currency == p.currency);
            reopen_unlooked(&mut next, !had_state, looked.contains(&d.appid));
        }
        let alert = free_alert(alert, d, p);
        // The state judged above is stored as is; only the notification is held back (item 81/82),
        // so changing the floor later never replays a discount that was already seen.
        let top = in_top_priority(priorities.get(&d.appid).copied().unwrap_or(0), top_n);
        let mode = mode_of(&muted, &only_low, d);
        let class = floor_class(
            wishlist.contains(&d.appid) || listed_fallback.contains(&d.appid),
            dlc_ids.contains(&d.appid),
            wishlist_known,
        );
        let item_floor = floor_for(floor, dlc_floor, class);
        let alert = alert.filter(|k| alert_passes(*k, p.discount_percent, item_floor, mode, top));
        let mut cheaper_alert = None;
        let gg = lows.get(&d.appid).and_then(|g| g.as_ref());
        if silent {
            next = silence_state(next, p.discount_percent);
        } else if wishlist.contains(&d.appid) {
            let (cheaper, state) = judge_cheaper(next.cheaper, p, gg, threshold, extra_cost);
            next.cheaper = state;
            cheaper_alert = cheaper.zip(gg);
        }
        let from = s.alerts.len();
        s.alerts
            .extend(item_alerts(d, p, silent, alert, cheaper_alert, extra_cost));
        for a in &mut s.alerts[from..] {
            if a.appid == d.appid {
                a.low_price = sale_low_context(a.kind, a.price, low);
            }
        }
        if cheaper_alert.is_some() {
            let at = crate::sources::ggdeals::fetched_at(db, d.appid, &cc)
                .ok()
                .flatten();
            stamp_outside(&mut s.alerts[from..], d.appid, at);
        }
        states.push((d.appid, next));
    }
    if new_budget.dropped > 0 {
        log::info!(
            "price check: {} new items at their lowest price over the cap of {MAX_NEW_ALERTS}, recorded without alert",
            new_budget.dropped
        );
    }
    match bundle_step(&steam, db, &cc, &priced, &muted, threshold).await {
        Ok(a) => s.alerts.extend(a),
        Err(e) => note_error(&mut errors, e, Source::Steam),
    }
    // Official bundles for the wishlist (item 95). Runs with the alert off too (the screen uses
    // it); a Steam failure or pause keeps the last result and is not an error of the check.
    if wishlist_read {
        let listed: HashMap<u32, &AppDetails> = priced
            .iter()
            .filter(|(id, _)| wishlist.contains(id))
            .map(|(id, d)| (*id, *d))
            .collect();
        s.alerts.extend(
            crate::wishbundle::step(
                &steam, db, &cc, &listed, &wishlist, &muted, &failed, threshold,
            )
            .await,
        );
    }
    finish_errors(&mut errors, s.failed);
    // Free now first, then lowest-ever, then cheaper-outside-Steam, then sales; bigger discounts first inside a
    // kind, appid last so the order is the same on every run.
    let rank = |k: AlertKind| match k {
        AlertKind::Free => 0,
        AlertKind::Low => 1,
        AlertKind::Cheaper => 2,
        AlertKind::Bundle => 3,
        AlertKind::Released => 4,
        AlertKind::Sale => 5,
    };
    s.alerts.sort_by(|a, b| {
        rank(a.kind)
            .cmp(&rank(b.kind))
            .then(b.discount.cmp(&a.discount))
            .then(a.appid.cmp(&b.appid))
    });
    // Last on purpose: a panic in the steps above must leave the baseline as it was, so the same
    // discounts are alerted again by the next check.
    let quiet = quiet_pending(db) && !states.is_empty();
    if quiet {
        let n = s.alerts.len();
        s.alerts.clear();
        log::info!("first check after a restore: {n} alerts recorded without notifying");
    }
    store_prev(db, &states)?;
    store_seen(db, &ids);
    // Item 109: the saved wishlist follows the check (a failed save is only logged).
    if wishlist_read && !wishlist_entries.is_empty() {
        let listed: HashMap<u32, AppDetails> = found
            .items
            .iter()
            .filter(|(id, _)| wishlist.contains(id) && !failed.contains(id))
            .map(|(id, d)| (*id, d.clone()))
            .collect();
        let failed_listed: HashSet<u32> = failed
            .iter()
            .copied()
            .filter(|id| wishlist.contains(id))
            .collect();
        crate::commands::keep_wishlist_fresh(
            db,
            &crate::commands::WishlistOwner {
                steam_id: &owner_id,
                region: &cc,
                lang: &lang,
            },
            wishlist_entries,
            listed,
            &failed_listed,
            s.at,
            now(),
        );
    }
    if quiet {
        db.set_setting(QUIET_SETTING, "")?;
    }
    if !states.is_empty() && db.get_setting(BASELINE_SETTING)?.is_none() {
        db.set_setting(BASELINE_SETTING, &s.at.to_string())?;
    }
    set_errors(s, errors);
    Ok(())
}

/// Whether a restore asked for a silent first check (see `QUIET_SETTING`).
fn quiet_pending(db: &Db) -> bool {
    db.get_setting(QUIET_SETTING).ok().flatten().as_deref() == Some("1")
}

/// The error for batches lost to a Steam pause: only when something failed and the pause is on.
fn throttle_error(failed: u32, paused_until: Option<i64>) -> Option<ErrorInfo> {
    match paused_until {
        Some(until) if failed > 0 => Some(AppError::SteamRateLimited { until }.info()),
        _ => None,
    }
}

/// The pause error may come from several steps: keep one, first (it is the one that explains).
/// Without it, failed items get the generic "N items not checked".
fn finish_errors(errors: &mut Vec<ErrorInfo>, failed: u32) {
    errors.sort_by_key(|e| e.code != RATE_LIMITED);
    errors.dedup_by(|a, b| a.code == RATE_LIMITED && b.code == RATE_LIMITED);
    if failed > 0 && !errors.iter().any(|e| e.code == RATE_LIMITED) {
        errors.push(
            AppError::coded(
                Code::Network,
                Some(Source::Steam),
                format!("{failed} items not checked"),
            )
            .info(),
        );
    }
}

/// Keeps the first failure as `error` and counts the others, so a second failing source is not hidden.
fn set_errors(s: &mut CheckSummary, errors: Vec<ErrorInfo>) {
    s.more_errors = u32::try_from(errors.len().saturating_sub(1)).unwrap_or(u32::MAX);
    s.error = errors.into_iter().next();
}

/// Where the "checks are stalled" episode stands (item 89), kept in `setting`.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct StallState {
    /// Consecutive checks that failed outright (nothing priced, not a Steam pause).
    pub errors: u32,
    /// When the first of those failed (unix seconds).
    pub first_error_at: Option<i64>,
    /// The notification of this episode went out; only a good check clears it.
    pub notified: bool,
}

/// Judges one finished check for the "DealScout can't check prices" notification. Returns the new
/// state and, when the notification is due now, since when prices have been stuck. A good check
/// (it priced something) rearms; a check with nothing to do (no account, empty list) and one cut
/// short by the Steam pause (item 85, which has its own message) change nothing. An outright failure
/// counts. The notice is due at `STALL_ERRORS` failures in a row, or at the second one when the last
/// new price is older than `STALL_SECS`; either way the failures must span `STALL_MIN_SPAN`, so a
/// single failure after days with the app closed, or several manual clicks in seconds, do not warn.
/// One notice per episode.
pub fn stall_step(prev: &StallState, s: &CheckSummary) -> (StallState, Option<i64>) {
    if s.checked > 0 {
        return (StallState::default(), None);
    }
    let paused = s.error.as_ref().is_some_and(|e| e.code == RATE_LIMITED);
    if s.empty.is_some() || paused || s.error.is_none() {
        return (prev.clone(), None);
    }
    let mut next = prev.clone();
    next.errors = next.errors.saturating_add(1);
    let first = *next.first_error_at.get_or_insert(s.at);
    if next.notified || s.at - first < STALL_MIN_SPAN {
        return (next, None);
    }
    let since = if next.errors >= STALL_ERRORS {
        // The stuck period starts at the last price when there is one, else at the first failure.
        s.price_at.or(next.first_error_at)
    } else if next.errors >= 2 {
        s.price_at.filter(|p| s.at - p > STALL_SECS)
    } else {
        None
    };
    next.notified = since.is_some();
    (next, since)
}

fn load_stall(db: &Db) -> StallState {
    db.get_setting(STALL_SETTING)
        .ok()
        .flatten()
        .and_then(|j| serde_json::from_str(&j).ok())
        .unwrap_or_default()
}

/// Runs `stall_step` for a finished check, stores the episode and emits `check-stalled` (unix
/// seconds of "since") when due and notifications are on. With them off the episode stays unannounced.
fn stall_check(app: &AppHandle, db: &Db, s: &CheckSummary) {
    let prev = load_stall(db);
    let (mut next, since) = stall_step(&prev, s);
    let announce = since.filter(|_| notify_enabled(db));
    if since.is_some() && announce.is_none() {
        next.notified = false;
    }
    if next != prev
        && let Ok(json) = serde_json::to_string(&next)
        && let Err(e) = db.set_setting(STALL_SETTING, &json)
    {
        log::warn!("could not store the stalled-checks state: {e}");
    }
    if let Some(since) = announce {
        let _ = app.emit("check-stalled", since);
    }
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
    log::info!("price check started (fresh: {fresh})");
    // Its own task: a panic inside the check becomes a failed summary instead of ending the caller
    // (the 6 h loop, the tray click or the command). The stored baseline is only written near the
    // end of a good check, so a crash leaves it as it was.
    let mut summary = match guard::catch_panic(check(app.clone(), fresh)).await {
        Ok(s) => s,
        Err(msg) => {
            log::error!("price check crashed: {msg}");
            crashed_summary()
        }
    };
    log_summary(&summary);
    let db = app.state::<Db>();
    let prev_summary = last_summary(&db).ok().flatten();
    carry_price_at(prev_summary.as_ref(), &mut summary);
    summary.throttled_in_a_row = if summary
        .error
        .as_ref()
        .is_some_and(|e| e.code == RATE_LIMITED)
    {
        prev_summary.map_or(0, |p| p.throttled_in_a_row) + 1
    } else {
        0
    };
    db.set_setting(LAST_SETTING, &serde_json::to_string(&summary)?)?;
    // The history is a convenience: failing to write it must not lose the summary or the alert.
    if let Err(e) = log_alerts(&db, summary.at, &summary.alerts) {
        log::warn!("could not add alerts to the history: {e}");
    }
    if !summary.alerts.is_empty() && notify_enabled(&db) {
        let _ = app.emit("price-alerts", &summary.alerts);
    }
    stall_check(app, &db, &summary);
    drop(_guard);
    let _ = app.emit("watch-updated", ());
    Ok(summary)
}

/// What the log says about a finished check: counts and the first error, never item names.
fn log_summary(s: &CheckSummary) {
    let first = s
        .error
        .as_ref()
        .map(|e| format!("{}: {}", e.code, e.message))
        .unwrap_or_else(|| "none".into());
    log::info!(
        "price check finished: {} checked, {} failed, {} alerts, {} more errors, first error: {first}",
        s.checked,
        s.failed,
        s.alerts.len(),
        s.more_errors
    );
}

/// The summary kept when a check (or the loop around it) panicked: nothing counts as checked and
/// the error makes the next try come after `RETRY_AFTER_FAILURE`.
fn crashed_summary() -> CheckSummary {
    CheckSummary {
        at: now(),
        error: Some(
            AppError::coded(Code::Internal, None, "the price check stopped unexpectedly").info(),
        ),
        ..Default::default()
    }
}

/// Stores `crashed_summary` so the screen shows the failure and the retry timer starts.
fn record_crash(app: &AppHandle) {
    if let Some(db) = app.try_state::<Db>() {
        let mut s = crashed_summary();
        carry_price_at(last_summary(&db).ok().flatten().as_ref(), &mut s);
        if let Ok(json) = serde_json::to_string(&s) {
            let _ = db.set_setting(LAST_SETTING, &json);
        }
        // A task that keeps crashing outside the check is a stalled check too.
        stall_check(app, &db, &s);
    }
    let _ = app.emit("watch-updated", ());
}

/// One pass of the periodic loop: waits until a check is due, runs it, and returns (the caller
/// asks again, so changes to the interval and a finished scan are noticed).
async fn tick(app: &AppHandle) {
    // The daily database backup rides on this loop (a no-op unless one is due; item 72).
    crate::backup::auto(app).await;
    // Old cache entries leave once a day (a no-op unless 24 h passed; item 75).
    crate::cleanup::auto(app).await;
    let db = app.state::<Db>();
    let hours = interval_hours(&db).unwrap_or(DEFAULT_HOURS);
    let last = last_summary(&db).ok().flatten();
    let starts = app.state::<WatchState>().sale_starts();
    let due = next_due_with_sales(last.as_ref(), hours, &starts, now());
    let wait = due - now();
    if wait > 0 {
        tokio::time::sleep(Duration::from_secs(wait.min(MAX_SLEEP) as u64)).await;
        return;
    }
    // A scan uses the same Steam rate limit; wait for it to finish.
    if app.state::<ScanState>().is_running() {
        tokio::time::sleep(BUSY_RETRY).await;
        return;
    }
    // Around a seasonal sale's start the cached prices may predate it: refetch them (item 94).
    let fresh = sale_needs_fresh(last.as_ref(), &starts, now());
    if let Err(e) = run_and_emit(app, fresh).await {
        log::warn!("price check skipped: {e}");
        tokio::time::sleep(BUSY_RETRY).await;
    }
}

/// The periodic loop, started once at app setup. Each pass is supervised: a panic is logged,
/// shown as a failed check and followed by a pause, never the end of the loop.
pub fn spawn(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(STARTUP_DELAY).await;
        let for_tick = app.clone();
        let for_failure = app.clone();
        guard::supervise(
            move || {
                let app = for_tick.clone();
                async move { tick(&app).await }
            },
            BUSY_RETRY,
            || true,
            move |_| record_crash(&for_failure),
        )
        .await;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_quiet_marker_is_read_from_the_setting() {
        let db = Db::open_in_memory().unwrap();
        assert!(!quiet_pending(&db));
        db.set_setting(QUIET_SETTING, "1").unwrap();
        assert!(quiet_pending(&db));
        db.set_setting(QUIET_SETTING, "").unwrap();
        assert!(!quiet_pending(&db));
    }

    #[test]
    fn a_crashed_check_counts_nothing_and_is_retried_soon() {
        let s = crashed_summary();
        assert_eq!((s.checked, s.failed, s.alerts.len()), (0, 0, 0));
        assert!(s.empty.is_none(), "it is a failure, not an empty check");
        assert_eq!(s.error.as_ref().map(|e| e.code.as_str()), Some("internal"));
        assert_eq!(next_due(Some(&s), 6), s.at + RETRY_AFTER_FAILURE);
    }

    #[test]
    fn a_crash_summary_is_stored_without_touching_the_baseline() {
        let db = Db::open_in_memory().unwrap();
        store_prev(
            &db,
            &[(
                7,
                Prev {
                    discount: 50,
                    final_: 500,
                    currency: "USD".into(),
                    low_notified: true,
                    cheaper: None,
                },
            )],
        )
        .unwrap();
        db.set_setting(
            LAST_SETTING,
            &serde_json::to_string(&crashed_summary()).unwrap(),
        )
        .unwrap();
        let prev = load_prev(&db).unwrap();
        assert_eq!(prev.get(&7).map(|p| p.final_), Some(500));
        let last = last_summary(&db).unwrap().unwrap();
        assert_eq!(last.checked, 0);
        assert!(last.error.is_some());
    }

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
            coming_soon: false,
            release: None,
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
        let (alert, state) = judge_cheaper(None, &price(0, 5000), None, 20, 0.0);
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
        let loud = item_alerts(&d, &p, false, Some(AlertKind::Sale), Some((40, &gg)), 0.0);
        assert_eq!(loud.len(), 2);
        assert!(item_alerts(&d, &p, true, Some(AlertKind::Sale), Some((40, &gg)), 0.0).is_empty());
    }

    #[test]
    fn muted_many_is_one_all_or_nothing_write() {
        let db = Db::open_in_memory().unwrap();
        let mk = |appid: u32, name: &str| Muted {
            appid,
            name: name.into(),
        };
        let l = set_muted_many(&db, &[mk(1, " A "), mk(2, "B"), mk(1, "A2")], true).unwrap();
        assert_eq!(l, vec![mk(2, "B"), mk(1, "A2")]);
        // An invalid entry rejects the batch and leaves the list as it was.
        assert!(set_muted_many(&db, &[mk(3, "C"), mk(4, "  ")], true).is_err());
        assert!(set_muted_many(&db, &[mk(0, "x")], true).is_err());
        assert_eq!(muted_list(&db).unwrap(), l);
        // Unmuting needs no name and ignores ids that are not there.
        let l = set_muted_many(&db, &[mk(1, ""), mk(99, "")], false).unwrap();
        assert_eq!(l, vec![mk(2, "B")]);
        // A full list rejects the batch.
        let many: Vec<Muted> = (1..=MAX_MUTED as u32 + 1)
            .map(|i| mk(i + 1000, "n"))
            .collect();
        assert!(set_muted_many(&db, &many, true).is_err());
        assert_eq!(muted_list(&db).unwrap(), l);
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
    fn a_hundred_percent_sale_already_alerts_like_any_sale() {
        // Behaviour before the "free now" kind existed: no guard on a final price of 0.
        let free = price(100, 0);
        let (a, n) = judge(Some(&prev(0, false)), &free, None);
        assert_eq!(a, Some(AlertKind::Sale));
        assert_eq!((n.discount, n.final_), (100, 0));
        let (a, _) = judge(Some(&prev(0, false)), &free, Some(0));
        assert_eq!(a, Some(AlertKind::Low));
        // Already 100% at the previous check, or the first sighting: no alert.
        assert_eq!(judge(Some(&prev(100, false)), &free, None).0, None);
        assert_eq!(judge(None, &free, None).0, None);
    }

    #[test]
    fn free_now_needs_a_paid_item_at_exactly_zero() {
        let d = details(1, None);
        assert!(is_free_now(&d, &price(100, 0)));
        assert!(!is_free_now(&d, &price(99, 100)));
        assert!(!is_free_now(&d, &price(0, 0)));
        let mut base0 = price(100, 0);
        base0.initial = 0;
        assert!(!is_free_now(&d, &base0));
        let mut f2p = details(2, None);
        f2p.is_free = true;
        assert!(!is_free_now(&f2p, &price(100, 0)));
    }

    #[test]
    fn free_now_replaces_one_sale_or_low_alert_and_respects_mutes() {
        let d = details(1, None);
        let free = price(100, 0);
        let sale = Some(AlertKind::Sale);
        assert_eq!(free_alert(sale, &d, &free), Some(AlertKind::Free));
        assert_eq!(
            free_alert(Some(AlertKind::Low), &d, &free),
            Some(AlertKind::Free)
        );
        assert_eq!(free_alert(None, &d, &free), None);
        assert_eq!(free_alert(sale, &d, &price(50, 5000)), sale);
        let alerts = item_alerts(&d, &free, false, free_alert(sale, &d, &free), None, 0.0);
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].kind, AlertKind::Free);
        assert_eq!((alerts[0].discount, alerts[0].price), (100, 0));
        assert!(item_alerts(&d, &free, true, free_alert(sale, &d, &free), None, 0.0).is_empty());
    }

    #[test]
    fn free_alerts_round_trip_through_the_log() {
        let db = Db::open_in_memory().unwrap();
        let d = details(1, None);
        let a = item_alerts(&d, &price(100, 0), false, Some(AlertKind::Free), None, 0.0);
        log_alerts(&db, 100, &a).unwrap();
        assert_eq!(alert_log(&db).unwrap()[0].alert.kind, AlertKind::Free);
    }

    #[test]
    fn new_item_at_its_lowest_alerts_once_after_the_baseline() {
        let p = price(50, 5000);
        let mut b = NewBudget::new(true, 10);
        let (a, n) = judge_capped(None, &p, Some(5000), false, &mut b);
        assert_eq!(a, Some(AlertKind::Low));
        assert!(n.low_notified, "not re-alerted by the next check");
        assert_eq!(judge(Some(&n), &p, Some(5000)).0, None);
    }

    #[test]
    fn new_item_before_the_baseline_is_silent() {
        let mut b = NewBudget::new(false, 10);
        let (a, n) = judge_capped(None, &price(50, 5000), Some(5000), false, &mut b);
        assert_eq!(a, None);
        assert!(n.low_notified);
        assert_eq!(b.left, 10);
    }

    #[test]
    fn new_item_on_an_ordinary_sale_or_without_history_is_silent() {
        let mut b = NewBudget::new(true, 10);
        assert_eq!(
            judge_capped(None, &price(50, 5000), Some(4000), false, &mut b).0,
            None
        );
        assert_eq!(
            judge_capped(None, &price(50, 5000), None, false, &mut b).0,
            None
        );
        assert_eq!(
            judge_capped(None, &price(0, 5000), Some(5000), false, &mut b).0,
            None
        );
        assert_eq!((b.left, b.dropped), (10, 0));
    }

    #[test]
    fn new_item_alerts_are_capped_per_check() {
        let mut b = NewBudget::new(true, 2);
        let p = price(50, 5000);
        let alerts: Vec<_> = (0..4)
            .map(|_| judge_capped(None, &p, Some(5000), false, &mut b))
            .collect();
        assert_eq!(alerts.iter().filter(|(a, _)| a.is_some()).count(), 2);
        assert_eq!(b.dropped, 2);
        assert!(
            alerts[3].1.low_notified,
            "the excess is recorded, never alerted later"
        );
    }

    #[test]
    fn muted_new_items_alert_nothing_and_keep_the_allowance() {
        let mut b = NewBudget::new(true, 1);
        let (a, n) = judge_capped(None, &price(50, 5000), Some(5000), true, &mut b);
        assert_eq!((a, b.left, b.dropped), (None, 1, 0));
        assert!(n.low_notified);
    }

    #[test]
    fn another_currency_or_stored_state_does_not_count_as_new() {
        let mut b = NewBudget::new(true, 10);
        let mut usd = prev(0, false);
        usd.currency = "EUR".into();
        assert_eq!(
            judge_capped(Some(&usd), &price(50, 5000), Some(5000), false, &mut b).0,
            None
        );
        // Stored state of the same currency follows the normal rule (not the new-item one).
        assert_eq!(
            judge_capped(
                Some(&prev(0, false)),
                &price(50, 5000),
                Some(5000),
                false,
                &mut b
            )
            .0,
            Some(AlertKind::Low)
        );
        assert_eq!(b.left, 10);
    }

    #[test]
    fn new_item_free_now_becomes_the_free_alert() {
        let p = price(100, 0);
        let mut d = details(1, None);
        d.price = Some(p.clone());
        let mut b = NewBudget::new(true, 10);
        let (a, _) = judge_capped(None, &p, Some(0), false, &mut b);
        assert_eq!(a, Some(AlertKind::Low));
        assert_eq!(free_alert(a, &d, &p), Some(AlertKind::Free));
    }

    #[test]
    fn baseline_is_derived_from_stored_state_or_the_marker() {
        let db = Db::open_in_memory().unwrap();
        let none = HashMap::new();
        assert!(!baseline_done(&db, &none));
        db.set_setting(BASELINE_SETTING, "1").unwrap();
        assert!(baseline_done(&db, &none));
        let db2 = Db::open_in_memory().unwrap();
        let existing = HashMap::from([(7, prev(0, false))]);
        assert!(
            baseline_done(&db2, &existing),
            "installs from before the marker"
        );
    }

    fn cand(appid: u32, discount: u32) -> LowCandidate {
        LowCandidate {
            appid,
            discount,
            is_new: false,
        }
    }

    #[test]
    fn lookups_under_the_budget_are_all_kept() {
        let c = [cand(1, 10), cand(2, 90)];
        let (ids, out) = pick_lookups(&c, &HashMap::new(), 5);
        assert_eq!((ids, out), (vec![2, 1], 0));
    }

    #[test]
    fn lookup_budget_is_half_top_half_oldest() {
        // Discounts fall with the id; ids 5..8 were looked up earlier than 3 and 4.
        let c: Vec<_> = (1..=8).map(|i| cand(i, 90 - i * 5)).collect();
        let seen = HashMap::from([(3, 500), (4, 600), (5, 100), (6, 200), (7, 300)]);
        let (ids, out) = pick_lookups(&c, &seen, 4);
        // Top 2 by discount (1, 2); then the oldest: never looked up (8), then 5.
        assert_eq!(ids, vec![1, 2, 8, 5]);
        assert_eq!(out, 4);
    }

    #[test]
    fn new_items_go_to_the_top_of_the_budget() {
        let mut c: Vec<_> = (1..=6).map(|i| cand(i, 50)).collect();
        c[5].is_new = true;
        c[5].discount = 5;
        let (ids, _) = pick_lookups(&c, &HashMap::new(), 2);
        assert_eq!(ids[0], 6);
    }

    #[test]
    fn rotation_reaches_every_item_and_never_passes_the_budget() {
        let c: Vec<_> = (1..=23).map(|i| cand(i, 1 + i % 7)).collect();
        let mut seen: HashMap<u32, i64> = HashMap::new();
        let mut covered: HashSet<u32> = HashSet::new();
        let mut rounds = 0;
        while covered.len() < c.len() {
            rounds += 1;
            assert!(rounds <= 12, "rotation must finish");
            let (ids, _) = pick_lookups(&c, &seen, 6);
            assert!(ids.len() <= 6);
            for id in &ids {
                seen.insert(*id, rounds as i64);
                covered.insert(*id);
            }
        }
    }

    #[test]
    fn rotation_cursor_survives_between_checks() {
        let db = Db::open_in_memory().unwrap();
        assert!(load_lookup_at(&db).is_empty());
        store_lookup_at(&db, load_lookup_at(&db), &[1, 2], 1_000_000);
        store_lookup_at(&db, load_lookup_at(&db), &[3], 1_000_100);
        let m = load_lookup_at(&db);
        assert_eq!((m.get(&1), m.get(&3)), (Some(&1_000_000), Some(&1_000_100)));
        // Stale entries are dropped.
        store_lookup_at(
            &db,
            load_lookup_at(&db),
            &[4],
            1_000_100 + LOOKUP_AT_KEEP + 1,
        );
        assert_eq!(
            load_lookup_at(&db).keys().copied().collect::<Vec<_>>(),
            vec![4]
        );
    }

    #[test]
    fn item_left_out_keeps_its_state_and_alerts_when_reached() {
        // Not looked up (no history): the stored state stays eligible for "lowest".
        let (a, n) = judge(Some(&prev(0, false)), &price(50, 5000), None);
        assert_eq!(a, Some(AlertKind::Sale));
        assert!(!n.low_notified);
        let (a, _) = judge(Some(&n), &price(50, 5000), Some(5000));
        assert_eq!(a, Some(AlertKind::Low));
    }

    #[test]
    fn unlooked_first_sighting_stays_in_the_rotation() {
        let (_, mut n) = judge(None, &price(50, 5000), None);
        assert!(n.low_notified);
        reopen_unlooked(&mut n, true, false);
        assert!(!n.low_notified);
        let (a, _) = judge(Some(&n), &price(50, 5000), Some(5000));
        assert_eq!(a, Some(AlertKind::Low));
        let (_, mut n) = judge(None, &price(50, 5000), None);
        reopen_unlooked(&mut n, true, true);
        assert!(n.low_notified, "looked up, no history: stays quiet");
    }

    #[test]
    fn seen_ids_only_grow() {
        let db = Db::open_in_memory().unwrap();
        store_seen(&db, &[1, 2]);
        store_seen(&db, &[3]);
        assert_eq!(load_seen(&db), HashSet::from([1, 2, 3]));
    }

    #[test]
    fn new_items_spend_the_allowance_best_first() {
        let mk = |appid: u32, disc: u32, fin: i64| {
            let mut d = details(appid, None);
            d.price = Some(Price {
                initial: 5000,
                ..price(disc, fin)
            });
            d
        };
        let mut v = [
            mk(1, 5, 4750),
            mk(2, 90, 500),
            mk(3, 100, 0),
            mk(4, 90, 500),
        ];
        v.sort_by(new_alert_order);
        let ids: Vec<u32> = v.iter().map(|d| d.appid).collect();
        assert_eq!(ids, vec![3, 2, 4, 1]);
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
            bundle_name: None,
            low_price: None,
            bundle_items: None,
            outside_at: None,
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
            0.0,
        )
    }

    #[test]
    fn cheaper_percent_is_floored_and_needs_same_currency() {
        let steam = price(0, 10000);
        assert_eq!(
            cheaper_percent(&steam, Some(&gg("BRL", Some(7001))), 0.0),
            Some(29)
        );
        assert_eq!(
            cheaper_percent(&steam, Some(&gg("BRL", Some(7000))), 0.0),
            Some(30)
        );
        assert_eq!(
            cheaper_percent(&steam, Some(&gg("USD", Some(100))), 0.0),
            None
        );
        assert_eq!(cheaper_percent(&steam, Some(&gg("BRL", None)), 0.0), None);
        assert_eq!(cheaper_percent(&steam, None, 0.0), None);
        assert_eq!(
            cheaper_percent(&price(0, 0), Some(&gg("BRL", Some(0))), 0.0),
            None
        );
        // Steam itself is the cheapest (or tied): not cheaper.
        assert_eq!(
            cheaper_percent(&steam, Some(&gg("BRL", Some(10000))), 0.0),
            Some(0)
        );
        assert_eq!(
            cheaper_percent(&steam, Some(&gg("BRL", Some(12000))), 0.0),
            Some(0)
        );
    }

    #[test]
    fn outside_price_adds_the_extra_cost_rounded_to_the_cent() {
        assert_eq!(outside_price(10000, 0.0), 10000);
        assert_eq!(outside_price(10000, 4.0), 10400);
        assert_eq!(outside_price(10000, 4.5), 10450);
        assert_eq!(outside_price(999, 0.5), 1004); // 1003.995
        assert_eq!(outside_price(0, 20.0), 0);
    }

    #[test]
    fn extra_cost_makes_outside_stores_less_cheap() {
        let steam = price(0, 10000);
        let g = gg("BRL", Some(9700));
        assert_eq!(cheaper_percent(&steam, Some(&g), 0.0), Some(3));
        // 97.00 + 4% = 100.88: no longer cheaper than Steam.
        assert_eq!(cheaper_percent(&steam, Some(&g), 4.0), Some(0));
        let g = gg("BRL", Some(7000));
        assert_eq!(cheaper_percent(&steam, Some(&g), 4.0), Some(27));
        // The alert threshold works on the effective gap.
        assert_eq!(
            judge_cheaper(Some(0), &steam, Some(&g), 30, 4.0),
            (None, Some(27))
        );
        assert_eq!(
            judge_cheaper(Some(0), &steam, Some(&g), 30, 0.0),
            (Some(30), Some(30))
        );
    }

    #[test]
    fn cheaper_alert_carries_the_effective_price() {
        let d = details(11, Some(10));
        let p = price(0, 10000);
        let g = gg("BRL", Some(7000));
        let a = item_alerts(&d, &p, false, None, Some((27, &g)), 4.0);
        assert_eq!(a[0].price, 7280);
        assert_eq!(a[0].steam_price, Some(10000));
    }

    #[test]
    fn sales_notify_is_on_by_default_and_can_be_turned_off() {
        let db = Db::open_in_memory().unwrap();
        assert!(flag(&db, SALES_NOTIFY_SETTING));
        save_sales_notify(&db, false).unwrap();
        assert!(!flag(&db, SALES_NOTIFY_SETTING));
        save_sales_notify(&db, true).unwrap();
        assert!(flag(&db, SALES_NOTIFY_SETTING));
    }

    #[test]
    fn extra_cost_setting_is_validated_and_defaults_to_off() {
        let db = Db::open_in_memory().unwrap();
        assert_eq!(extra_cost_pct(&db), 0.0);
        save_extra_cost(&db, 4.5).unwrap();
        assert_eq!(extra_cost_pct(&db), 4.5);
        assert!(save_extra_cost(&db, 20.5).is_err());
        assert!(save_extra_cost(&db, -1.0).is_err());
        assert!(save_extra_cost(&db, 3.3).is_err());
        assert!(save_extra_cost(&db, f64::NAN).is_err());
        assert_eq!(extra_cost_pct(&db), 4.5);
        db.set_setting("extra_cost_pct", "99").unwrap();
        assert_eq!(extra_cost_pct(&db), 0.0);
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

    fn no_ids() -> HashSet<u32> {
        HashSet::new()
    }

    #[test]
    fn wish_queue_filters_dedupes_and_orders_by_age() {
        let wishlist: HashSet<u32> = [1, 2, 3, 4, 5, 6].into();
        let skip: HashSet<u32> = [2].into();
        // 9 is not in the wishlist (DLC only), 3 has no price, 2 is a sale candidate.
        let items = [
            (5, 100),
            (1, 100),
            (2, 100),
            (3, 0),
            (9, 100),
            (4, 100),
            (1, 100),
            (6, 100),
        ];
        // Never compared first (appid order), then the oldest; 6 has a valid cached answer.
        let last: HashMap<u32, i64> = [(1, 500), (4, 100)].into();
        let cached: HashSet<u32> = [6].into();
        assert_eq!(
            wish_queue(&items, &wishlist, &skip, &cached, &last),
            (vec![6], vec![5, 4, 1])
        );
        assert_eq!(
            wish_queue(&items, &wishlist, &skip, &no_ids(), &HashMap::new()).1,
            vec![1, 4, 5, 6]
        );
    }

    #[test]
    fn newest_stamp_of_any_lookup_counts() {
        let low: HashMap<u32, i64> = [(1, 10), (2, 50)].into();
        let wish: HashMap<u32, i64> = [(1, 30), (3, 5)].into();
        let m = newest_stamps(&low, &wish);
        assert_eq!((m[&1], m[&2], m[&3]), (30, 50, 5));
    }

    #[test]
    fn quota_split_reserves_places_for_the_wishlist() {
        assert_eq!(low_budget(0), 500);
        assert_eq!(low_budget(30), 470);
        assert_eq!(low_budget(417), 400);
        assert_eq!(low_budget(100), 400);
        assert_eq!(low_budget(101), 400);
    }

    /// One simulated check with the same arithmetic as `check_into`. Returns (candidates looked up,
    /// wishes looked up).
    fn round(
        cands: &[LowCandidate],
        wishes: &[u32],
        low_at: &mut HashMap<u32, i64>,
        wish_at: &mut HashMap<u32, i64>,
        cached: &HashSet<u32>,
        at: i64,
    ) -> (Vec<u32>, Vec<u32>) {
        let wishlist: HashSet<u32> = wishes
            .iter()
            .chain(cands.iter().map(|c| &c.appid))
            .copied()
            .collect();
        let skip: HashSet<u32> = cands.iter().map(|c| c.appid).collect();
        let items: Vec<(u32, i64)> = wishlist.iter().map(|&i| (i, 100)).collect();
        let (free, queue) = wish_queue(
            &items,
            &wishlist,
            &skip,
            cached,
            &newest_stamps(low_at, wish_at),
        );
        let (lookups, _) = pick_lookups(cands, low_at, low_budget(queue.len()));
        let room = MAX_LOW_LOOKUPS - lookups.len();
        let paid: Vec<u32> = queue.into_iter().take(room).collect();
        for &i in &lookups {
            low_at.insert(i, at);
        }
        for &i in &paid {
            wish_at.insert(i, at);
        }
        let _ = free;
        (lookups, paid)
    }

    fn cand_of(appid: u32) -> LowCandidate {
        LowCandidate {
            appid,
            discount: 10 + appid % 80,
            is_new: false,
        }
    }

    #[test]
    fn rotation_reaches_every_wish_in_five_rounds_and_every_candidate_in_three() {
        let cands: Vec<LowCandidate> = (1..=465).map(cand_of).collect();
        let wishes: Vec<u32> = (10_001..=10_417).collect();
        let (mut low_at, mut wish_at) = (HashMap::new(), HashMap::new());
        let (mut seen_c, mut seen_w) = (HashSet::new(), HashSet::new());
        let (mut all_c_at, mut all_w_at) = (None, None);
        for r in 1..=6 {
            let (c, w) = round(&cands, &wishes, &mut low_at, &mut wish_at, &no_ids(), r);
            assert!(c.len() + w.len() <= MAX_LOW_LOOKUPS);
            assert!(w.len() <= WISH_RESERVE);
            seen_c.extend(c);
            seen_w.extend(w);
            if seen_c.len() == 465 && all_c_at.is_none() {
                all_c_at = Some(r);
            }
            if seen_w.len() == 417 && all_w_at.is_none() {
                all_w_at = Some(r);
            }
        }
        assert!(all_c_at.unwrap() <= 3, "candidates: {all_c_at:?}");
        assert!(all_w_at.unwrap() <= 5, "wishes: {all_w_at:?}");
    }

    #[test]
    fn few_candidates_leave_their_places_to_the_wishlist() {
        let cands: Vec<LowCandidate> = (1..=50).map(cand_of).collect();
        let wishes: Vec<u32> = (10_001..=10_900).collect();
        let (c, w) = round(
            &cands,
            &wishes,
            &mut HashMap::new(),
            &mut HashMap::new(),
            &no_ids(),
            1,
        );
        assert_eq!((c.len(), w.len()), (50, 450));
        // Nothing waiting: the candidates keep the whole quota.
        let many: Vec<LowCandidate> = (1..=700).map(cand_of).collect();
        let (c, w) = round(
            &many,
            &[],
            &mut HashMap::new(),
            &mut HashMap::new(),
            &no_ids(),
            1,
        );
        assert_eq!((c.len(), w.len()), (500, 0));
    }

    #[test]
    fn wishes_with_a_valid_cached_answer_take_no_place() {
        let wishes: Vec<u32> = (10_001..=10_300).collect();
        let cached: HashSet<u32> = (10_001..=10_250).collect();
        let (_, w) = round(
            &[],
            &wishes,
            &mut HashMap::new(),
            &mut HashMap::new(),
            &cached,
            1,
        );
        // Only the 50 without a cached answer compete for places.
        assert_eq!(w, (10_251..=10_300).collect::<Vec<_>>());
    }

    #[test]
    fn gg_answer_validity_follows_the_cache_age() {
        let db = Db::open_in_memory().unwrap();
        assert!(!gg_answer_valid(&db, 7, "br", now()));
        db.cache_put("gg:7:br", "null").unwrap();
        assert!(gg_answer_valid(&db, 7, "br", now()));
        assert!(!gg_answer_valid(&db, 7, "us", now()));
        assert!(!gg_answer_valid(
            &db,
            7,
            "br",
            now() + crate::sources::ggdeals::PRICE_TTL + 5
        ));
        // An answer about to expire is not free: the lookup minutes later would refetch it.
        let near_end = crate::sources::ggdeals::PRICE_TTL - CACHE_MARGIN + 60;
        assert!(gg_answer_valid(&db, 7, "br", now() + near_end - 120));
        assert!(!gg_answer_valid(
            &db,
            7,
            "br",
            now() + near_end + CACHE_MARGIN
        ));
    }

    #[test]
    fn wish_stamps_live_apart_and_expire() {
        let db = Db::open_in_memory().unwrap();
        store_stamps(
            &db,
            CHEAPER_AT_SETTING,
            load_stamps(&db, CHEAPER_AT_SETTING),
            &[1, 2],
            1_000_000,
        );
        assert!(load_lookup_at(&db).is_empty());
        assert_eq!(load_stamps(&db, CHEAPER_AT_SETTING).len(), 2);
        store_stamps(
            &db,
            CHEAPER_AT_SETTING,
            load_stamps(&db, CHEAPER_AT_SETTING),
            &[3],
            1_000_000 + LOOKUP_AT_KEEP + 1,
        );
        assert_eq!(
            load_stamps(&db, CHEAPER_AT_SETTING)
                .keys()
                .copied()
                .collect::<Vec<_>>(),
            vec![3]
        );
    }

    #[test]
    fn first_comparison_only_records_and_a_rotation_does_not_repeat_alerts() {
        // Never compared (older versions only reached a few): baseline, no alert, so no flood.
        assert_eq!(cheaper_now(None, 7000, 20), (None, Some(30)));
        // Back in the rotation with the same gap: no new alert.
        assert_eq!(cheaper_now(Some(30), 7000, 20), (None, Some(30)));
        // Not consulted in this round (no data): the stored state stays.
        let steam = price(0, 10000);
        assert_eq!(
            judge_cheaper(Some(30), &steam, None, 20, 0.0),
            (None, Some(30))
        );
    }

    #[test]
    fn old_summary_without_unchecked_wishes_reads_as_none() {
        let s: CheckSummary =
            serde_json::from_str(r#"{"at":1,"checked":2,"failed":0,"alerts":[],"error":null}"#)
                .unwrap();
        assert_eq!(s.unchecked_wishes, None);
        let mut s = s;
        s.unchecked_wishes = Some(12);
        let back: CheckSummary = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back.unchecked_wishes, Some(12));
    }

    #[test]
    fn cheaper_keeps_state_without_usable_data_and_is_off_at_zero() {
        let steam = price(0, 10000);
        assert_eq!(
            judge_cheaper(Some(30), &steam, None, 20, 0.0),
            (None, Some(30))
        );
        assert_eq!(judge_cheaper(None, &steam, None, 20, 0.0), (None, None));
        let none = gg("BRL", None);
        assert_eq!(
            judge_cheaper(Some(30), &steam, Some(&none), 20, 0.0),
            (None, Some(30))
        );
        let usd = gg("USD", Some(10));
        assert_eq!(
            judge_cheaper(Some(0), &steam, Some(&usd), 20, 0.0),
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
            bundle_name: None,
            low_price: None,
            bundle_items: None,
            outside_at: None,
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

    fn game_bundle(missing: &[u32], price: i64, disc: u32, whole: bool, other: u32) -> GameBundle {
        GameBundle {
            game_appid: 10,
            bundleid: 500,
            name: "Big Pack".into(),
            missing: missing.to_vec(),
            other_unowned: other,
            final_price: price,
            bundle_discount_pct: disc,
            must_purchase_as_set: whole,
        }
    }
    fn dlc(appid: u32, final_: i64, free: bool) -> AppDetails {
        let mut d = details(appid, Some(10));
        d.is_free = free;
        d.price = if free || final_ == 0 {
            None
        } else {
            Some(price(0, final_))
        };
        d
    }
    fn index(v: &[AppDetails]) -> HashMap<u32, &AppDetails> {
        v.iter().map(|d| (d.appid, d)).collect()
    }

    #[test]
    fn bundle_cost_applies_the_discount_to_what_is_missing() {
        let v = [dlc(1, 4000, false), dlc(2, 6000, false)];
        let c = bundle_cost(&game_bundle(&[1, 2, 2], 99999, 30, false, 0), &index(&v)).unwrap();
        assert_eq!((c.count, c.separate, c.price), (2, 10000, 7000));
        assert!(!c.incomplete);
        assert_eq!(c.currency, "BRL");
        assert_eq!(saving_percent(c.separate, c.price), 30);
    }

    #[test]
    fn bundle_sold_whole_costs_its_full_price() {
        let v = [dlc(1, 4000, false), dlc(2, 6000, false)];
        let c = bundle_cost(&game_bundle(&[1, 2], 8000, 30, true, 0), &index(&v)).unwrap();
        assert_eq!((c.separate, c.price), (10000, 8000));
        assert_eq!(saving_percent(c.separate, c.price), 20);
        let dear = bundle_cost(&game_bundle(&[1, 2], 12000, 0, true, 0), &index(&v)).unwrap();
        assert_eq!(saving_percent(dear.separate, dear.price), 0);
    }

    #[test]
    fn bundle_cost_ignores_free_items_and_flags_unknown_prices() {
        let v = [dlc(1, 4000, false), dlc(2, 0, true), dlc(3, 0, false)];
        let c = bundle_cost(&game_bundle(&[1, 2], 1, 50, false, 0), &index(&v)).unwrap();
        assert_eq!((c.count, c.separate, c.incomplete), (1, 4000, false));
        // 3 has no price, 9 is not known at all, other unowned apps in the bundle.
        assert!(
            bundle_cost(&game_bundle(&[1, 3], 1, 50, false, 0), &index(&v))
                .unwrap()
                .incomplete
        );
        assert!(
            bundle_cost(&game_bundle(&[1, 9], 1, 50, false, 0), &index(&v))
                .unwrap()
                .incomplete
        );
        assert!(
            bundle_cost(&game_bundle(&[1, 2], 1, 50, false, 2), &index(&v))
                .unwrap()
                .incomplete
        );
        assert_eq!(
            bundle_cost(&game_bundle(&[3, 9], 1, 50, false, 0), &index(&v)),
            None
        );
    }

    #[test]
    fn saving_percent_is_floored_and_never_negative() {
        assert_eq!(saving_percent(10000, 7001), 29);
        assert_eq!(saving_percent(10000, 10000), 0);
        assert_eq!(saving_percent(0, 0), 0);
        assert_eq!(saving_percent(5000, 9000), 0);
    }

    #[test]
    fn bundle_first_sighting_is_a_baseline_even_above_the_threshold() {
        assert_eq!(judge_bundle(None, 40, 20), (None, Some(40)));
        assert_eq!(judge_bundle(None, 5, 20), (None, Some(5)));
    }

    #[test]
    fn bundle_alerts_on_crossing_and_on_a_ten_point_gain_only() {
        assert_eq!(judge_bundle(Some(5), 25, 20), (Some(25), Some(25)));
        assert_eq!(judge_bundle(Some(25), 25, 20), (None, Some(25)));
        assert_eq!(judge_bundle(Some(25), 34, 20), (None, Some(25)));
        assert_eq!(judge_bundle(Some(25), 35, 20), (Some(35), Some(35)));
        // Below the threshold: the real value is stored, and crossing again alerts.
        assert_eq!(judge_bundle(Some(30), 10, 20), (None, Some(10)));
        assert_eq!(judge_bundle(Some(10), 22, 20), (Some(22), Some(22)));
        // Off: nothing changes.
        assert_eq!(judge_bundle(Some(10), 50, 0), (None, Some(10)));
    }

    #[test]
    fn bundle_alerts_build_the_alert_and_respect_mutes_and_state() {
        let v = [dlc(1, 4000, false), dlc(2, 6000, false)];
        let items = index(&v);
        let names: HashMap<u32, String> = [(10, "Base Game".to_string())].into();
        let b = [game_bundle(&[1, 2], 99999, 30, false, 0)];
        let none = HashMap::new();
        // First sighting: baseline only.
        let (a, st) = bundle_alerts(&b, &names, &items, &none, &HashSet::new(), 20);
        assert!(a.is_empty());
        assert_eq!(st, vec![((500, 10), Some(30))]);
        // Known below the threshold: alerts with the bundle's data.
        let prev: HashMap<BundleKey, u32> = [((500, 10), 5)].into();
        let (a, st) = bundle_alerts(&b, &names, &items, &prev, &HashSet::new(), 20);
        assert_eq!(st, vec![((500, 10), Some(30))]);
        assert_eq!(a.len(), 1);
        let al = &a[0];
        assert_eq!(
            (al.appid, al.kind, al.discount),
            (10, AlertKind::Bundle, 30)
        );
        assert_eq!((al.price, al.steam_price), (7000, Some(10000)));
        assert_eq!(al.name, "Base Game");
        assert_eq!(al.bundle_name.as_deref(), Some("Big Pack"));
        assert_eq!(
            al.url.as_deref(),
            Some("https://store.steampowered.com/bundle/500/")
        );
        // Muted base game: no alert, state forgotten.
        let muted: HashSet<u32> = [10].into();
        let (a, st) = bundle_alerts(&b, &names, &items, &prev, &muted, 20);
        assert!(a.is_empty());
        assert_eq!(st, vec![((500, 10), None)]);
        // Incomplete comparison: nothing, state untouched.
        let inc = [game_bundle(&[1, 2], 1, 30, false, 1)];
        let (a, st) = bundle_alerts(&inc, &names, &items, &prev, &HashSet::new(), 20);
        assert!(a.is_empty() && st.is_empty());
    }

    #[test]
    fn bundle_prices_come_from_the_scan_and_fresh_wins() {
        let mk = |a, f| crate::scan::MissingDlc {
            game_appid: 10,
            game_name: "G".into(),
            dlc: dlc(a, f, false),
            covered_by: if a == 2 {
                vec!["Pass".into()]
            } else {
                Vec::new()
            },
            includes: Vec::new(),
        };
        let scanned = [mk(1, 4000), mk(2, 6000)];
        let newer = [dlc(1, 3000, false)];
        let m = bundle_price_map(&scanned, &index(&newer));
        assert_eq!(m[&1].price.as_ref().unwrap().final_, 3000);
        // A covered item (absent from the price check) still gets its saved price.
        assert_eq!(m[&2].price.as_ref().unwrap().final_, 6000);
        let b = game_bundle(&[1, 2], 99999, 30, false, 0);
        assert!(!bundle_cost(&b, &m).unwrap().incomplete);
        assert!(bundle_cost(&b, &index(&newer)).unwrap().incomplete);
    }

    #[test]
    fn the_scan_time_is_read_without_the_rest() {
        assert_eq!(
            scan_time_of(r#"{"items":[{"x":1}],"failedGames":0,"scannedAt":1700000000}"#),
            1_700_000_000
        );
        // Saved before the field existed, damaged, or nonsense: unknown (0), never an error.
        assert_eq!(scan_time_of(r#"{"items":[]}"#), 0);
        assert_eq!(scan_time_of("not json"), 0);
        assert_eq!(scan_time_of(""), 0);
        assert_eq!(scan_time_of(r#"{"scannedAt":-5}"#), 0);
        assert_eq!(scan_time_of(r#"{"scannedAt":"soon"}"#), 0);
    }

    #[test]
    fn the_stored_scan_time_comes_from_the_saved_scan() {
        let db = Db::open_in_memory().unwrap();
        assert_eq!(stored_scan_at(&db), 0);
        db.cache_put(
            crate::scan::LAST_SCAN_KEY,
            r#"{"items":[],"scannedAt":1234}"#,
        )
        .unwrap();
        assert_eq!(stored_scan_at(&db), 1234);
        db.cache_put(crate::scan::LAST_SCAN_KEY, "{broken").unwrap();
        assert_eq!(stored_scan_at(&db), 0);
    }

    #[test]
    fn only_cheaper_alerts_get_the_price_time() {
        let d = details(11, Some(10));
        let g = gg("BRL", Some(7000));
        let mut a = item_alerts(
            &d,
            &price(50, 10000),
            false,
            Some(AlertKind::Sale),
            Some((27, &g)),
            0.0,
        );
        assert_eq!(a.len(), 2);
        stamp_outside(&mut a, 11, Some(1_700_000_000));
        assert_eq!(a[0].outside_at, None);
        assert_eq!(a[1].outside_at, Some(1_700_000_000));
        // Another item's alert, or an unknown / zero time, is left alone.
        stamp_outside(&mut a, 99, Some(5));
        stamp_outside(&mut a, 11, Some(0));
        assert_eq!(a[1].outside_at, None);
        // An alert saved before the field existed still loads.
        let old =
            r#"{"appid":1,"name":"G","kind":"cheaper","discount":30,"price":1,"currency":"BRL"}"#;
        assert_eq!(serde_json::from_str::<Alert>(old).unwrap().outside_at, None);
    }

    #[test]
    fn old_scans_are_not_trusted_for_bundles() {
        let day = 86_400;
        assert!(scan_fresh_for_bundles(0, 99 * day));
        assert!(scan_fresh_for_bundles(100 * day, 110 * day));
        assert!(!scan_fresh_for_bundles(100 * day, 115 * day));
    }

    #[test]
    fn stale_bundle_states_are_forgotten() {
        let prev: HashMap<BundleKey, u32> =
            [((500, 10), 30), ((501, 10), 5), ((500, 11), 7)].into();
        let scanned = [game_bundle(&[1, 2], 1, 1, false, 0)];
        assert_eq!(
            stale_bundle_states(&prev, &scanned),
            vec![((500, 11), None), ((501, 10), None)]
        );
        let db = Db::open_in_memory().unwrap();
        store_bundle_state(&db, &[((1, 10), Some(30))]).unwrap();
        clear_bundle_state(&db).unwrap();
        assert!(load_bundle_state(&db).unwrap().is_empty());
    }

    #[test]
    fn bundle_state_roundtrips_and_forgets() {
        let db = Db::open_in_memory().unwrap();
        store_bundle_state(&db, &[((1, 10), Some(30)), ((2, 10), Some(5))]).unwrap();
        store_bundle_state(&db, &[((1, 10), Some(40)), ((2, 10), None)]).unwrap();
        let s = load_bundle_state(&db).unwrap();
        assert_eq!(s.len(), 1);
        assert_eq!(s[&(1, 10)], 40);
    }

    #[test]
    fn refresh_takes_current_prices_and_drops_unreturned_bundles() {
        let old = [
            game_bundle(&[1, 2], 9000, 10, false, 0),
            GameBundle {
                bundleid: 501,
                ..game_bundle(&[1, 2], 9000, 10, false, 0)
            },
        ];
        let mut d = HashMap::new();
        d.insert(
            500,
            SteamBundle {
                bundleid: 500,
                name: "Renamed".into(),
                included_appids: vec![1, 2],
                final_price: 5000,
                bundle_discount_pct: 40,
                must_purchase_as_set: true,
            },
        );
        let r = refresh_bundles(&old, &d);
        assert_eq!(r.len(), 1);
        assert_eq!((r[0].final_price, r[0].bundle_discount_pct), (5000, 40));
        assert!(r[0].must_purchase_as_set);
        assert_eq!(r[0].name, "Renamed");
        assert_eq!(r[0].missing, vec![1, 2]);
    }

    #[test]
    fn bundle_alerts_round_trip_through_the_history() {
        let db = Db::open_in_memory().unwrap();
        let al = Alert {
            appid: 10,
            name: "Base Game".into(),
            kind: AlertKind::Bundle,
            discount: 30,
            price: 7000,
            currency: "BRL".into(),
            steam_price: Some(10000),
            url: Some(bundle_url(500)),
            bundle_name: Some("Big Pack".into()),
            low_price: None,
            bundle_items: None,
            outside_at: None,
        };
        log_alerts(&db, 100, std::slice::from_ref(&al)).unwrap();
        assert_eq!(alert_log(&db).unwrap()[0].alert, al);
        let json = serde_json::to_value(&alert_log(&db).unwrap()[0]).unwrap();
        assert_eq!(json["kind"], "bundle");
        assert_eq!(json["bundleName"], "Big Pack");
    }

    fn soon(appid: u32, coming: bool) -> AppDetails {
        let mut d = details(appid, None);
        d.coming_soon = coming;
        d
    }

    #[test]
    fn release_first_sighting_is_a_baseline_never_an_alert() {
        assert_eq!(judge_release(None, true), (false, Some(true)));
        // Seen only once released: nothing to remember, nothing to say.
        assert_eq!(judge_release(None, false), (false, None));
    }

    #[test]
    fn release_alerts_only_on_the_coming_soon_to_released_transition() {
        assert_eq!(judge_release(Some(true), false), (true, Some(false)));
        assert_eq!(judge_release(Some(true), true), (false, Some(true)));
        assert_eq!(judge_release(Some(false), false), (false, Some(false)));
        // Pushed back to unreleased, then released again: alerts again.
        assert_eq!(judge_release(Some(false), true), (false, Some(true)));
    }

    #[test]
    fn release_step_alerts_with_the_price_and_respects_mutes() {
        let mut out = soon(1, false);
        out.name = "Out Now".into();
        out.price = Some(price(0, 2990));
        let muted_item = soon(2, false);
        let items = [&out, &muted_item, &soon(3, true), &soon(4, false)];
        let prev: HashMap<u32, bool> = [(1, true), (2, true), (3, false)].into();
        let muted: HashSet<u32> = [2].into();
        let (alerts, states) = release_step(&items, &prev, &muted);
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].kind, AlertKind::Released);
        assert_eq!((alerts[0].appid, alerts[0].price), (1, 2990));
        assert_eq!(alerts[0].currency, "BRL");
        // The muted item's state is still updated; item 4 was never unreleased.
        assert_eq!(states, vec![(1, false), (2, false), (3, true)]);
    }

    #[test]
    fn release_without_a_price_yet_has_an_empty_currency() {
        let a = release_alert(&soon(7, false), false).unwrap();
        assert_eq!((a.price, a.currency.as_str()), (0, ""));
        assert!(release_alert(&soon(7, false), true).is_none());
    }

    #[test]
    fn release_state_and_alert_round_trip() {
        let db = Db::open_in_memory().unwrap();
        store_release_state(&db, &[(1, true), (2, false)]).unwrap();
        store_release_state(&db, &[(1, false)]).unwrap();
        let s = load_release_state(&db).unwrap();
        assert_eq!((s[&1], s[&2]), (false, false));
        let a = release_alert(&soon(9, false), false).unwrap();
        log_alerts(&db, 100, std::slice::from_ref(&a)).unwrap();
        let log = alert_log(&db).unwrap();
        assert_eq!(log[0].alert, a);
        assert_eq!(log[0].alert.kind, AlertKind::Released);
    }

    #[test]
    fn set_errors_keeps_the_first_and_counts_the_rest() {
        let mut s = CheckSummary::default();
        set_errors(&mut s, vec![]);
        assert!(s.error.is_none());
        assert_eq!(s.more_errors, 0);
        let one = AppError::Cancelled.info();
        set_errors(&mut s, vec![one.clone(), one.clone(), one.clone()]);
        assert_eq!(s.error, Some(one));
        assert_eq!(s.more_errors, 2);
    }

    fn hl(amount: i64, currency: &str) -> crate::sources::ggdeals::HistoryLow {
        crate::sources::ggdeals::HistoryLow {
            amount,
            currency: currency.into(),
        }
    }

    fn flags(
        discount: u32,
        final_: i64,
        cur: &str,
        cached: Option<i64>,
        fresh: Option<i64>,
        consulted: bool,
    ) -> (bool, bool, bool) {
        let c = cached.map(|a| hl(a, "BRL"));
        let f = sale_flags(
            discount,
            final_,
            known_low(cur, c.as_ref(), fresh),
            consulted,
        );
        (f.on_sale, f.at_low, f.unknown)
    }

    #[test]
    fn counts_on_sale_and_lowest() {
        // Not on sale: never low, never unknown.
        assert_eq!(
            flags(0, 1000, "BRL", Some(1000), None, true),
            (false, false, false)
        );
        // Stored low (an item already notified is not looked up again) still counts.
        assert_eq!(
            flags(50, 1000, "BRL", Some(1000), None, true),
            (true, true, false)
        );
        assert_eq!(
            flags(50, 800, "BRL", Some(1000), None, true),
            (true, true, false)
        );
        // Above the low does not count, whatever low_notified said.
        assert_eq!(
            flags(50, 1001, "BRL", Some(1000), None, true),
            (true, false, false)
        );
        // Different currency: stored low ignored; consulted, so not unknown.
        assert_eq!(
            flags(50, 500, "USD", Some(1000), None, true),
            (true, false, false)
        );
        // Never consulted: unknown. Consulted with no data: not unknown, not low.
        assert_eq!(
            flags(50, 1000, "BRL", None, None, false),
            (true, false, true)
        );
        assert_eq!(
            flags(50, 1000, "BRL", None, None, true),
            (true, false, false)
        );
        // This check's lookup alone, and the lower of stored and fresh.
        assert_eq!(
            flags(50, 900, "BRL", None, Some(900), true),
            (true, true, false)
        );
        assert_eq!(
            flags(50, 900, "BRL", Some(1000), Some(800), true),
            (true, false, false)
        );
        assert_eq!(
            flags(50, 800, "BRL", Some(1000), Some(800), true),
            (true, true, false)
        );
        // A zero low is not a low (same as the lists).
        assert_eq!(
            flags(50, 0, "BRL", Some(0), None, true),
            (true, false, false)
        );
    }

    #[test]
    fn old_summaries_have_no_low_counts() {
        let old =
            r#"{"at":5,"checked":1,"failed":0,"alerts":[],"error":null,"onSale":3,"atLow":1}"#;
        let s: CheckSummary = serde_json::from_str(old).unwrap();
        assert_eq!(
            (s.low_unknown, s.wishlist_at_low, s.wishlist_low_unknown),
            (None, None, None)
        );
        let json = serde_json::to_string(&CheckSummary {
            low_unknown: Some(2),
            wishlist_at_low: Some(1),
            wishlist_low_unknown: Some(0),
            ..Default::default()
        })
        .unwrap();
        assert!(json.contains("\"lowUnknown\":2") && json.contains("\"wishlistAtLow\":1"));
    }

    #[test]
    fn price_time_survives_failed_attempts() {
        let ok = CheckSummary {
            at: 100,
            checked: 5,
            ..Default::default()
        };
        let mut a = CheckSummary {
            at: 200,
            ..Default::default()
        };
        carry_price_at(Some(&ok), &mut a);
        assert_eq!(a.price_at, Some(100));
        let mut b = CheckSummary {
            at: 300,
            ..Default::default()
        };
        carry_price_at(Some(&a), &mut b);
        assert_eq!(b.price_at, Some(100));
        let mut c = CheckSummary {
            at: 400,
            checked: 3,
            ..Default::default()
        };
        carry_price_at(Some(&b), &mut c);
        assert_eq!(c.price_at, Some(400));
        let mut d = CheckSummary {
            at: 500,
            ..Default::default()
        };
        carry_price_at(None, &mut d);
        assert_eq!(d.price_at, None);
    }

    #[test]
    fn old_saved_summaries_have_no_counts() {
        let old = r#"{"at":5,"checked":3,"failed":0,"alerts":[],"error":null}"#;
        let s: CheckSummary = serde_json::from_str(old).unwrap();
        assert_eq!((s.on_sale, s.at_low), (None, None));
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
            error: Some(AppError::Cancelled.info()),
            ..Default::default()
        };
        assert_eq!(next_due(Some(&failed), 6), 1000 + RETRY_AFTER_FAILURE);
        let partial = CheckSummary {
            at: 1000,
            checked: 50,
            error: Some(AppError::Cancelled.info()),
            ..Default::default()
        };
        assert_eq!(next_due(Some(&partial), 6), 1000 + RETRY_AFTER_FAILURE);
    }

    #[test]
    fn a_steam_pause_reschedules_the_check_for_when_it_ends() {
        let paused = CheckSummary {
            at: 1000,
            error: Some(AppError::SteamRateLimited { until: 1600 }.info()),
            ..Default::default()
        };
        assert_eq!(next_due(Some(&paused), 6), 1600 + RESUME_MARGIN);
        // Never later than the normal interval, never before the check itself.
        let far = CheckSummary {
            at: 1000,
            error: Some(AppError::SteamRateLimited { until: 10_000_000 }.info()),
            ..Default::default()
        };
        assert_eq!(next_due(Some(&far), 6), 1000 + 6 * 3600);
        let past = CheckSummary {
            at: 1000,
            error: Some(AppError::SteamRateLimited { until: 5 }.info()),
            ..Default::default()
        };
        assert_eq!(next_due(Some(&past), 6), 1001);
    }

    #[test]
    fn repeated_pauses_back_off_to_the_retry_delay() {
        let mk = |n| CheckSummary {
            at: 1000,
            throttled_in_a_row: n,
            error: Some(AppError::SteamRateLimited { until: 1060 }.info()),
            ..Default::default()
        };
        assert_eq!(next_due(Some(&mk(1)), 6), 1060 + RESUME_MARGIN);
        assert_eq!(next_due(Some(&mk(2)), 6), 1000 + RETRY_AFTER_FAILURE);
        assert_eq!(next_due(Some(&mk(5)), 6), 1000 + RETRY_AFTER_FAILURE);
        // A long pause still wins over the floor.
        let long = CheckSummary {
            error: Some(AppError::SteamRateLimited { until: 1000 + 3000 }.info()),
            ..mk(3)
        };
        assert_eq!(next_due(Some(&long), 6), 4005);
    }

    #[test]
    fn a_pause_labels_the_lost_batches_with_one_typed_error() {
        // Failed batches while the pause is on: the typed error, not "N items not checked".
        let mut errors: Vec<ErrorInfo> = throttle_error(4, Some(1600)).into_iter().collect();
        // Another step hit the same pause, after an unrelated failure.
        errors.insert(
            0,
            AppError::coded(Code::Network, Some(Source::Itad), "x").info(),
        );
        errors.push(AppError::SteamRateLimited { until: 1600 }.info());
        finish_errors(&mut errors, 4);
        let s = CheckSummary {
            error: None,
            ..Default::default()
        };
        let mut s = s;
        set_errors(&mut s, errors);
        let e = s.error.unwrap();
        assert_eq!(e.code, RATE_LIMITED);
        assert_eq!(e.params.until, Some(1600));
        assert_eq!(s.more_errors, 1, "pause error once + the other source");
        // No pause when nothing failed, or when the pause began without losing anything.
        assert!(throttle_error(0, Some(1600)).is_none());
        assert!(throttle_error(3, None).is_none());
        // Failures without a pause keep the generic error.
        let mut plain = Vec::new();
        finish_errors(&mut plain, 3);
        assert_eq!(plain.len(), 1);
        assert_ne!(plain[0].code, RATE_LIMITED);
        let mut none = Vec::new();
        finish_errors(&mut none, 0);
        assert!(none.is_empty());
    }

    #[test]
    fn the_pause_error_survives_the_stored_summary() {
        let s = CheckSummary {
            at: 1000,
            failed: 3,
            error: Some(AppError::SteamRateLimited { until: 1600 }.info()),
            ..Default::default()
        };
        let back: CheckSummary = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back, s);
        assert_eq!(back.error.unwrap().params.until, Some(1600));
    }

    // ---- item 81/82: discount floor, per-item mode, top of the wishlist ----

    #[test]
    fn floor_holds_back_only_the_ordinary_sale() {
        use AlertKind::*;
        use AlertMode::*;
        assert!(alert_passes(Sale, 50, 50, Any, false));
        assert!(!alert_passes(Sale, 49, 50, Any, false));
        // Floor 0 is the old behaviour.
        assert!(alert_passes(Sale, 1, 0, Any, false));
        // Lowest ever, free now and the other kinds always pass.
        assert!(alert_passes(Low, 10, 75, Any, false));
        assert!(alert_passes(Free, 100, 75, Any, false));
        assert!(alert_passes(Cheaper, 30, 75, Any, false));
        assert!(alert_passes(Bundle, 30, 75, Any, false));
        assert!(alert_passes(Released, 0, 75, Any, false));
    }

    #[test]
    fn only_low_mode_blocks_the_sale_but_keeps_low_and_free() {
        use AlertKind::*;
        use AlertMode::*;
        assert!(!alert_passes(Sale, 90, 0, OnlyLow, false));
        assert!(
            !alert_passes(Sale, 90, 0, OnlyLow, true),
            "top N does not override only-low"
        );
        assert!(alert_passes(Low, 10, 75, OnlyLow, false));
        assert!(alert_passes(Free, 100, 75, OnlyLow, false));
        assert!(alert_passes(Cheaper, 30, 75, OnlyLow, false));
    }

    #[test]
    fn muted_mode_blocks_everything() {
        for k in [
            AlertKind::Sale,
            AlertKind::Low,
            AlertKind::Free,
            AlertKind::Cheaper,
        ] {
            assert!(!alert_passes(k, 100, 0, AlertMode::Muted, true));
        }
    }

    #[test]
    fn top_priority_bypasses_the_floor_and_only_the_floor() {
        assert!(alert_passes(AlertKind::Sale, 10, 75, AlertMode::Any, true));
        assert!(!alert_passes(
            AlertKind::Sale,
            10,
            75,
            AlertMode::Any,
            false
        ));
        assert!(in_top_priority(1, 10) && in_top_priority(10, 10));
        assert!(!in_top_priority(11, 10));
        assert!(!in_top_priority(0, 10), "no order set is never top");
        assert!(!in_top_priority(1, 0), "off at 0");
    }

    #[test]
    fn top_n_counts_positions_not_raw_priority_values() {
        use crate::sources::steam::WishlistEntry;
        let e = |appid, priority| WishlistEntry {
            appid,
            priority,
            date_added: 0,
        };
        // Gaps after removals: the first 3 are the 3 lowest values, whatever they are.
        let r = priority_ranks(&[e(1, 20), e(2, 2), e(3, 9), e(4, 0), e(5, 5), e(6, 14)]);
        assert_eq!(r[&2], 1);
        assert_eq!(r[&5], 2);
        assert_eq!(r[&3], 3);
        assert!(!r.contains_key(&4));
        assert!(in_top_priority(r[&3], 3) && !in_top_priority(r[&6], 3));
    }

    #[test]
    fn muting_clears_only_low_so_unmuting_goes_back_to_any() {
        let db = Db::open_in_memory().unwrap();
        set_alert_mode(&db, 1, "A", AlertMode::OnlyLow).unwrap();
        set_alert_mode(&db, 2, "B", AlertMode::OnlyLow).unwrap();
        set_muted(&db, 1, "A", true).unwrap();
        set_muted_many(
            &db,
            &[Muted {
                appid: 2,
                name: "B".into(),
            }],
            true,
        )
        .unwrap();
        assert!(only_low_list(&db).unwrap().is_empty());
        set_muted(&db, 1, "A", false).unwrap();
        assert!(only_low_list(&db).unwrap().is_empty());
    }

    #[test]
    fn moving_the_floor_never_replays_a_discount_already_seen() {
        let pr = |d: u32| price(d, 10000 - i64::from(d) * 100);
        // Floor 50: a 30% sale appears and is held back, but its state is stored.
        let (a, st) = judge(Some(&prev(0, false)), &pr(30), None);
        assert_eq!(a, Some(AlertKind::Sale));
        assert!(!alert_passes(a.unwrap(), 30, 50, AlertMode::Any, false));
        assert_eq!(st.discount, 30);
        // The owner lowers the floor to 25: the same 30% is not a change, so nothing to alert.
        let (a, st) = judge(Some(&st), &pr(30), None);
        assert_eq!(a, None);
        // Only a later increase alerts, and it passes the new floor.
        let (a, _) = judge(Some(&st), &pr(40), None);
        assert_eq!(a, Some(AlertKind::Sale));
        assert!(alert_passes(a.unwrap(), 40, 25, AlertMode::Any, false));
        // Raising the floor later does not alert either, and a held-back sale that ended and came
        // back above the floor alerts as a new sale.
        let (a, st) = judge(Some(&prev(30, false)), &pr(0), None);
        assert_eq!(a, None);
        let (a, _) = judge(Some(&st), &pr(60), None);
        assert!(alert_passes(a.unwrap(), 60, 50, AlertMode::Any, false));
    }

    #[test]
    fn a_lowest_ever_under_the_floor_still_alerts_once() {
        let (a, st) = judge(Some(&prev(0, false)), &price(20, 8000), Some(8000));
        assert_eq!(a, Some(AlertKind::Low));
        assert!(alert_passes(AlertKind::Low, 20, 75, AlertMode::Any, false));
        let (a, _) = judge(Some(&st), &price(20, 8000), Some(8000));
        assert_eq!(a, None);
    }

    #[test]
    fn alert_rules_are_validated_and_default_to_off() {
        let db = Db::open_in_memory().unwrap();
        assert_eq!((min_alert_discount(&db), top_priority_always(&db)), (0, 0));
        save_alert_rules(&db, 50, 25, None).unwrap();
        assert_eq!(
            (min_alert_discount(&db), top_priority_always(&db)),
            (50, 25)
        );
        assert!(save_alert_rules(&db, 96, 0, None).is_err());
        assert!(save_alert_rules(&db, 0, 7, None).is_err());
        assert_eq!(
            (min_alert_discount(&db), top_priority_always(&db)),
            (50, 25)
        );
    }

    #[test]
    fn floor_for_picks_the_floor_per_class() {
        use FloorClass::*;
        // No DLC floor: everything follows the list.
        for c in [List, Dlc, Unknown] {
            assert_eq!(floor_for(35, None, c), 35);
        }
        assert_eq!(floor_for(35, Some(75), List), 35);
        assert_eq!(floor_for(35, Some(75), Dlc), 75);
        assert_eq!(floor_for(35, Some(0), Dlc), 0);
        // Unknown: the lower of the two.
        assert_eq!(floor_for(35, Some(75), Unknown), 35);
        assert_eq!(floor_for(50, Some(25), Unknown), 25);
    }

    #[test]
    fn floor_class_puts_the_wishlist_first() {
        use FloorClass::*;
        // A DLC on the wishlist follows the list, whether the wishlist was read or came from cache.
        assert_eq!(floor_class(true, true, true), List);
        assert_eq!(floor_class(true, true, false), List);
        // Not a missing DLC: always the list.
        assert_eq!(floor_class(false, false, true), List);
        assert_eq!(floor_class(false, false, false), List);
        assert_eq!(floor_class(false, true, true), Dlc);
        assert_eq!(floor_class(false, true, false), Unknown);
    }

    #[test]
    fn dlc_floor_absent_zero_invalid_and_round_trip() {
        let db = Db::open_in_memory().unwrap();
        assert_eq!(min_dlc_alert_discount(&db), None);
        save_alert_rules(&db, 35, 0, Some(50)).unwrap();
        assert_eq!(min_dlc_alert_discount(&db), Some(50));
        save_alert_rules(&db, 35, 0, Some(0)).unwrap();
        assert_eq!(min_dlc_alert_discount(&db), Some(0));
        assert_eq!(min_alert_discount(&db), 35);
        // Above the maximum is refused and keeps the stored value.
        assert!(save_alert_rules(&db, 35, 0, Some(96)).is_err());
        assert_eq!(min_dlc_alert_discount(&db), Some(0));
        // Back to "same as the list".
        save_alert_rules(&db, 35, 0, None).unwrap();
        assert_eq!(min_dlc_alert_discount(&db), None);
        // Garbage or out-of-range stored values read as absent.
        for bad in ["abc", "96", "-1", ""] {
            db.set_setting(MIN_DLC_ALERT_SETTING, bad).unwrap();
            assert_eq!(min_dlc_alert_discount(&db), None, "{bad}");
        }
    }

    #[test]
    fn item_mode_is_stored_and_muted_and_only_low_never_overlap() {
        let db = Db::open_in_memory().unwrap();
        set_alert_mode(&db, 5, "Game", AlertMode::OnlyLow).unwrap();
        assert_eq!(only_low_list(&db).unwrap(), vec![5]);
        assert!(muted_list(&db).unwrap().is_empty());
        // Muting takes it out of "only low" and uses the existing mute list.
        set_alert_mode(&db, 5, "Game", AlertMode::Muted).unwrap();
        assert!(only_low_list(&db).unwrap().is_empty());
        assert_eq!(muted_list(&db).unwrap().len(), 1);
        // Back to only low unmutes it.
        set_alert_mode(&db, 5, "Game", AlertMode::OnlyLow).unwrap();
        assert!(muted_list(&db).unwrap().is_empty());
        assert_eq!(only_low_list(&db).unwrap(), vec![5]);
        set_alert_mode(&db, 5, "Game", AlertMode::Any).unwrap();
        assert!(only_low_list(&db).unwrap().is_empty());
        assert!(set_alert_mode(&db, 0, "x", AlertMode::Any).is_err());
    }

    #[test]
    fn mode_of_follows_the_base_game() {
        let muted: HashSet<u32> = [1].into();
        let low: HashSet<u32> = [2].into();
        assert_eq!(
            mode_of(&muted, &low, &details(10, Some(1))),
            AlertMode::Muted
        );
        assert_eq!(
            mode_of(&muted, &low, &details(10, Some(2))),
            AlertMode::OnlyLow
        );
        assert_eq!(mode_of(&muted, &low, &details(2, None)), AlertMode::OnlyLow);
        assert_eq!(mode_of(&muted, &low, &details(3, None)), AlertMode::Any);
    }

    fn stall_summary(at: i64, checked: u32, error: Option<&str>) -> CheckSummary {
        CheckSummary {
            at,
            checked,
            error: error.map(|code| ErrorInfo {
                code: code.into(),
                params: Default::default(),
                message: String::new(),
            }),
            price_at: Some(at - 100),
            ..Default::default()
        }
    }

    fn run_stall(sums: &[CheckSummary]) -> Vec<Option<i64>> {
        let mut st = StallState::default();
        sums.iter()
            .map(|s| {
                let (n, since) = stall_step(&st, s);
                st = n;
                since
            })
            .collect()
    }

    #[test]
    fn stalled_notice_waits_for_three_failures_and_fires_once() {
        let fail = |at| stall_summary(at, 0, Some("network"));
        // Prices are fresh (price_at just before the first failure), so only the count matters.
        let out = run_stall(&[fail(1000), fail(2000)]);
        assert_eq!(out, vec![None, None], "two failures do not warn");
        let out = run_stall(&[fail(1000), fail(2000), fail(3000), fail(4000), fail(5000)]);
        assert_eq!(
            out,
            vec![None, None, Some(2900), None, None],
            "one warning per episode"
        );
    }

    #[test]
    fn a_good_check_rearms_the_stalled_notice() {
        let fail = |at| stall_summary(at, 0, Some("network"));
        let good = stall_summary(4000, 5, None);
        let out = run_stall(&[
            fail(1000),
            fail(2000),
            fail(3000),
            good,
            fail(5000),
            fail(6000),
            fail(7000),
        ]);
        assert_eq!(
            out,
            vec![None, None, Some(2900), None, None, None, Some(6900)]
        );
        // A partial failure that still priced something is a good check too.
        let partial = stall_summary(4000, 3, Some("network"));
        assert_eq!(
            stall_step(
                &StallState {
                    errors: 2,
                    first_error_at: Some(1),
                    notified: false
                },
                &partial
            )
            .0,
            StallState::default()
        );
    }

    #[test]
    fn steam_pause_and_empty_checks_do_not_count_as_failures() {
        let fail = |at| stall_summary(at, 0, Some("network"));
        let paused = |at| stall_summary(at, 0, Some(RATE_LIMITED));
        let out = run_stall(&[
            fail(1000),
            paused(2000),
            fail(3000),
            paused(4000),
            fail(5000),
        ]);
        // Only three real failures, in total: the third one warns, the pauses were skipped.
        assert_eq!(out, vec![None, None, None, None, Some(4900)]);
        let st = StallState {
            errors: 2,
            first_error_at: Some(1),
            notified: false,
        };
        let mut empty = stall_summary(9000, 0, None);
        empty.empty = Some("noAccount".into());
        assert_eq!(stall_step(&st, &empty), (st.clone(), None));
        // A check that ended on the pause never warns, even with old prices.
        let mut old = paused(9000 + 3 * STALL_SECS);
        old.price_at = Some(1);
        assert_eq!(
            stall_step(&StallState::default(), &old),
            (StallState::default(), None)
        );
    }

    #[test]
    fn no_new_price_for_a_day_warns_on_the_second_failing_check() {
        let day = 10 * STALL_SECS;
        let old_failure = |at| {
            let mut s = stall_summary(at, 0, Some("network"));
            s.price_at = Some(day - STALL_SECS - 1);
            s
        };
        // One failure after a long sleep (network not up yet) is tolerated.
        let first = old_failure(day);
        let (st, since) = stall_step(&StallState::default(), &first);
        assert_eq!(since, None);
        assert!(!st.notified);
        // A second one right away (manual clicks) is still too soon.
        let (st, since) = stall_step(&st, &old_failure(day + 10));
        assert_eq!(since, None);
        // A failure a retry later confirms it.
        let (st, since) = stall_step(&st, &old_failure(day + STALL_MIN_SPAN));
        assert_eq!(since, first.price_at);
        assert!(st.notified);
        // Just inside the day: the second failure does not warn on age alone.
        let mut s = stall_summary(day + STALL_MIN_SPAN, 0, Some("network"));
        s.price_at = Some(day + STALL_MIN_SPAN - STALL_SECS);
        let prev = StallState {
            errors: 1,
            first_error_at: Some(day),
            notified: false,
        };
        assert_eq!(stall_step(&prev, &s).1, None);
    }

    #[test]
    fn failures_in_quick_succession_do_not_warn() {
        let fail = |at| stall_summary(at, 0, Some("network"));
        // Three manual clicks in seconds: no warning; the next failure after the span does.
        let out = run_stall(&[
            fail(1000),
            fail(1005),
            fail(1010),
            fail(1015),
            fail(1000 + STALL_MIN_SPAN),
            fail(1000 + 2 * STALL_MIN_SPAN),
        ]);
        assert_eq!(out[..4], [None, None, None, None]);
        assert_eq!(out[4], Some(1000 + STALL_MIN_SPAN - 100));
        assert_eq!(out[5], None, "still one notice per episode");
    }

    #[test]
    fn a_fresh_install_with_no_check_never_warns() {
        // Nothing priced yet (price_at None) and the first failures are not enough on their own.
        let mut s = stall_summary(5000, 0, Some("network"));
        s.price_at = None;
        assert_eq!(stall_step(&StallState::default(), &s).1, None);
        assert_eq!(
            stall_step(&StallState::default(), &CheckSummary::default()).1,
            None
        );
        let empty = CheckSummary {
            empty: Some("noAccount".into()),
            ..Default::default()
        };
        assert_eq!(
            stall_step(&StallState::default(), &empty),
            (StallState::default(), None)
        );
    }

    #[test]
    fn stall_state_is_stored_as_json_in_settings() {
        let db = Db::open_in_memory().unwrap();
        assert_eq!(load_stall(&db), StallState::default());
        let st = StallState {
            errors: 3,
            first_error_at: Some(7),
            notified: true,
        };
        db.set_setting(STALL_SETTING, &serde_json::to_string(&st).unwrap())
            .unwrap();
        assert_eq!(load_stall(&db), st);
    }

    #[test]
    fn sale_alerts_carry_the_lowest_price_only_when_it_is_below() {
        assert_eq!(
            sale_low_context(AlertKind::Sale, 2000, Some(1500)),
            Some(1500)
        );
        assert_eq!(sale_low_context(AlertKind::Sale, 2000, Some(2000)), None);
        assert_eq!(sale_low_context(AlertKind::Sale, 2000, Some(2500)), None);
        assert_eq!(sale_low_context(AlertKind::Sale, 2000, None), None);
        assert_eq!(sale_low_context(AlertKind::Low, 2000, Some(1500)), None);
    }

    #[test]
    fn low_price_survives_the_alert_history_and_old_json() {
        let db = Db::open_in_memory().unwrap();
        let a = Alert {
            appid: 1,
            name: "G".into(),
            kind: AlertKind::Sale,
            discount: 40,
            price: 2000,
            currency: "BRL".into(),
            steam_price: None,
            url: None,
            bundle_name: None,
            low_price: Some(1500),
            bundle_items: None,
            outside_at: None,
        };
        log_alerts(&db, 10, std::slice::from_ref(&a)).unwrap();
        assert_eq!(alert_log(&db).unwrap()[0].alert, a);
        let old =
            r#"{"appid":1,"name":"G","kind":"sale","discount":40,"price":2000,"currency":"BRL"}"#;
        assert_eq!(serde_json::from_str::<Alert>(old).unwrap().low_price, None);
    }

    // ---- Item 94: check right after a seasonal sale starts ----

    const START: i64 = 1_800_000_000;
    const TARGET: i64 = START + SALE_CHECK_DELAY;
    fn good(at: i64) -> CheckSummary {
        CheckSummary {
            at,
            checked: 10,
            price_at: Some(at),
            ..Default::default()
        }
    }

    #[test]
    fn before_the_start_the_check_is_scheduled_for_start_plus_delay() {
        let last = good(START - 3600);
        let base = next_due(Some(&last), 6);
        assert!(base > TARGET);
        assert_eq!(
            next_due_with_sales(Some(&last), 6, &[START], START - 600),
            TARGET
        );
    }

    #[test]
    fn inside_the_window_a_check_before_the_target_still_wants_it() {
        let last = good(START + 60);
        assert_eq!(
            next_due_with_sales(Some(&last), 6, &[START], START + 120),
            TARGET
        );
        // A past target is due right now (the app was closed at the start).
        let late = good(START - 3600);
        assert_eq!(
            next_due_with_sales(Some(&late), 6, &[START], START + 7200),
            TARGET
        );
    }

    #[test]
    fn already_checked_after_the_target_uses_the_normal_rule() {
        let last = good(TARGET + 5);
        assert_eq!(
            next_due_with_sales(Some(&last), 6, &[START], TARGET + 10),
            next_due(Some(&last), 6)
        );
    }

    #[test]
    fn a_failed_extra_check_waits_the_normal_retry_not_a_loop() {
        let failed = CheckSummary {
            at: TARGET + 5,
            error: Some(AppError::coded(Code::Network, None, "x").info()),
            ..Default::default()
        };
        assert_eq!(
            next_due_with_sales(Some(&failed), 6, &[START], TARGET + 10),
            TARGET + 5 + RETRY_AFTER_FAILURE
        );
    }

    #[test]
    fn a_steam_pause_is_never_moved_up() {
        let paused = CheckSummary {
            at: START - 10,
            error: Some(
                AppError::SteamRateLimited {
                    until: START + 3000,
                }
                .info(),
            ),
            ..Default::default()
        };
        assert_eq!(
            next_due_with_sales(Some(&paused), 6, &[START], START),
            next_due(Some(&paused), 6)
        );
    }

    #[test]
    fn a_sale_started_over_a_day_ago_adds_nothing() {
        let last = good(START - 100);
        let now = START + 24 * 3600 + 1;
        assert_eq!(
            next_due_with_sales(Some(&last), 6, &[START], now),
            next_due(Some(&last), 6)
        );
    }

    #[test]
    fn several_sales_use_the_earliest_pending_target() {
        let last = good(START - 100);
        let later = START + 100 * 24 * 3600;
        assert_eq!(
            next_due_with_sales(Some(&last), 6, &[later, START], START),
            TARGET
        );
        // The first one is done, so the second one (still ahead) is the target.
        let done = good(TARGET + 1);
        assert_eq!(
            next_due_with_sales(Some(&done), 6, &[START, TARGET + 100], TARGET + 2),
            next_due(Some(&done), 6).min(TARGET + 100 + SALE_CHECK_DELAY)
        );
    }

    #[test]
    fn no_sales_or_no_previous_check_keep_the_normal_rule() {
        let last = good(START);
        assert_eq!(
            next_due_with_sales(Some(&last), 6, &[], START),
            next_due(Some(&last), 6)
        );
        assert_eq!(next_due_with_sales(None, 6, &[START], START), 0);
    }

    #[test]
    fn fresh_prices_when_the_last_good_ones_predate_the_start_plus_delay() {
        let old = good(START - 600);
        assert!(sale_needs_fresh(Some(&old), &[START], TARGET));
        // A retry after a failure: price_at did not move, so it stays fresh.
        let failed = CheckSummary {
            at: TARGET,
            price_at: Some(START - 600),
            error: Some(AppError::coded(Code::Network, None, "x").info()),
            ..Default::default()
        };
        assert!(sale_needs_fresh(Some(&failed), &[START], TARGET + 1800));
        assert!(sale_needs_fresh(None, &[START], TARGET));
        // Prices fetched after the target are fine, and so is no sale, a future one, or an old one.
        assert!(!sale_needs_fresh(Some(&good(TARGET)), &[START], TARGET + 5));
        assert!(!sale_needs_fresh(Some(&old), &[], TARGET));
        assert!(!sale_needs_fresh(Some(&old), &[START], START - 1));
        assert!(!sale_needs_fresh(Some(&old), &[START], START + 24 * 3600));
    }

    #[test]
    fn sale_starts_from_the_front_are_validated() {
        assert_eq!(
            sanitize_sale_starts(vec![START + 5, START, START]).unwrap(),
            vec![START, START + 5]
        );
        assert!(sanitize_sale_starts(vec![]).unwrap().is_empty());
        assert!(sanitize_sale_starts(vec![0]).is_err());
        assert!(sanitize_sale_starts(vec![-1]).is_err());
        assert!(sanitize_sale_starts(vec![5_000_000_000]).is_err());
        let many: Vec<i64> = (0..=MAX_SALE_STARTS as i64).map(|i| START + i).collect();
        assert!(sanitize_sale_starts(many).is_err());
        let state = WatchState::default();
        state.set_sale_starts(vec![START]);
        assert_eq!(state.sale_starts(), vec![START]);
    }

    #[test]
    fn an_old_summary_loads_without_the_wishlist_count() {
        let old =
            r#"{"at":5,"checked":1,"failed":0,"alerts":[],"error":null,"onSale":3,"atLow":1}"#;
        let s: CheckSummary = serde_json::from_str(old).unwrap();
        assert_eq!(s.wishlist_on_sale, None);
        assert_eq!(s.on_sale, Some(3));
        let json = serde_json::to_string(&CheckSummary {
            wishlist_on_sale: Some(2),
            ..Default::default()
        })
        .unwrap();
        assert!(json.contains("\"wishlistOnSale\":2"));
    }
}
