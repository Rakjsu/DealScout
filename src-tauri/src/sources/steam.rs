use crate::{
    db::Db,
    error::{AppError, AppResult, Code, Source},
    ratelimit::RateLimiter,
    sources::pause::{self, SteamPause},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OwnedGame {
    pub appid: u32,
    pub name: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Price {
    pub currency: String,
    pub initial: i64,
    #[serde(rename = "final")]
    pub final_: i64,
    pub discount_percent: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AppDetails {
    pub appid: u32,
    pub name: String,
    pub kind: String,
    pub is_free: bool,
    pub dlc: Vec<u32>,
    pub price: Option<Price>,
    pub header_image: Option<String>,
    /// Base game of a DLC (store `fullgame` / `parent_appid`); None for games and old cache entries.
    #[serde(default)]
    pub parent: Option<u32>,
    /// Not sold in the user's store region; name and type came from the US store, no price shown.
    #[serde(default)]
    pub region_locked: bool,
    /// Not released yet ("coming soon"). Old cache entries lack it and read as released.
    #[serde(default)]
    pub coming_soon: bool,
    /// Release data from GetItems; None for entries cached before it was fetched.
    #[serde(default)]
    pub release: Option<ReleaseInfo>,
}

/// When an item is (or was) released, as GetItems `release` reports it.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseInfo {
    /// Unix seconds (`steam_release_date`); None when Steam gives only a text ("Coming soon").
    #[serde(default)]
    pub date: Option<i64>,
    /// How exact the date is: "day", "month", "quarter", "year" or "text" (Steam's own message).
    #[serde(default)]
    pub precision: Option<String>,
    /// Steam's message for an unreleased item without a date ("To be announced", "Coming soon").
    #[serde(default)]
    pub text: Option<String>,
    /// Coming soon but already sold (has a price): a pre-order.
    #[serde(default)]
    pub preorder: bool,
}

/// Stores today's price of every item that has one (free and unpriced items are skipped) for the
/// price chart. Never fails the caller: a problem is only logged.
pub fn record_history<'a>(db: &Db, items: impl IntoIterator<Item = &'a AppDetails>) {
    let rows: Vec<(u32, String, i64, u32)> = items
        .into_iter()
        .filter(|d| !d.is_free && !d.region_locked)
        .filter_map(|d| {
            let p = d.price.as_ref()?;
            Some((d.appid, p.currency.clone(), p.final_, p.discount_percent))
        })
        .collect();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    if let Err(e) = db.record_prices(&rows, now) {
        log::warn!("could not record the price history: {e}");
    }
}

pub fn parse_owned(json: &str) -> AppResult<Vec<OwnedGame>> {
    #[derive(Deserialize)]
    struct R {
        response: Inner,
    }
    #[derive(Deserialize)]
    struct Inner {
        #[serde(default)]
        games: Vec<OwnedGame>,
    }
    Ok(serde_json::from_str::<R>(json)?.response.games)
}

/// One wishlist entry as Steam lists it. `priority` is the user's own order (1 = first; 0 = no
/// order set) and `date_added` Unix seconds (0 = unknown). Both default to 0 when Steam (or an
/// older cached answer) does not carry them.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WishlistEntry {
    pub appid: u32,
    #[serde(default)]
    pub priority: u32,
    #[serde(default)]
    pub date_added: i64,
}

pub fn parse_wishlist(json: &str) -> AppResult<Vec<WishlistEntry>> {
    #[derive(Deserialize)]
    struct R {
        response: Inner,
    }
    #[derive(Deserialize)]
    struct Inner {
        #[serde(default)]
        items: Vec<Item>,
    }
    // Tolerant: a missing or odd field counts as 0, never an error (the cache keeps Steam's raw
    // answer, so answers cached before these fields were read still parse).
    #[derive(Deserialize)]
    struct Item {
        appid: u32,
        #[serde(default)]
        priority: Value,
        #[serde(default)]
        date_added: Value,
    }
    Ok(serde_json::from_str::<R>(json)?
        .response
        .items
        .into_iter()
        .map(|i| WishlistEntry {
            appid: i.appid,
            priority: i
                .priority
                .as_u64()
                .and_then(|v| u32::try_from(v).ok())
                .unwrap_or(0),
            date_added: i.date_added.as_i64().unwrap_or(0).max(0),
        })
        .collect())
}

pub fn parse_appdetails(json: &str, appid: u32) -> AppResult<Option<AppDetails>> {
    let v: Value = serde_json::from_str(json)?;
    let entry = v.get(appid.to_string()).ok_or_else(|| {
        AppError::coded(
            Code::BadResponse,
            Some(Source::Steam),
            format!("no entry for {appid}"),
        )
    })?;
    if !entry
        .get("success")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        return Ok(None);
    }
    let d = entry
        .get("data")
        .ok_or_else(|| AppError::coded(Code::BadResponse, Some(Source::Steam), "no data"))?;
    // A malformed price is treated as "no price" (and logged), never as a free item.
    let price = d.get("price_overview").and_then(|p| {
        let parsed = parse_price(p);
        if parsed.is_none() {
            log::warn!("app {appid}: malformed price_overview ignored");
        }
        parsed
    });
    Ok(Some(AppDetails {
        appid,
        name: d["name"].as_str().unwrap_or_default().to_string(),
        kind: d["type"].as_str().unwrap_or_default().to_string(),
        is_free: d["is_free"].as_bool().unwrap_or(false),
        dlc: d
            .get("dlc")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_u64().and_then(|n| u32::try_from(n).ok()))
                    .collect()
            })
            .unwrap_or_default(),
        price,
        header_image: d["header_image"].as_str().map(str::to_string),
        // appdetails sends fullgame.appid as a string ("298110"); accept a number too.
        parent: d["fullgame"]["appid"]
            .as_str()
            .and_then(|a| a.parse().ok())
            .or_else(|| {
                d["fullgame"]["appid"]
                    .as_u64()
                    .and_then(|n| u32::try_from(n).ok())
            }),
        region_locked: false,
        coming_soon: false,
        release: None,
    }))
}

/// Max ids per batched Store call (GetItems and multi-appid price_overview both accept 100).
pub const BATCH: usize = 100;
/// Cache value for an id the store did not return.
const NOT_LISTED: &str = "null";
const RETRY_DELAY: Duration = Duration::from_secs(5);
/// Failed calls in a row after which retries stop waiting (see `appdetails_page`).
const FAIL_STREAK: u32 = 5;
const DAY_SECS: i64 = 24 * 3600;
const WEEK_SECS: i64 = 7 * DAY_SECS;
/// Name, type, base game and a game's DLC list rarely change: kept a month (prices are separate).
const META_TTL: i64 = 30 * DAY_SECS;
/// An unreleased item is looked at again daily: its release must be noticed (see watch).
const COMING_SOON_TTL: i64 = DAY_SECS;

/// True for an item cached before release data was fetched (`release` None) that has no price:
/// it may be an unreleased item, so its metadata is fetched again.
pub fn needs_release_refresh(d: &AppDetails, cached_price_value: Option<&str>) -> bool {
    d.release.is_none()
        && !d.is_free
        && cached_price_value.is_none_or(|p| cached_price(p).is_none())
}

/// How long the cached metadata of an item stays valid.
pub fn meta_ttl(d: &AppDetails) -> i64 {
    if d.coming_soon {
        COMING_SOON_TTL
    } else {
        META_TTL
    }
}
/// Cache value for an item with no price (free, bundle-only or not sold alone).
const NO_PRICE: &str = "none";
/// Max app ids per GetDLCForAppsSolr call (500 tested).
const INDEX_BATCH: usize = 500;
/// DLC ids asked per call of the store's DLC page (500 is honored).
const DLC_PAGE_COUNT: usize = 500;
/// Safety stop for the DLC page loop (500 ids a page).
const DLC_PAGE_MAX_CALLS: usize = 20;
/// Games whose known DLC list (appdetails + Solr) has at least this many ids get their store DLC
/// page read. Why: the Solr index is capped at 20 ids per game, so a list of 20 or more means the
/// cap may have hidden some, and appdetails also truncates or omits ids for big games (measured:
/// Monster Hunter World 200 of 230, EU4 33 of 75). Smaller lists matched the page in every sample.
pub const DLC_PAGE_MIN_KNOWN: usize = 20;

/// Whether a game with `known` DLC ids is worth a call to the store DLC page.
pub fn wants_dlc_page(known: usize) -> bool {
    known >= DLC_PAGE_MIN_KNOWN
}

/// One response of the store DLC page.
#[derive(Debug, PartialEq)]
pub struct DlcPage {
    /// Unique DLC ids of this page, in order.
    pub ids: Vec<u32>,
    pub total: usize,
    /// Rows the page returned (bundle rows and repeated ids included): how far `start` advances.
    pub rows: usize,
}

/// Where the next call of the DLC page loop starts: None when everything was read. An empty page
/// while `total_count` says more exist is a soft block or throttle, not the end: an error, so the
/// partial list is never cached as complete.
pub fn next_page_start(start: usize, page: &DlcPage) -> AppResult<Option<usize>> {
    if page.rows == 0 {
        if start < page.total {
            return Err(AppError::coded(
                Code::SteamBlocked,
                Some(Source::Steam),
                format!("dlc page: empty answer at {start} of {}", page.total),
            ));
        }
        return Ok(None);
    }
    let next = start + page.rows;
    Ok((next < page.total).then_some(next))
}

/// Reads `data-ds-appid="N"` from the `results_html` of the DLC page JSON.
pub fn parse_dlc_page(json: &str) -> AppResult<DlcPage> {
    let v: Value = serde_json::from_str(json)?;
    if v["success"].as_i64() == Some(0) || v["success"] == false {
        return Err(AppError::coded(
            Code::SteamBlocked,
            Some(Source::Steam),
            "dlc page: success=0",
        ));
    }
    let html = v["results_html"].as_str().unwrap_or("");
    const KEY: &str = "data-ds-appid=\"";
    let mut ids = Vec::new();
    let mut rows = 0usize;
    let mut rest = html;
    while let Some(i) = rest.find(KEY) {
        rows += 1;
        rest = &rest[i + KEY.len()..];
        let end = rest.find('"').unwrap_or(rest.len());
        // Bundles carry comma lists ("1,2"): not a single DLC, skipped.
        if let Ok(id) = rest[..end].parse::<u32>()
            && !ids.contains(&id)
        {
            ids.push(id);
        }
    }
    let total = match &v["total_count"] {
        Value::Number(n) => n.as_u64().unwrap_or(0),
        Value::String(s) => s.parse().unwrap_or(0),
        _ => 0,
    } as usize;
    Ok(DlcPage { ids, total, rows })
}

/// Page ids a game's list lacks, each once, in page order.
pub fn page_extras(base: &[u32], page: &[u32]) -> Vec<u32> {
    let known: HashSet<u32> = base.iter().copied().collect();
    let mut seen = HashSet::new();
    page.iter()
        .copied()
        .filter(|id| !known.contains(id) && seen.insert(*id))
        .collect()
}

/// Keeps the extras that are DLC whose base game is `game`; the rest are dropped.
/// Returns (kept, dropped count).
pub fn validate_extras(
    game: u32,
    extras: &[u32],
    details: &HashMap<u32, AppDetails>,
) -> (Vec<u32>, usize) {
    let kept: Vec<u32> = extras
        .iter()
        .copied()
        .filter(|id| {
            details
                .get(id)
                .is_some_and(|d| d.kind == "dlc" && d.parent == Some(game))
        })
        .collect();
    let dropped = extras.len() - kept.len();
    (kept, dropped)
}

/// A game's DLC list is kept 30 to 59 days, spread by appid so a library cached in one scan does not
/// expire all on the same day (3,000 games would take over an hour to refetch).
pub fn game_ttl(appid: u32) -> i64 {
    META_TTL + i64::from(appid % 30) * DAY_SECS
}

/// Result of a batched lookup: what was found, plus ids that could not be checked (network error,
/// rate limit). Failed ids with an older cached copy are still in `items`, with that copy's data.
#[derive(Debug, Default)]
pub struct Fetched {
    pub items: HashMap<u32, AppDetails>,
    pub failed: Vec<u32>,
}

/// A Steam `price_overview`; None when a field is missing or out of range.
fn parse_price(p: &Value) -> Option<Price> {
    let currency = p.get("currency")?.as_str()?;
    let initial = p.get("initial")?.as_i64()?;
    let final_ = p.get("final")?.as_i64()?;
    let discount_percent = u32::try_from(p.get("discount_percent")?.as_u64()?).ok()?;
    if currency.is_empty() || initial < 0 || final_ < 0 || discount_percent > 100 {
        return None;
    }
    Some(Price {
        currency: currency.to_string(),
        initial,
        final_,
        discount_percent,
    })
}

/// A cache read where `max_age_secs <= 0` means "ignore what is stored" (the refresh buttons),
/// even for an entry written in the same second.
/// Cache age accepted for the owned games: a refresh ("fresh") accepts none.
fn owned_age(fresh: bool) -> i64 {
    if fresh { 0 } else { DAY_SECS }
}

/// Cache age accepted for the wishlist ids.
fn wishlist_age(fresh: bool) -> i64 {
    if fresh { 0 } else { 3600 }
}

/// Cache key of Steam's raw wishlist answer.
pub(crate) fn wishlist_key(steamid: &str) -> String {
    format!("wishlist:{steamid}")
}

/// A raw wishlist answer without the items in `gone`; None when it lists none of them.
pub(crate) fn wishlist_without(raw: &str, gone: impl Fn(u32) -> bool) -> Option<String> {
    let mut v: Value = serde_json::from_str(raw).ok()?;
    let items = v.get_mut("response")?.get_mut("items")?.as_array_mut()?;
    let before = items.len();
    items.retain(|i| {
        !i["appid"]
            .as_u64()
            .and_then(|id| u32::try_from(id).ok())
            .is_some_and(&gone)
    });
    (items.len() != before).then(|| v.to_string())
}

/// Appids of the last wishlist kept in cache, however old (None: nothing usable). Only for
/// classifying items when a fresh read failed.
pub fn cached_wishlist_ids(db: &Db, steamid: &str) -> Option<Vec<u32>> {
    let (c, _) = db.cache_get_aged(&wishlist_key(steamid)).ok()??;
    parse_wishlist(&c)
        .ok()
        .map(|w| w.iter().map(|e| e.appid).collect())
}

pub(crate) fn cache_get_unless(db: &Db, key: &str, max_age_secs: i64) -> AppResult<Option<String>> {
    if max_age_secs <= 0 {
        return Ok(None);
    }
    db.cache_get(key, max_age_secs)
}

pub(crate) fn cached_price(v: &str) -> Option<Price> {
    if v == NO_PRICE {
        return None;
    }
    serde_json::from_str(v).ok()
}

/// `IStoreBrowseService/GetDLCForAppsSolr`: game appid -> DLC ids from Steam's search index.
/// One call covers hundreds of games; it can list DLCs the game's page leaves out, and misses some.
pub fn parse_dlc_index(json: &str) -> AppResult<HashMap<u32, Vec<u32>>> {
    let v: Value = serde_json::from_str(json)?;
    let lists = v["response"]["dlc_lists"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    Ok(lists
        .iter()
        .filter_map(|l| {
            let game = u32::try_from(l["parent_appid"].as_u64()?).ok()?;
            let ids = l["dlc_appids"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_u64().and_then(|n| u32::try_from(n).ok()))
                        .collect()
                })
                .unwrap_or_default();
            Some((game, ids))
        })
        .collect())
}

/// Shrinks game entries cached in the old format (the whole appdetails response, ~6 KB each, 20 MB
/// for a big library) to the fields the app uses, then VACUUMs. Runs once; keeps each entry's age.
/// Old "not listed" answers are dropped so they get the US fallback on the next scan.
pub fn compact_cache(db: &Db) -> AppResult<()> {
    if db.get_setting("cache_format")?.as_deref() == Some("2") {
        return Ok(());
    }
    db.exec("BEGIN")?;
    let rewritten = (|| -> AppResult<()> {
        for (key, value) in db.cache_scan("appdetails:")? {
            if value == NOT_LISTED || serde_json::from_str::<AppDetails>(&value).is_ok() {
                continue;
            }
            let appid = key.split(':').nth(1).and_then(|a| a.parse::<u32>().ok());
            match appid.map(|a| parse_appdetails(&value, a)) {
                Some(Ok(Some(mut d))) => {
                    d.price = None;
                    db.cache_replace(&key, &serde_json::to_string(&d)?)?;
                }
                _ => db.cache_delete(&key)?,
            }
        }
        Ok(())
    })();
    match rewritten {
        Ok(()) => {
            if let Err(e) = db.exec("COMMIT") {
                // Never leave the connection inside an open transaction.
                let _ = db.exec("ROLLBACK");
                return Err(e);
            }
        }
        Err(e) => {
            db.exec("ROLLBACK")?;
            return Err(e);
        }
    }
    db.vacuum()?;
    db.set_setting("cache_format", "2")
}
const DESC_BATCH: usize = 25;
/// Ids per GetItems call for bundle lookups (50 verified against the live API).
const BUNDLE_BATCH: usize = 50;
const BUNDLES_TTL: i64 = WEEK_SECS;
const BUNDLE_TTL: i64 = DAY_SECS;

/// Basic info for one app from IStoreBrowseService/GetItems. Its best_purchase_option is not
/// used: it can be a bundle (e.g. a Deluxe Edition), which is not the item's own price.
#[derive(Debug, Clone, PartialEq)]
pub struct StoreItem {
    pub appid: u32,
    pub name: String,
    pub kind: String,
    pub is_free: bool,
    pub parent: Option<u32>,
    pub coming_soon: bool,
    pub release: Option<ReleaseInfo>,
}

/// GetItems `release`: `steam_release_date` (unix seconds, also on released items),
/// `is_coming_soon`, `coming_soon_display` (date_full / date_month / date_quarter / date_year /
/// text_comingsoon / text_tba) and, for the text ones, `custom_release_date_message`.
/// `preorder` is filled in later from the price (see `merge_items`).
pub fn parse_release(i: &Value) -> (bool, Option<ReleaseInfo>) {
    let r = &i["release"];
    let coming = r["is_coming_soon"]
        .as_bool()
        .or_else(|| i["is_coming_soon"].as_bool())
        .unwrap_or(false);
    if !r.is_object() {
        // Fetched but Steam sent no block: an empty marker keeps `needs_release_refresh` false.
        return (coming, Some(ReleaseInfo::default()));
    }
    let date = num(&r["steam_release_date"]).filter(|d| *d > 0);
    let text = r["custom_release_date_message"]
        .as_str()
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_string);
    let precision = match r["coming_soon_display"].as_str() {
        Some("date_full") => Some("day"),
        Some("date_month") => Some("month"),
        Some("date_quarter") => Some("quarter"),
        Some("date_year") => Some("year"),
        Some(t) if t.starts_with("text") => Some("text"),
        // Released items carry only the date.
        _ if date.is_some() => Some("day"),
        _ => None,
    };
    let info = ReleaseInfo {
        date,
        precision: precision.map(str::to_string),
        text,
        preorder: false,
    };
    (coming, Some(info))
}

fn item_kind(code: u64) -> &'static str {
    match code {
        0 => "game",
        1 => "demo",
        4 => "dlc",
        11 => "music",
        // Seen on "Dying Light Standard Edition", listed among the game's DLCs.
        14 => "edition",
        _ => "other",
    }
}

pub fn parse_store_items(json: &str) -> AppResult<Vec<StoreItem>> {
    let v: Value = serde_json::from_str(json)?;
    let items = v["response"]["store_items"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    Ok(items
        .iter()
        .filter(|i| i["success"].as_u64() == Some(1))
        .filter_map(|i| {
            let appid = u32::try_from(i["appid"].as_u64()?).ok()?;
            let (coming_soon, release) = parse_release(i);
            Some(StoreItem {
                appid,
                name: i["name"].as_str().unwrap_or_default().to_string(),
                kind: item_kind(i["type"].as_u64().unwrap_or(u64::MAX)).to_string(),
                is_free: i["is_free"].as_bool().unwrap_or(false),
                parent: i["related_items"]["parent_appid"]
                    .as_u64()
                    .and_then(|n| u32::try_from(n).ok()),
                coming_soon,
                release,
            })
        })
        .collect())
}

/// Multi-appid `appdetails?filters=price_overview`: apps without a price come back as `"data": []`.
pub fn parse_prices(json: &str) -> AppResult<HashMap<u32, Price>> {
    let v: Value = serde_json::from_str(json)?;
    let obj = v.as_object().ok_or_else(|| {
        AppError::coded(
            Code::BadResponse,
            Some(Source::Steam),
            "prices: not an object",
        )
    })?;
    Ok(obj
        .iter()
        .filter_map(|(k, e)| {
            let p = e.get("data")?.get("price_overview")?;
            Some((k.parse().ok()?, parse_price(p)?))
        })
        .collect())
}

/// Combines GetItems basics with price_overview prices (same source of price as before batching).
pub fn merge_items(items: Vec<StoreItem>, prices: &HashMap<u32, Price>) -> Vec<AppDetails> {
    items
        .into_iter()
        .map(|i| AppDetails {
            price: prices.get(&i.appid).cloned(),
            release: i.release.map(|mut r| {
                // Coming soon and already for sale: a pre-order.
                r.preorder = i.coming_soon && prices.contains_key(&i.appid);
                r
            }),
            coming_soon: i.coming_soon,
            appid: i.appid,
            name: i.name,
            kind: i.kind,
            is_free: i.is_free,
            dlc: Vec::new(),
            header_image: None,
            parent: i.parent,
            region_locked: false,
        })
        .collect()
}

/// Store descriptions (BBCode stripped) from GetItems with `include_full_description`.
pub fn parse_descriptions(json: &str) -> AppResult<HashMap<u32, String>> {
    let v: Value = serde_json::from_str(json)?;
    let items = v["response"]["store_items"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    Ok(items
        .iter()
        .filter(|i| i["success"].as_u64() == Some(1))
        .filter_map(|i| {
            let appid = u32::try_from(i["appid"].as_u64()?).ok()?;
            let text = i["full_description_bbcode"].as_str().unwrap_or_default();
            Some((appid, crate::coverage::strip_bbcode(text)))
        })
        .collect())
}

/// A Steam bundle (store page `/bundle/<id>`), as read from GetItems with `include_included_items`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SteamBundle {
    pub bundleid: u32,
    pub name: String,
    /// Every app in the bundle (games and DLCs).
    pub included_appids: Vec<u32>,
    /// Bundle price in the region's currency, in cents.
    pub final_price: i64,
    pub bundle_discount_pct: u32,
    /// When true, Steam sells it only whole: owning part of it does not lower the price.
    pub must_purchase_as_set: bool,
}

/// The store sends most numbers as strings ("4619"); accepts both.
fn num(v: &Value) -> Option<i64> {
    v.as_i64()
        .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
}

/// GetItems with `include_all_purchase_options`: for each returned app, the ids of the Steam
/// bundles that contain it (purchase options with a `bundleid`). Apps with none map to an empty list.
pub fn parse_app_bundles(json: &str) -> AppResult<HashMap<u32, Vec<u32>>> {
    let v: Value = serde_json::from_str(json)?;
    let items = v["response"]["store_items"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    Ok(items
        .iter()
        .filter_map(|i| {
            let appid = u32::try_from(num(&i["appid"])?).ok()?;
            let mut ids: Vec<u32> = i["purchase_options"]
                .as_array()
                .map(|o| {
                    o.iter()
                        .filter_map(|p| u32::try_from(num(&p["bundleid"])?).ok())
                        .collect()
                })
                .unwrap_or_default();
            ids.sort_unstable();
            ids.dedup();
            Some((appid, ids))
        })
        .collect())
}

/// GetItems on bundle ids with `include_included_items`: name, apps and price of each bundle.
/// Bundles that are not sold (no purchase option) are skipped.
pub fn parse_bundles(json: &str) -> AppResult<Vec<SteamBundle>> {
    let v: Value = serde_json::from_str(json)?;
    let items = v["response"]["store_items"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    Ok(items
        .iter()
        .filter(|i| i["success"].as_u64() == Some(1))
        .filter_map(|i| {
            let best = &i["best_purchase_option"];
            let bundleid = u32::try_from(num(&best["bundleid"]).or_else(|| num(&i["id"]))?).ok()?;
            Some(SteamBundle {
                bundleid,
                name: i["name"].as_str()?.to_string(),
                included_appids: i["included_appids"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| u32::try_from(num(x)?).ok())
                            .collect()
                    })
                    .unwrap_or_default(),
                final_price: num(&best["final_price_in_cents"])?,
                bundle_discount_pct: u32::try_from(num(&best["bundle_discount_pct"]).unwrap_or(0))
                    .unwrap_or(0),
                must_purchase_as_set: best["must_purchase_as_set"].as_bool().unwrap_or(false),
            })
        })
        .collect())
}

pub struct Steam {
    http: reqwest::Client,
    store_limit: RateLimiter,
    /// Consecutive failed appdetails calls (see `appdetails_page`).
    fail_streak: AtomicU32,
    /// "Steam asked us to stop until T" (429): checked before every request (item 85).
    pause: SteamPause,
}

impl Steam {
    pub fn new() -> Self {
        Self {
            http: reqwest::Client::builder()
                .user_agent("DealScout")
                .timeout(Duration::from_secs(20))
                .build()
                .expect("http client"),
            store_limit: RateLimiter::new(crate::ratelimit::STEAM_STORE_GAP),
            fail_streak: AtomicU32::new(0),
            pause: SteamPause::default(),
        }
    }

    /// The rate-limit pause (the app wires saving and loading it at startup).
    pub fn pause(&self) -> &SteamPause {
        &self.pause
    }

    /// When Steam calls resume, while a 429 pause is on.
    pub fn paused_until(&self) -> Option<i64> {
        self.pause.active(pause::now_secs())
    }

    /// How many 429s Steam has answered so far (see `SteamPause::hits`).
    pub fn pause_hits(&self) -> u32 {
        self.pause.hits()
    }

    /// Err(`SteamRateLimited`) while the pause is on: callers that loop use it to stop early.
    pub fn ensure_not_paused(&self) -> AppResult<()> {
        match self.paused_until() {
            Some(until) => Err(AppError::SteamRateLimited { until }),
            None => Ok(()),
        }
    }

    /// The store limiter's wait (>= 1.5 s between calls), skipped while paused: the call after it
    /// fails at once without touching the network, so a paused round does not crawl.
    async fn store_wait(&self) {
        if self.paused_until().is_none() {
            self.store_limit.wait().await;
        }
    }

    /// The pause before a retry; no point waiting when Steam asked for a long stop.
    async fn retry_wait(&self) {
        if self.paused_until().is_none() {
            tokio::time::sleep(RETRY_DELAY).await;
        }
    }

    /// Checks a Web API key with one uncached call (the owned-games call the scan makes).
    pub async fn test_key(&self, key: &str, steamid: &str) -> AppResult<()> {
        let rb = self
            .http
            .get("https://api.steampowered.com/IPlayerService/GetOwnedGames/v1/")
            .query(&[("key", key), ("steamid", steamid)]);
        self.send(rb, true).await.map(|_| ())
    }

    pub async fn owned_games(
        &self,
        db: &Db,
        key: &str,
        steamid: &str,
        fresh: bool,
    ) -> AppResult<Vec<OwnedGame>> {
        let ck = format!("owned:{steamid}");
        if let Some(c) = cache_get_unless(db, &ck, owned_age(fresh))? {
            return parse_owned(&c);
        }
        let body = self
            .get_query(
                "https://api.steampowered.com/IPlayerService/GetOwnedGames/v1/",
                &[
                    ("key", key.to_string()),
                    ("steamid", steamid.to_string()),
                    ("include_appinfo", "1".into()),
                    ("include_played_free_games", "1".into()),
                ],
            )
            .await?;
        let games = parse_owned(&body)?;
        // Empty usually means a private profile: don't pin that for the whole TTL.
        if !games.is_empty() {
            db.cache_put(&ck, &body)?;
        }
        Ok(games)
    }

    /// The wishlist with the user's order and the date each item was added. The cache holds
    /// Steam's raw answer, so no format change: an old entry just reads as priority 0 / date 0.
    pub async fn wishlist_entries(
        &self,
        db: &Db,
        steamid: &str,
        fresh: bool,
    ) -> AppResult<Vec<WishlistEntry>> {
        let ck = wishlist_key(steamid);
        if let Some(c) = cache_get_unless(db, &ck, wishlist_age(fresh))? {
            return parse_wishlist(&c);
        }
        let body = match self
            .get_query(
                "https://api.steampowered.com/IWishlistService/GetWishlist/v1/",
                &[("steamid", steamid.to_string())],
            )
            .await
        {
            Ok(b) => b,
            // Paused by a 429: the last wishlist we saw, however old, beats none at all.
            Err(e @ AppError::SteamRateLimited { .. }) => {
                return match db.cache_get_aged(&ck)? {
                    Some((old, _)) => parse_wishlist(&old),
                    None => Err(e),
                };
            }
            Err(e) => return Err(e),
        };
        let entries = parse_wishlist(&body)?;
        if !entries.is_empty() {
            db.cache_put(&ck, &body)?;
        }
        Ok(entries)
    }

    /// Cached per (appid, cc, lang). Only cache-misses wait on the store limiter.
    /// DLC ids of one game, from its store page (cached `game_ttl`). Refetched early when `known`
    /// (the batched DLC index) has an id the cached list lacks: a new DLC. Index ids are merged in.
    /// A page missing in this region is read from the US store (region-locked games, e.g. some
    /// anime titles in BR). `None`: no page anywhere and nothing in the index.
    pub async fn game_dlcs(
        &self,
        db: &Db,
        appid: u32,
        cc: &str,
        lang: &str,
        known: &[u32],
    ) -> AppResult<Option<Vec<u32>>> {
        let ck = format!("appdetails:{appid}:{cc}:{lang}");
        let cached = db.cache_get_aged(&ck)?;
        let old: Option<AppDetails> = cached
            .as_ref()
            .and_then(|(c, _)| serde_json::from_str(c).ok());
        match (&cached, &old) {
            (Some((_, age)), Some(d))
                if *age <= game_ttl(appid) && known.iter().all(|k| d.dlc.contains(k)) =>
            {
                return Ok(Some(d.dlc.clone()));
            }
            // No page in this region nor in the US: usually delisted for good.
            (Some((c, age)), None) if c == NOT_LISTED && *age <= META_TTL && known.is_empty() => {
                return Ok(None);
            }
            _ => {}
        }
        let merged = |mut dlc: Vec<u32>| {
            for k in known {
                if !dlc.contains(k) {
                    dlc.push(*k);
                }
            }
            dlc
        };
        match self.fetch_game(appid, cc, lang).await {
            Ok(page) => {
                // A page that vanished (or a passing store hiccup) must not erase a known list.
                if page.is_none()
                    && let Some(d) = &old
                    && !d.dlc.is_empty()
                {
                    // Re-stored as is: restarts its age, so it is not refetched every scan.
                    if let Some((c, _)) = &cached {
                        db.cache_put(&ck, c)?;
                    }
                    return Ok(Some(merged(d.dlc.clone())));
                }
                if page.is_none() && known.is_empty() {
                    db.cache_put(&ck, NOT_LISTED)?;
                    return Ok(None);
                }
                // No page but the index knows DLCs: keep those (and stop refetching every scan).
                let mut d = page.unwrap_or_else(|| AppDetails {
                    appid,
                    name: String::new(),
                    kind: "game".into(),
                    is_free: false,
                    dlc: Vec::new(),
                    price: None,
                    header_image: None,
                    parent: None,
                    region_locked: false,
                    coming_soon: false,
                    release: None,
                });
                d.dlc = merged(d.dlc);
                d.price = None;
                db.cache_put(&ck, &serde_json::to_string(&d)?)?;
                Ok(Some(d.dlc))
            }
            // An older list beats none; the caller counts only games with no list at all.
            // Not cached, so the next scan asks the store again.
            Err(e) => match old {
                Some(d) => Ok(Some(merged(d.dlc))),
                None if !known.is_empty() => Ok(Some(known.to_vec())),
                None => Err(e),
            },
        }
    }

    async fn fetch_game(&self, appid: u32, cc: &str, lang: &str) -> AppResult<Option<AppDetails>> {
        if let Some(d) = self.appdetails_page(appid, cc, lang).await? {
            return Ok(Some(d));
        }
        if cc == "us" {
            return Ok(None);
        }
        self.appdetails_page(appid, "us", lang).await
    }

    /// One appdetails call, retried once after `RETRY_DELAY` (rate limit, timeout). After
    /// `FAIL_STREAK` failures in a row (outage, long rate limit) calls fail fast without the
    /// retry wait, so a scan of thousands of games does not stall for hours; a success resets it.
    async fn appdetails_page(
        &self,
        appid: u32,
        cc: &str,
        lang: &str,
    ) -> AppResult<Option<AppDetails>> {
        let query = [
            ("appids", appid.to_string()),
            ("cc", cc.to_string()),
            ("l", lang.to_string()),
            ("filters", "basic,price_overview".to_string()),
        ];
        let url = "https://store.steampowered.com/api/appdetails";
        self.store_wait().await;
        let mut res = self.get_query(url, &query).await;
        if retriable(&res) && self.fail_streak.load(Ordering::Relaxed) < FAIL_STREAK {
            self.retry_wait().await;
            self.store_wait().await;
            res = self.get_query(url, &query).await;
        }
        match res {
            Ok(body) => {
                self.fail_streak.store(0, Ordering::Relaxed);
                parse_appdetails(&body, appid)
            }
            // A 429 has its own path (the pause); it does not count as an outage.
            Err(e @ AppError::SteamRateLimited { .. }) => Err(e),
            Err(e) => {
                self.fail_streak.fetch_add(1, Ordering::Relaxed);
                Err(e)
            }
        }
    }

    /// Starts a scan with retries enabled even if the last one ended during an outage.
    pub fn reset_failures(&self) {
        self.fail_streak.store(0, Ordering::Relaxed);
    }

    /// DLC ids per game from Steam's search index, `INDEX_BATCH` games per call. Best effort: a
    /// batch that fails twice is skipped (its games just get no early refresh).
    pub async fn dlc_index(&self, appids: &[u32], cc: &str) -> HashMap<u32, Vec<u32>> {
        let mut out = HashMap::new();
        for chunk in appids.chunks(INDEX_BATCH) {
            let input = serde_json::json!({
                "appids": chunk,
                "context": { "language": "english", "country_code": cc.to_uppercase() },
            })
            .to_string();
            let mut got = None;
            for attempt in 0..2 {
                if attempt > 0 {
                    self.retry_wait().await;
                }
                self.store_wait().await;
                let r = self
                    .get_query(
                        "https://api.steampowered.com/IStoreBrowseService/GetDLCForAppsSolr/v1/",
                        &[("input_json", input.clone())],
                    )
                    .await
                    .and_then(|b| parse_dlc_index(&b));
                match r {
                    Ok(m) => {
                        got = Some(m);
                        break;
                    }
                    Err(e) if attempt > 0 => log::warn!("dlc index batch skipped: {e}"),
                    Err(_) => {}
                }
            }
            out.extend(got.unwrap_or_default());
        }
        out
    }

    /// Every DLC id on the store's DLC page of a game (cached 7 days under `dlcpage:{appid}:{cc}`;
    /// errors are never cached). Pages through `total_count`, one limiter wait per call, one retry.
    pub async fn store_dlc_page(&self, db: &Db, appid: u32, cc: &str) -> AppResult<Vec<u32>> {
        let ck = format!("dlcpage:{appid}:{cc}");
        if let Some((c, age)) = db.cache_get_aged(&ck)?
            && age <= WEEK_SECS
            && let Ok(ids) = serde_json::from_str::<Vec<u32>>(&c)
        {
            return Ok(ids);
        }
        let url = format!(
            "https://store.steampowered.com/dlc/{appid}/x/ajaxgetfilteredrecommendations/render/"
        );
        let mut all: Vec<u32> = Vec::new();
        let mut start = 0usize;
        for _ in 0..DLC_PAGE_MAX_CALLS {
            let query = [
                ("query", String::new()),
                ("start", start.to_string()),
                ("count", DLC_PAGE_COUNT.to_string()),
                ("tagids", String::new()),
                ("sort", "app_dlc_rank".to_string()),
                ("app_types", String::new()),
                ("curations", String::new()),
                ("reset", "false".to_string()),
                ("cc", cc.to_string()),
            ];
            let mut res = Err(AppError::coded(
                Code::Internal,
                Some(Source::Steam),
                "no attempt",
            ));
            for attempt in 0..2 {
                if attempt > 0 {
                    self.retry_wait().await;
                }
                self.store_wait().await;
                res = self
                    .get_en(&url, &query)
                    .await
                    .and_then(|b| parse_dlc_page(&b));
                if res.is_ok() {
                    break;
                }
            }
            let page = res?;
            let next = next_page_start(start, &page)?;
            for id in page.ids {
                if !all.contains(&id) {
                    all.push(id);
                }
            }
            match next {
                Some(n) => start = n,
                None => break,
            }
        }
        db.cache_put(&ck, &serde_json::to_string(&all)?)?;
        Ok(all)
    }

    /// Name, type and price for many apps, `BATCH` ids per call. Name/type/base game are cached
    /// `META_TTL` (`item:` keys) and prices `price_max_age` (`price:` keys), so a daily rescan only
    /// refetches prices: one call per batch instead of two. Ids the store does not return
    /// (delisted, region-locked) are cached as `NOT_LISTED` for a week. A batch is retried once;
    /// if it still fails its ids go to `failed` and the other batches are kept.
    pub async fn items_details(
        &self,
        db: &Db,
        ids: &[u32],
        cc: &str,
        lang: &str,
        price_max_age: i64,
        mut on_progress: impl FnMut(u32, u32),
    ) -> AppResult<Fetched> {
        let mut unique = ids.to_vec();
        unique.sort_unstable();
        unique.dedup();
        let total = unique.len() as u32;
        let meta_key = |id: u32| format!("item:{id}:{cc}:{lang}");
        let price_key = |id: u32| format!("price:{id}:{cc}");
        let mut out = Fetched::default();
        let mut full = Vec::new();
        let mut reprice = Vec::new();
        let mut settled = 0;
        for id in unique {
            let meta = match db.cache_get_aged(&meta_key(id))? {
                Some((c, age)) if c == NOT_LISTED && age <= WEEK_SECS => {
                    settled += 1;
                    continue;
                }
                Some((c, age)) => serde_json::from_str::<AppDetails>(&c)
                    .ok()
                    .filter(|d| age <= meta_ttl(d)),
                None => None,
            };
            // Entries cached before release data existed: the ones with no price are the likely
            // unreleased items, so they are fetched again once (free and priced ones stay).
            let meta = match meta {
                Some(d)
                    if needs_release_refresh(
                        &d,
                        db.cache_get_aged(&price_key(id))?
                            .as_ref()
                            .map(|(p, _)| p.as_str()),
                    ) =>
                {
                    None
                }
                m => m,
            };
            match meta {
                // Free items have no price to refresh.
                Some(d) if d.is_free => {
                    out.items.insert(id, d);
                }
                Some(mut d) => match cache_get_unless(db, &price_key(id), price_max_age)? {
                    Some(p) => {
                        d.price = cached_price(&p);
                        out.items.insert(id, d);
                    }
                    None => reprice.push(d),
                },
                None => full.push(id),
            }
        }
        let mut done = settled + out.items.len() as u32;
        if total > 0 {
            on_progress(done, total);
        }
        let put_price = |id: u32, p: Option<&Price>| -> AppResult<()> {
            let v = match p {
                Some(p) => serde_json::to_string(p)?,
                None => NO_PRICE.to_string(),
            };
            db.cache_put(&price_key(id), &v)
        };
        for chunk in reprice.chunks(BATCH) {
            let ids: Vec<u32> = chunk.iter().map(|d| d.appid).collect();
            let prices = match self.fetch_prices(&ids, cc).await {
                Ok(p) => Ok(p),
                Err(_) => {
                    self.retry_wait().await;
                    self.fetch_prices(&ids, cc).await
                }
            };
            for d in chunk {
                let mut d = d.clone();
                match &prices {
                    Ok(p) => {
                        d.price = p.get(&d.appid).cloned();
                        put_price(d.appid, d.price.as_ref())?;
                    }
                    // Keep the item with its last fetched price, but report it as not checked.
                    Err(_) => {
                        if let Some((p, _)) = db.cache_get_aged(&price_key(d.appid))? {
                            d.price = cached_price(&p);
                        }
                        out.failed.push(d.appid);
                    }
                }
                out.items.insert(d.appid, d);
            }
            done += chunk.len() as u32;
            on_progress(done, total);
        }
        for chunk in full.chunks(BATCH) {
            let fetched = match self.fetch_batch(chunk, cc, lang).await {
                Ok(list) => Ok(list),
                Err(_) => {
                    self.retry_wait().await;
                    self.fetch_batch(chunk, cc, lang).await
                }
            };
            match fetched {
                Ok(list) => {
                    let returned: HashSet<u32> = list.iter().map(|d| d.appid).collect();
                    for d in list {
                        db.cache_put(&meta_key(d.appid), &serde_json::to_string(&d)?)?;
                        put_price(d.appid, d.price.as_ref())?;
                        out.items.insert(d.appid, d);
                    }
                    for &id in chunk.iter().filter(|id| !returned.contains(id)) {
                        db.cache_put(&meta_key(id), NOT_LISTED)?;
                    }
                }
                Err(e) => {
                    log::warn!("store batch of {} apps failed: {e}", chunk.len());
                    out.failed.extend_from_slice(chunk);
                }
            }
            done += chunk.len() as u32;
            on_progress(done, total);
        }
        Ok(out)
    }

    /// A chunk that fails twice is skipped (its ids get no description, so no verdict) instead of
    /// discarding the others; `on_progress(done, total)` fires after each chunk.
    pub async fn descriptions(
        &self,
        db: &Db,
        ids: &[u32],
        mut on_progress: impl FnMut(u32, u32),
    ) -> AppResult<HashMap<u32, String>> {
        let mut unique = ids.to_vec();
        unique.sort_unstable();
        unique.dedup();
        let key = |id: u32| format!("desc:{id}");
        let mut out = HashMap::new();
        let mut todo = Vec::new();
        for id in unique {
            match db.cache_get(&key(id), WEEK_SECS)? {
                Some(c) if c == NOT_LISTED => {}
                Some(c) => {
                    out.insert(id, c);
                }
                None => todo.push(id),
            }
        }
        let total = todo.len() as u32;
        let mut done = 0;
        // Full descriptions are long: smaller chunks keep each response a reasonable size.
        for chunk in todo.chunks(DESC_BATCH) {
            let found = match self.fetch_descriptions(chunk).await {
                Ok(f) => Ok(f),
                Err(_) => {
                    self.retry_wait().await;
                    self.fetch_descriptions(chunk).await
                }
            };
            done += chunk.len() as u32;
            on_progress(done, total);
            let found = match found {
                Ok(f) => f,
                Err(e) => {
                    // No verdict for these passes (safe); logged so it is diagnosable.
                    log::warn!("pass descriptions skipped for {} apps: {e}", chunk.len());
                    continue;
                }
            };
            for &id in chunk {
                match found.get(&id) {
                    Some(d) => {
                        db.cache_put(&key(id), d)?;
                        out.insert(id, d.clone());
                    }
                    None => db.cache_put(&key(id), NOT_LISTED)?,
                }
            }
        }
        Ok(out)
    }

    /// Ids of the Steam bundles that contain each app (one GetItems call per `BUNDLE_BATCH` apps).
    /// Cached a week per app. A chunk that fails twice is skipped (those apps get no bundles).
    pub async fn bundle_ids_for(
        &self,
        db: &Db,
        appids: &[u32],
        cc: &str,
        mut on_progress: impl FnMut(u32, u32),
    ) -> AppResult<HashMap<u32, Vec<u32>>> {
        let cc = cc.to_lowercase();
        let key = |id: u32| format!("bundles:{id}:{cc}");
        let mut unique = appids.to_vec();
        unique.sort_unstable();
        unique.dedup();
        let mut out = HashMap::new();
        let mut todo = Vec::new();
        for id in unique {
            match db.cache_get(&key(id), BUNDLES_TTL)? {
                Some(c) => {
                    out.insert(id, serde_json::from_str(&c).unwrap_or_default());
                }
                None => todo.push(id),
            }
        }
        let total = todo.len() as u32;
        let mut done = 0;
        for chunk in todo.chunks(BUNDLE_BATCH) {
            let found = match self.fetch_app_bundles(chunk, &cc).await {
                Ok(f) => Ok(f),
                Err(_) => {
                    self.retry_wait().await;
                    self.fetch_app_bundles(chunk, &cc).await
                }
            };
            done += chunk.len() as u32;
            on_progress(done, total);
            match found {
                Ok(found) => {
                    // Apps missing from the response are not cached (may be a transient gap).
                    for &id in chunk {
                        if let Some(ids) = found.get(&id) {
                            db.cache_put(&key(id), &serde_json::to_string(ids)?)?;
                            out.insert(id, ids.clone());
                        }
                    }
                }
                Err(e) => log::warn!("bundle ids skipped for {} apps: {e}", chunk.len()),
            }
        }
        Ok(out)
    }

    /// Name, contents and price of each bundle. Cached a day per bundle (prices change).
    pub async fn bundle_details(
        &self,
        db: &Db,
        bundleids: &[u32],
        cc: &str,
        mut on_progress: impl FnMut(u32, u32),
    ) -> AppResult<HashMap<u32, SteamBundle>> {
        let cc = cc.to_lowercase();
        let key = |id: u32| format!("bundle:{id}:{cc}");
        let mut unique = bundleids.to_vec();
        unique.sort_unstable();
        unique.dedup();
        let mut out = HashMap::new();
        let mut todo = Vec::new();
        for id in unique {
            match db.cache_get(&key(id), BUNDLE_TTL)? {
                Some(c) if c == NOT_LISTED => {}
                Some(c) => match serde_json::from_str::<SteamBundle>(&c) {
                    Ok(b) => {
                        out.insert(id, b);
                    }
                    Err(_) => todo.push(id),
                },
                None => todo.push(id),
            }
        }
        let total = todo.len() as u32;
        let mut done = 0;
        for chunk in todo.chunks(BUNDLE_BATCH) {
            let found = match self.fetch_bundles(chunk, &cc).await {
                Ok(f) => Ok(f),
                Err(_) => {
                    self.retry_wait().await;
                    self.fetch_bundles(chunk, &cc).await
                }
            };
            done += chunk.len() as u32;
            on_progress(done, total);
            match found {
                Ok(found) => {
                    let found: HashMap<u32, SteamBundle> =
                        found.into_iter().map(|b| (b.bundleid, b)).collect();
                    for &id in chunk {
                        // Absent bundles are not cached: a transient failure must not hide them.
                        if let Some(b) = found.get(&id) {
                            db.cache_put(&key(id), &serde_json::to_string(b)?)?;
                            out.insert(id, b.clone());
                        }
                    }
                }
                Err(e) => log::warn!("bundle details skipped for {} bundles: {e}", chunk.len()),
            }
        }
        Ok(out)
    }

    async fn fetch_app_bundles(&self, ids: &[u32], cc: &str) -> AppResult<HashMap<u32, Vec<u32>>> {
        let input = serde_json::json!({
            "ids": ids.iter().map(|id| serde_json::json!({ "appid": id })).collect::<Vec<_>>(),
            "context": { "language": "english", "country_code": cc.to_uppercase() },
            "data_request": { "include_all_purchase_options": true },
        });
        self.store_wait().await;
        parse_app_bundles(
            &self
                .get_query(
                    "https://api.steampowered.com/IStoreBrowseService/GetItems/v1/",
                    &[("input_json", input.to_string())],
                )
                .await?,
        )
    }

    async fn fetch_bundles(&self, ids: &[u32], cc: &str) -> AppResult<Vec<SteamBundle>> {
        let input = serde_json::json!({
            "ids": ids.iter().map(|id| serde_json::json!({ "bundleid": id })).collect::<Vec<_>>(),
            "context": { "language": "english", "country_code": cc.to_uppercase() },
            "data_request": {
                "include_all_purchase_options": true,
                "include_included_items": true,
                "include_basic_info": true,
            },
        });
        self.store_wait().await;
        parse_bundles(
            &self
                .get_query(
                    "https://api.steampowered.com/IStoreBrowseService/GetItems/v1/",
                    &[("input_json", input.to_string())],
                )
                .await?,
        )
    }

    async fn fetch_descriptions(&self, ids: &[u32]) -> AppResult<HashMap<u32, String>> {
        let input = serde_json::json!({
            "ids": ids.iter().map(|id| serde_json::json!({ "appid": id })).collect::<Vec<_>>(),
            "context": { "language": "english", "country_code": "US" },
            "data_request": { "include_full_description": true },
        });
        self.store_wait().await;
        parse_descriptions(
            &self
                .get_query(
                    "https://api.steampowered.com/IStoreBrowseService/GetItems/v1/",
                    &[("input_json", input.to_string())],
                )
                .await?,
        )
    }

    async fn fetch_batch(&self, ids: &[u32], cc: &str, lang: &str) -> AppResult<Vec<AppDetails>> {
        let input = serde_json::json!({
            "ids": ids.iter().map(|id| serde_json::json!({ "appid": id })).collect::<Vec<_>>(),
            "context": { "language": lang, "country_code": cc.to_uppercase() },
            "data_request": { "include_basic_info": true, "include_release": true },
        });
        self.store_wait().await;
        let items = parse_store_items(
            &self
                .get_query(
                    "https://api.steampowered.com/IStoreBrowseService/GetItems/v1/",
                    &[("input_json", input.to_string())],
                )
                .await?,
        )?;
        let prices = self.fetch_prices(ids, cc).await?;
        Ok(merge_items(items, &prices))
    }

    async fn fetch_prices(&self, ids: &[u32], cc: &str) -> AppResult<HashMap<u32, Price>> {
        let appids = ids.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
        self.store_wait().await;
        parse_prices(
            &self
                .get_query(
                    "https://store.steampowered.com/api/appdetails",
                    &[
                        ("appids", appids),
                        ("cc", cc.to_string()),
                        ("filters", "price_overview".to_string()),
                    ],
                )
                .await?,
        )
    }

    /// Like `get_query`, asking for English (the DLC page ignores `l`).
    async fn get_en(&self, url: &str, query: &[(&str, String)]) -> AppResult<String> {
        let rb = self
            .http
            .get(url)
            .header("Accept-Language", "en")
            .query(query);
        self.send(rb, false).await
    }

    async fn get_query(&self, url: &str, query: &[(&str, String)]) -> AppResult<String> {
        // Only the Web API calls carry a key; on the store pages a 403 is not a bad key.
        let keyed = query.iter().any(|(k, _)| *k == "key");
        self.send(self.http.get(url).query(query), keyed).await
    }

    /// The one place every Steam request goes through. While a 429 pause is on it fails without
    /// touching the network. A 429 starts the pause from `Retry-After` (see `pause`); so does a 403
    /// that carries `Retry-After` on a keyless call (Steam throttles like that, and a keyless 403
    /// is never a bad key; a plain 403 is not treated as a limit).
    async fn send(&self, rb: reqwest::RequestBuilder, keyed: bool) -> AppResult<String> {
        self.ensure_not_paused()?;
        let r = rb
            .send()
            .await
            .map_err(|e| AppError::from_reqwest(e, keyed).with_source(Source::Steam))?;
        let status = r.status();
        let retry_after = r
            .headers()
            .get(reqwest::header::RETRY_AFTER)
            .and_then(|h| h.to_str().ok());
        if status.as_u16() == 429 || (status.as_u16() == 403 && !keyed && retry_after.is_some()) {
            let until = self.pause.start(retry_after, pause::now_secs());
            log::warn!(
                "Steam asked to slow down (HTTP {}): calls paused until {until} (unix)",
                status.as_u16()
            );
            return Err(AppError::SteamRateLimited { until });
        }
        let r = r
            .error_for_status()
            .map_err(|e| AppError::from_reqwest(e, keyed).with_source(Source::Steam))?;
        r.text()
            .await
            .map_err(|e| AppError::from_reqwest(e, keyed).with_source(Source::Steam))
    }
}

/// A failure worth a second try: not a success, and not a 429 pause (retrying would only fail).
fn retriable<T>(res: &AppResult<T>) -> bool {
    matches!(res, Err(e) if !matches!(e, AppError::SteamRateLimited { .. }))
}

#[cfg(test)]
mod tests {
    #[test]
    fn malformed_prices_are_none_not_zero() {
        let ok = serde_json::json!({"currency": "BRL", "initial": 1000, "final": 500, "discount_percent": 50});
        assert_eq!(parse_price(&ok).unwrap().final_, 500);
        for bad in [
            serde_json::json!({"currency": "BRL", "initial": 1000, "discount_percent": 50}),
            serde_json::json!({"currency": "", "initial": 1000, "final": 500, "discount_percent": 50}),
            serde_json::json!({"currency": "BRL", "initial": 1000, "final": "5,00", "discount_percent": 50}),
            serde_json::json!({"currency": "BRL", "initial": 1000, "final": 500, "discount_percent": 5000000000u64}),
        ] {
            assert_eq!(parse_price(&bad), None, "{bad}");
        }
    }

    use super::*;

    const DLC_PAGE_FAKE: &str = r#"{"success":1,"total_count":"4","start":0,"results_html":"<a data-ds-appid=\"11\"></a><a data-ds-appid=\"12\"></a><a data-ds-appid=\"11\"></a><a data-ds-appid=\"13,14\"></a><a data-ds-appid=\"15\">"}"#;

    #[test]
    fn dlc_page_parses_unique_ids_and_total() {
        let p = parse_dlc_page(DLC_PAGE_FAKE).unwrap();
        assert_eq!(p.ids, vec![11, 12, 15]);
        assert_eq!(p.total, 4);
        // 5 rows: the repeated id and the bundle row count for paging.
        assert_eq!(p.rows, 5);
        assert!(parse_dlc_page(r#"{"success":0}"#).is_err());
        let empty = parse_dlc_page(r#"{"success":1,"total_count":0,"results_html":""}"#).unwrap();
        assert!(empty.ids.is_empty() && empty.total == 0);
    }

    #[test]
    fn dlc_page_paging_advances_by_rows_and_rejects_empty_pages() {
        let page = |rows, total| DlcPage {
            ids: Vec::new(),
            total,
            rows,
        };
        assert_eq!(next_page_start(0, &page(5, 12)).unwrap(), Some(5));
        assert_eq!(next_page_start(10, &page(2, 12)).unwrap(), None);
        // Empty answer while more exist: error (never cached); empty and done: fine.
        assert!(next_page_start(0, &page(0, 12)).is_err());
        assert_eq!(next_page_start(0, &page(0, 0)).unwrap(), None);
        assert_eq!(next_page_start(12, &page(0, 12)).unwrap(), None);
    }

    #[test]
    fn dlc_page_selection_rule() {
        assert!(!wants_dlc_page(0));
        assert!(!wants_dlc_page(19));
        assert!(wants_dlc_page(20));
        assert!(wants_dlc_page(200));
    }

    #[test]
    fn page_extras_dedupes_and_drops_known() {
        assert_eq!(page_extras(&[1, 2], &[2, 3, 3, 4, 1]), vec![3, 4]);
        assert!(page_extras(&[1], &[1]).is_empty());
    }

    #[test]
    fn validate_extras_keeps_only_dlc_of_the_game() {
        let mk = |appid, kind: &str, parent| AppDetails {
            appid,
            name: String::new(),
            kind: kind.into(),
            is_free: false,
            dlc: Vec::new(),
            price: None,
            header_image: None,
            parent,
            region_locked: false,
            coming_soon: false,
            release: None,
        };
        let details: HashMap<u32, AppDetails> = [
            (3, mk(3, "dlc", Some(100))),
            (4, mk(4, "dlc", Some(200))),
            (5, mk(5, "music", Some(100))),
            (6, mk(6, "dlc", None)),
        ]
        .into_iter()
        .collect();
        let (kept, dropped) = validate_extras(100, &[3, 4, 5, 6, 7], &details);
        assert_eq!(kept, vec![3]);
        assert_eq!(dropped, 4);
    }

    fn fx(name: &str) -> String {
        std::fs::read_to_string(format!(
            "{}/tests/fixtures/{name}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap()
    }

    #[test]
    fn release_info_is_parsed_for_coming_soon_text_and_released_items() {
        let items = parse_store_items(&fx("steam_items_release.json")).unwrap();
        let by: HashMap<u32, &StoreItem> = items.iter().map(|i| (i.appid, i)).collect();
        let day = by[&1001];
        assert!(day.coming_soon);
        let r = day.release.as_ref().unwrap();
        assert_eq!(
            (r.date, r.precision.as_deref()),
            (Some(1797778800), Some("day"))
        );
        assert_eq!(
            by[&1002].release.as_ref().unwrap().precision.as_deref(),
            Some("quarter")
        );
        let text = by[&1003].release.as_ref().unwrap();
        assert_eq!((text.date, text.precision.as_deref()), (None, Some("text")));
        assert_eq!(text.text.as_deref(), Some("Coming soon"));
        let released = by[&1005];
        assert!(!released.coming_soon);
        assert_eq!(released.release.as_ref().unwrap().date, Some(1303186800));
        assert!(!by[&1006].coming_soon);
        // Fetched without a release block: marked as fetched, so it is not refetched forever.
        assert_eq!(by[&1006].release, Some(ReleaseInfo::default()));
        let d = merge_items(vec![by[&1006].clone()], &HashMap::new()).remove(0);
        assert!(!needs_release_refresh(&d, Some(NO_PRICE)));
    }

    #[test]
    fn a_coming_soon_item_with_a_price_is_a_preorder() {
        let items = parse_store_items(&fx("steam_items_release.json")).unwrap();
        let price = Price {
            currency: "BRL".into(),
            initial: 4800,
            final_: 4800,
            discount_percent: 0,
        };
        let prices: HashMap<u32, Price> = [(1004, price.clone()), (1005, price)].into();
        let out: HashMap<u32, AppDetails> = merge_items(items, &prices)
            .into_iter()
            .map(|d| (d.appid, d))
            .collect();
        assert!(out[&1004].coming_soon && out[&1004].release.as_ref().unwrap().preorder);
        assert!(out[&1001].coming_soon && !out[&1001].release.as_ref().unwrap().preorder);
        // Released and priced: not a pre-order.
        assert!(!out[&1005].coming_soon && !out[&1005].release.as_ref().unwrap().preorder);
    }

    #[test]
    fn coming_soon_metadata_is_cached_a_day_and_old_entries_still_parse() {
        let mut d: AppDetails = serde_json::from_str(
            r#"{"appid":1,"name":"x","kind":"dlc","isFree":false,"dlc":[],"price":null,"headerImage":null}"#,
        )
        .unwrap();
        assert!(!d.coming_soon && d.release.is_none());
        assert_eq!(meta_ttl(&d), META_TTL);
        d.coming_soon = true;
        assert_eq!(meta_ttl(&d), DAY_SECS);
    }

    #[test]
    fn old_unpriced_entries_are_refreshed_once_for_release_data() {
        let mut d: AppDetails = serde_json::from_str(
            r#"{"appid":1,"name":"x","kind":"dlc","isFree":false,"dlc":[],"price":null,"headerImage":null}"#,
        )
        .unwrap();
        // No price anywhere: may be unreleased.
        assert!(needs_release_refresh(&d, None));
        assert!(needs_release_refresh(&d, Some(NO_PRICE)));
        // Priced: released, left alone. Free: nothing to learn.
        let p = r#"{"currency":"BRL","initial":1,"final":1,"discountPercent":0}"#;
        assert!(!needs_release_refresh(&d, Some(p)));
        d.is_free = true;
        assert!(!needs_release_refresh(&d, None));
        // Already fetched with release data.
        d.is_free = false;
        d.release = Some(ReleaseInfo::default());
        assert!(!needs_release_refresh(&d, None));
    }

    #[test]
    fn owned() {
        let g = parse_owned(&fx("steam_owned.json")).unwrap();
        assert_eq!(
            g,
            vec![
                OwnedGame {
                    appid: 292030,
                    name: "The Witcher 3: Wild Hunt".into()
                },
                OwnedGame {
                    appid: 620,
                    name: "Portal 2".into()
                }
            ]
        );
    }
    #[test]
    fn wishlist() {
        assert_eq!(
            parse_wishlist(&fx("steam_wishlist.json")).unwrap(),
            vec![
                WishlistEntry {
                    appid: 1091500,
                    priority: 1,
                    date_added: 1_700_000_000
                },
                WishlistEntry {
                    appid: 413150,
                    priority: 2,
                    date_added: 1_700_000_001
                },
            ]
        );
    }
    #[test]
    fn wishlist_odd_priority_or_date_never_fails_the_list() {
        let odd = r#"{"response":{"items":[{"appid":1,"priority":-1,"date_added":1.5},{"appid":2,"priority":"x","date_added":null},{"appid":3,"priority":7}]}}"#;
        let e = parse_wishlist(odd).unwrap();
        assert_eq!(e.len(), 3);
        assert_eq!((e[0].priority, e[0].date_added), (0, 0));
        assert_eq!((e[1].priority, e[1].date_added), (0, 0));
        assert_eq!(e[2].priority, 7);
    }
    #[test]
    fn wishlist_without_priority_or_date_reads_zero() {
        let old =
            r#"{"response":{"items":[{"appid":5},{"appid":6,"priority":0,"date_added":-3}]}}"#;
        let e = parse_wishlist(old).unwrap();
        assert_eq!(
            e[0],
            WishlistEntry {
                appid: 5,
                priority: 0,
                date_added: 0
            }
        );
        assert_eq!(
            e[1],
            WishlistEntry {
                appid: 6,
                priority: 0,
                date_added: 0
            }
        );
    }
    #[tokio::test]
    async fn old_cached_wishlist_still_answers_without_network() {
        let db = Db::open_in_memory().unwrap();
        db.cache_put(
            "wishlist:1",
            r#"{"response":{"items":[{"appid":7},{"appid":8}]}}"#,
        )
        .unwrap();
        let s = Steam::new();
        let e = s.wishlist_entries(&db, "1", false).await.unwrap();
        assert_eq!(e.iter().map(|x| x.appid).collect::<Vec<_>>(), vec![7, 8]);
        assert_eq!((e[0].priority, e[0].date_added), (0, 0));
    }
    #[test]
    fn game_details() {
        let d = parse_appdetails(&fx("steam_appdetails_game.json"), 292030)
            .unwrap()
            .unwrap();
        assert_eq!(d.dlc, vec![355880, 378648]);
        assert_eq!(d.kind, "game");
        assert_eq!(
            d.price.unwrap(),
            Price {
                currency: "BRL".into(),
                initial: 12999,
                final_: 2599,
                discount_percent: 80
            }
        );
    }
    #[test]
    fn dlc_details_no_dlc_field() {
        let d = parse_appdetails(&fx("steam_appdetails_dlc.json"), 378648)
            .unwrap()
            .unwrap();
        assert!(d.dlc.is_empty());
        assert_eq!(d.kind, "dlc");
        assert_eq!(d.parent, Some(292030));
    }
    #[test]
    fn failed_details_is_none() {
        assert!(
            parse_appdetails(&fx("steam_appdetails_fail.json"), 999999)
                .unwrap()
                .is_none()
        );
    }
    const ITEMS: &str = r#"{"response":{"store_items":[
        {"appid":620,"success":1,"name":"Portal 2","type":0,"best_purchase_option":{"final_price_in_cents":"679","original_price_in_cents":"3399","discount_pct":80}},
        {"appid":378648,"success":1,"name":"Blood and Wine","type":4,"related_items":{"parent_appid":292030}},
        {"appid":652960,"success":1,"name":"Deluxe Upgrade","type":4,"best_purchase_option":{"bundleid":4418,"purchase_option_name":"Deluxe Edition","final_price_in_cents":"6530","price_before_bundle_discount":"7098"}},
        {"appid":2956320,"success":1,"name":"Toolkit","type":4,"is_free":true},
        {"appid":1229370,"success":1,"name":"Soundtrack","type":11},
        {"appid":1697640,"success":1,"name":"Standard Edition","type":14},
        {"appid":999998,"success":1,"name":"Mystery","type":99},
        {"appid":999999,"success":2}
    ]}}"#;
    const PRICES: &str = r#"{"620":{"success":true,"data":{"price_overview":{"currency":"BRL","initial":3399,"final":679,"discount_percent":80}}},"378648":{"success":true,"data":[]},"652960":{"success":true,"data":[]}}"#;

    #[test]
    fn store_items_parse_kinds_free_and_skip_failures() {
        let items = parse_store_items(ITEMS).unwrap();
        let kinds: Vec<(u32, &str)> = items.iter().map(|i| (i.appid, i.kind.as_str())).collect();
        assert_eq!(
            kinds,
            vec![
                (620, "game"),
                (378648, "dlc"),
                (652960, "dlc"),
                (2956320, "dlc"),
                (1229370, "music"),
                (1697640, "edition"),
                (999998, "other")
            ]
        );
        assert!(items[3].is_free);
        assert!(!items[0].is_free);
        assert_eq!(items[1].parent, Some(292030));
        assert_eq!(items[0].parent, None);
    }

    #[test]
    fn descriptions_strip_bbcode_and_skip_failures() {
        let d = parse_descriptions(r#"{"response":{"store_items":[
            {"appid":10,"success":1,"full_description_bbcode":"[h2]Includes[/h2][list][*]Overrun[/list]"},
            {"appid":11,"success":1},
            {"appid":12,"success":2}
        ]}}"#)
        .unwrap();
        assert_eq!(d.len(), 2);
        assert!(d[&10].contains("Overrun") && !d[&10].contains('['));
        assert_eq!(d[&11], "");
    }

    #[test]
    fn old_cache_entries_without_parent_still_load() {
        let old = r#"{"appid":1,"name":"X","kind":"dlc","isFree":false,"dlc":[],"price":null,"headerImage":null}"#;
        let d: AppDetails = serde_json::from_str(old).unwrap();
        assert_eq!(d.parent, None);
    }

    #[test]
    fn prices_skip_apps_without_price() {
        let p = parse_prices(PRICES).unwrap();
        assert_eq!(p.len(), 1);
        assert_eq!(p[&620].final_, 679);
        assert_eq!(p[&620].currency, "BRL");
    }

    #[test]
    fn merge_uses_price_overview_only_never_a_bundle_price() {
        let out = merge_items(
            parse_store_items(ITEMS).unwrap(),
            &parse_prices(PRICES).unwrap(),
        );
        let by: HashMap<u32, &AppDetails> = out.iter().map(|d| (d.appid, d)).collect();
        assert_eq!(by[&620].price.as_ref().unwrap().final_, 679);
        assert_eq!(by[&620].name, "Portal 2");
        assert!(by[&378648].price.is_none());
        // 652960's best purchase option is a bundle (R$65,30): not the DLC's price.
        assert!(by[&652960].price.is_none());
    }

    #[test]
    fn items_without_price_overview_stay_unpriced() {
        let out = merge_items(parse_store_items(ITEMS).unwrap(), &HashMap::new());
        assert!(out.iter().all(|d| d.price.is_none()));
    }

    #[test]
    fn details_round_trip_through_cache_json() {
        let d = merge_items(
            parse_store_items(ITEMS).unwrap(),
            &parse_prices(PRICES).unwrap(),
        )
        .remove(0);
        let back: AppDetails = serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
        assert_eq!(back, d);
    }

    #[tokio::test]
    async fn items_details_reads_cache_and_not_listed_marks_without_network() {
        let db = Db::open_in_memory().unwrap();
        let d = merge_items(
            parse_store_items(ITEMS).unwrap(),
            &parse_prices(PRICES).unwrap(),
        )
        .remove(0);
        db.cache_put("item:620:br:brazilian", &serde_json::to_string(&d).unwrap())
            .unwrap();
        db.cache_put("price:620:br", &serde_json::to_string(&d.price).unwrap())
            .unwrap();
        db.cache_put("item:999999:br:brazilian", NOT_LISTED)
            .unwrap();
        let mut seen = Vec::new();
        let out = Steam::new()
            .items_details(&db, &[620, 999999, 620], "br", "brazilian", 3600, |a, b| {
                seen.push((a, b))
            })
            .await
            .unwrap();
        assert_eq!(out.items.len(), 1);
        assert_eq!(out.items[&620], d);
        assert!(out.failed.is_empty());
        // Cached and not-listed ids are both settled: progress is complete with no batch.
        assert_eq!(seen, vec![(2, 2)]);
    }

    #[tokio::test]
    async fn items_details_takes_the_price_from_its_own_cache_and_skips_free_items() {
        let db = Db::open_in_memory().unwrap();
        let mut d = merge_items(
            parse_store_items(ITEMS).unwrap(),
            &parse_prices(PRICES).unwrap(),
        )
        .remove(0);
        // Name/type cached with an old price; the price cache has today's price.
        db.cache_put("item:620:br:brazilian", &serde_json::to_string(&d).unwrap())
            .unwrap();
        let today = Price {
            currency: "BRL".into(),
            initial: 3399,
            final_: 3399,
            discount_percent: 0,
        };
        db.cache_put("price:620:br", &serde_json::to_string(&today).unwrap())
            .unwrap();
        let mut free = d.clone();
        free.appid = 621;
        free.is_free = true;
        free.price = None;
        db.cache_put(
            "item:621:br:brazilian",
            &serde_json::to_string(&free).unwrap(),
        )
        .unwrap();
        // An item whose price is cached as "none" (bundle-only).
        let mut none = d.clone();
        none.appid = 622;
        // Fetched after release data existed (otherwise an unpriced entry is fetched again).
        none.release = Some(ReleaseInfo::default());
        db.cache_put(
            "item:622:br:brazilian",
            &serde_json::to_string(&none).unwrap(),
        )
        .unwrap();
        db.cache_put("price:622:br", NO_PRICE).unwrap();
        let out = Steam::new()
            .items_details(&db, &[620, 621, 622], "br", "brazilian", 3600, |_, _| {})
            .await
            .unwrap();
        d.price = Some(today);
        assert_eq!(out.items[&620], d);
        assert_eq!(out.items[&621], free);
        assert_eq!(out.items[&622].price, None);
    }

    #[test]
    fn fresh_asks_for_no_cached_age() {
        assert_eq!(owned_age(true), 0);
        assert_eq!(owned_age(false), DAY_SECS);
        assert_eq!(wishlist_age(true), 0);
        assert_eq!(wishlist_age(false), 3600);
    }

    #[test]
    fn age_zero_ignores_a_cached_value() {
        let db = Db::open_in_memory().unwrap();
        db.cache_put("k", "v").unwrap();
        assert_eq!(
            cache_get_unless(&db, "k", 3600).unwrap().as_deref(),
            Some("v")
        );
        assert_eq!(cache_get_unless(&db, "k", 0).unwrap(), None);
    }

    #[tokio::test]
    async fn cached_owned_and_wishlist_answer_without_network() {
        let db = Db::open_in_memory().unwrap();
        db.cache_put("owned:1", r#"{"response":{"games":[]}}"#)
            .unwrap();
        db.cache_put("wishlist:1", r#"{"response":{}}"#).unwrap();
        let s = Steam::new();
        // Cached: answered without network.
        assert!(s.wishlist_entries(&db, "1", false).await.is_ok());
        assert!(s.owned_games(&db, "k", "1", false).await.is_ok());
    }

    #[test]
    fn game_ttl_spreads_between_30_and_59_days() {
        assert_eq!(game_ttl(30), META_TTL);
        assert_eq!(game_ttl(31), META_TTL + DAY_SECS);
        assert_eq!(game_ttl(59), META_TTL + 29 * DAY_SECS);
    }

    #[test]
    fn dlc_index_parses_lists_and_empty_games() {
        let m = parse_dlc_index(
            r#"{"response":{"dlc_lists":[{"parent_appid":298110,"dlc_appids":[324344,324342]},{"parent_appid":620}]}}"#,
        )
        .unwrap();
        assert_eq!(m[&298110], vec![324344, 324342]);
        assert!(m[&620].is_empty());
        assert!(parse_dlc_index(r#"{"response":{}}"#).unwrap().is_empty());
    }

    #[test]
    fn compact_cache_shrinks_old_entries_once_and_keeps_their_age() {
        let db = Db::open_in_memory().unwrap();
        let old = fx("steam_appdetails_game.json");
        db.cache_put("appdetails:292030:br:brazilian", &old)
            .unwrap();
        db.cache_put(
            "appdetails:999999:br:brazilian",
            &fx("steam_appdetails_fail.json"),
        )
        .unwrap();
        db.cache_put("appdetails:1:br:brazilian", NOT_LISTED)
            .unwrap();
        db.lock_conn()
            .execute("UPDATE cache SET stored_at = stored_at - 1000", [])
            .unwrap();
        compact_cache(&db).unwrap();
        let (v, age) = db
            .cache_get_aged("appdetails:292030:br:brazilian")
            .unwrap()
            .unwrap();
        let d: AppDetails = serde_json::from_str(&v).unwrap();
        assert_eq!(d.dlc, vec![355880, 378648]);
        assert_eq!(d.price, None);
        // The fixture is a trimmed response; real ones (~6 KB) shrink far more.
        assert!(v.len() < old.len(), "{} vs {}", v.len(), old.len());
        assert!(age >= 1000);
        // An old "not listed" answer is dropped so the next scan tries the US store.
        assert_eq!(
            db.cache_get_aged("appdetails:999999:br:brazilian").unwrap(),
            None
        );
        // Already-compact values are left alone.
        assert!(
            db.cache_get_aged("appdetails:1:br:brazilian")
                .unwrap()
                .is_some()
        );
        assert_eq!(
            db.get_setting("cache_format").unwrap().as_deref(),
            Some("2")
        );
        // Second run is a no-op even if an old-format value shows up again.
        db.cache_put("appdetails:292030:br:brazilian", &old)
            .unwrap();
        compact_cache(&db).unwrap();
        assert_eq!(
            db.cache_get("appdetails:292030:br:brazilian", 60)
                .unwrap()
                .as_deref(),
            Some(old.as_str())
        );
    }

    #[tokio::test]
    async fn game_dlcs_uses_the_cache_unless_the_index_has_a_new_dlc() {
        let db = Db::open_in_memory().unwrap();
        let mut d = parse_appdetails(&fx("steam_appdetails_game.json"), 292030)
            .unwrap()
            .unwrap();
        d.price = None;
        db.cache_put(
            "appdetails:292030:br:brazilian",
            &serde_json::to_string(&d).unwrap(),
        )
        .unwrap();
        db.cache_put("appdetails:7:br:brazilian", NOT_LISTED)
            .unwrap();
        let s = Steam::new();
        // Index ids already in the list: answered from cache, no network.
        assert_eq!(
            s.game_dlcs(&db, 292030, "br", "brazilian", &[378648])
                .await
                .unwrap(),
            Some(vec![355880, 378648])
        );
        assert_eq!(
            s.game_dlcs(&db, 7, "br", "brazilian", &[]).await.unwrap(),
            None
        );
    }

    #[test]
    fn cached_price_reads_none_and_json() {
        assert_eq!(cached_price(NO_PRICE), None);
        assert_eq!(cached_price("garbage"), None);
        let p = Price {
            currency: "BRL".into(),
            initial: 1,
            final_: 1,
            discount_percent: 0,
        };
        assert_eq!(cached_price(&serde_json::to_string(&p).unwrap()), Some(p));
    }

    #[tokio::test]
    async fn items_details_with_no_ids_reports_no_progress() {
        let db = Db::open_in_memory().unwrap();
        let mut calls = 0;
        let out = Steam::new()
            .items_details(&db, &[], "br", "brazilian", 3600, |_, _| calls += 1)
            .await
            .unwrap();
        assert!(out.items.is_empty());
        assert_eq!(calls, 0);
    }

    /// Live check against the real Store (public app ids only). Run with `cargo test -- --ignored`.
    #[tokio::test]
    #[ignore]
    async fn live_batch_matches_store() {
        let db = Db::open_in_memory().unwrap();
        // Portal 2 (game, priced), Blood and Wine (DLC, no standalone price in BR),
        // a bundle-only Deluxe Upgrade, a soundtrack, and an id that does not exist.
        let ids = [620, 378648, 652960, 1229370, 4_000_000_000];
        let out = Steam::new()
            .items_details(&db, &ids, "br", "brazilian", 3600, |_, _| {})
            .await
            .unwrap();
        let out = out.items;
        assert_eq!(out[&620].kind, "game");
        assert_eq!(out[&620].price.as_ref().unwrap().currency, "BRL");
        assert_eq!(out[&378648].kind, "dlc");
        assert!(out[&652960].price.is_none());
        assert_eq!(out[&1229370].kind, "music");
        assert!(!out.contains_key(&4_000_000_000));
        assert_eq!(
            db.cache_get("item:4000000000:br:brazilian", 3600)
                .unwrap()
                .as_deref(),
            Some(NOT_LISTED)
        );
    }

    #[test]
    fn app_bundles_list_bundle_options_only_and_accept_string_numbers() {
        let json = r#"{"response":{"store_items":[
          {"appid":10,"purchase_options":[{"packageid":5,"final_price_in_cents":"100"},
            {"bundleid":22085,"final_price_in_cents":"4200"},{"bundleid":"7"},{"bundleid":22085}]},
          {"appid":11,"purchase_options":[{"packageid":6}]},
          {"id":12,"success":2}]}}"#;
        let m = parse_app_bundles(json).unwrap();
        assert_eq!(m[&10], vec![7, 22085]);
        assert!(m[&11].is_empty());
        assert!(!m.contains_key(&12));
    }

    #[test]
    fn bundles_parse_price_discount_and_set_flag() {
        let json = r#"{"response":{"store_items":[
          {"id":22085,"success":1,"name":"Ultimate Bundle","included_appids":[236850,"241369"],
           "best_purchase_option":{"bundleid":22085,"final_price_in_cents":"42142",
             "bundle_discount_pct":40,"must_purchase_as_set":true}},
          {"id":3,"success":1,"name":"No price"},
          {"id":4,"success":2}]}}"#;
        let b = parse_bundles(json).unwrap();
        assert_eq!(b.len(), 1);
        assert_eq!(
            b[0],
            SteamBundle {
                bundleid: 22085,
                name: "Ultimate Bundle".into(),
                included_appids: vec![236850, 241369],
                final_price: 42142,
                bundle_discount_pct: 40,
                must_purchase_as_set: true,
            }
        );
    }

    #[tokio::test]
    async fn bundle_lookups_read_the_cache_without_network() {
        let db = Db::open_in_memory().unwrap();
        db.cache_put("bundles:10:br", "[22085]").unwrap();
        let b = SteamBundle {
            bundleid: 22085,
            name: "B".into(),
            included_appids: vec![10, 11],
            final_price: 500,
            bundle_discount_pct: 20,
            must_purchase_as_set: false,
        };
        db.cache_put("bundle:22085:br", &serde_json::to_string(&b).unwrap())
            .unwrap();
        db.cache_put("bundle:9:br", NOT_LISTED).unwrap();
        let ids = Steam::new()
            .bundle_ids_for(&db, &[10, 10], "BR", |_, _| {})
            .await
            .unwrap();
        assert_eq!(ids[&10], vec![22085]);
        let d = Steam::new()
            .bundle_details(&db, &[22085, 9], "br", |_, _| {})
            .await
            .unwrap();
        assert_eq!(d.len(), 1);
        assert_eq!(d[&22085], b);
    }

    // ---- item 85: 429 / Retry-After pause ----

    /// A local server answering every request with `reply`; also counts the requests it got.
    async fn mock(reply: &'static str) -> (String, std::sync::Arc<std::sync::atomic::AtomicU32>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let hits = std::sync::Arc::new(AtomicU32::new(0));
        let h = hits.clone();
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/api", l.local_addr().unwrap());
        tokio::spawn(async move {
            while let Ok((mut c, _)) = l.accept().await {
                h.fetch_add(1, Ordering::Relaxed);
                let mut buf = vec![0u8; 8192];
                let _ = c.read(&mut buf).await;
                let _ = c.write_all(reply.as_bytes()).await;
                let _ = c.shutdown().await;
            }
        });
        (url, hits)
    }

    async fn limited_until(reply: &'static str) -> (i64, i64) {
        let (url, _) = mock(reply).await;
        let s = Steam::new();
        let before = pause::now_secs();
        match s.get_query(&url, &[]).await {
            Err(AppError::SteamRateLimited { until }) => {
                (until - before, s.paused_until().unwrap() - before)
            }
            other => panic!("expected a rate limit, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn a_429_with_seconds_pauses_for_that_long() {
        let (d, active) = limited_until(
            "HTTP/1.1 429 Too Many Requests\r\nRetry-After: 120\r\nContent-Length: 0\r\n\r\n",
        )
        .await;
        assert!((120..=121).contains(&d) && (120..=121).contains(&active));
    }

    #[tokio::test]
    async fn a_429_with_an_http_date_pauses_until_that_time() {
        // A date 300 s ahead, built from the clock.
        let t = pause::now_secs() + 300;
        let (days, rem) = (t.div_euclid(86_400), t.rem_euclid(86_400));
        // Civil date from days (inverse of days_from_civil).
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        let y = yoe + era * 400 + i64::from(m <= 2);
        let mon = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ][(m - 1) as usize];
        let reply: &'static str = Box::leak(
            format!(
                "HTTP/1.1 429 Too Many Requests\r\nRetry-After: Mon, {d:02} {mon} {y} {:02}:{:02}:{:02} GMT\r\nContent-Length: 0\r\n\r\n",
                rem / 3600, rem % 3600 / 60, rem % 60
            )
            .into_boxed_str(),
        );
        let (secs, _) = limited_until(reply).await;
        assert!((298..=301).contains(&secs), "{secs}");
    }

    #[tokio::test]
    async fn a_429_without_retry_after_pauses_a_minute_and_a_huge_one_is_capped() {
        let (d, _) =
            limited_until("HTTP/1.1 429 Too Many Requests\r\nContent-Length: 0\r\n\r\n").await;
        assert!((60..=61).contains(&d));
        let (d, _) = limited_until(
            "HTTP/1.1 429 Too Many Requests\r\nRetry-After: 86400\r\nContent-Length: 0\r\n\r\n",
        )
        .await;
        assert!((900..=901).contains(&d));
    }

    #[tokio::test]
    async fn the_pause_blocks_the_next_call_without_touching_the_network() {
        let (url, hits) =
            mock("HTTP/1.1 429 Too Many Requests\r\nRetry-After: 120\r\nContent-Length: 0\r\n\r\n")
                .await;
        let s = Steam::new();
        assert!(s.get_query(&url, &[]).await.is_err());
        assert_eq!(hits.load(Ordering::Relaxed), 1);
        for _ in 0..3 {
            assert!(matches!(
                s.get_query(&url, &[]).await,
                Err(AppError::SteamRateLimited { .. })
            ));
            assert!(matches!(
                s.get_en(&url, &[]).await,
                Err(AppError::SteamRateLimited { .. })
            ));
        }
        assert!(s.test_key("k", "1").await.is_err());
        assert_eq!(hits.load(Ordering::Relaxed), 1, "no request while paused");
        // The high-level calls stop too (uncached) and answer with the typed error.
        let db = Db::open_in_memory().unwrap();
        let e = s.wishlist_entries(&db, "7", true).await.unwrap_err();
        assert!(matches!(e, AppError::SteamRateLimited { .. }));
        assert!(s.ensure_not_paused().is_err());
    }

    #[tokio::test]
    async fn an_expired_pause_lets_calls_through_again() {
        let (url, hits) = mock("HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok").await;
        let s = Steam::new();
        s.pause().start(Some("60"), pause::now_secs() - 3600);
        assert_eq!(s.paused_until(), None);
        assert_eq!(s.get_query(&url, &[]).await.unwrap(), "ok");
        assert_eq!(hits.load(Ordering::Relaxed), 1);
    }

    #[tokio::test]
    async fn a_plain_403_is_not_a_rate_limit_but_one_with_retry_after_is() {
        let (url, _) = mock("HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n").await;
        let s = Steam::new();
        assert!(matches!(
            s.get_query(&url, &[]).await,
            Err(AppError::Coded { .. })
        ));
        assert_eq!(s.paused_until(), None);
        let (url, _) =
            mock("HTTP/1.1 403 Forbidden\r\nRetry-After: 30\r\nContent-Length: 0\r\n\r\n").await;
        assert!(matches!(
            s.get_query(&url, &[]).await,
            Err(AppError::SteamRateLimited { .. })
        ));
        // A keyed 403 is a refused key, whatever the headers say.
        let s = Steam::new();
        assert!(matches!(
            s.get_query(&url, &[("key", "x".into())]).await,
            Err(AppError::Coded { .. })
        ));
        assert_eq!(s.paused_until(), None);
    }

    #[tokio::test]
    async fn a_paused_batch_fails_at_once_and_keeps_cached_prices() {
        let db = Db::open_in_memory().unwrap();
        let s = Steam::new();
        s.pause().start(Some("300"), pause::now_secs());
        let t = std::time::Instant::now();
        let out = s
            .items_details(&db, &[10, 11, 12], "br", "english", 0, |_, _| {})
            .await
            .unwrap();
        assert_eq!(out.failed.len(), 3);
        assert!(
            t.elapsed() < Duration::from_secs(3),
            "no 5 s retry wait while paused"
        );
    }

    #[test]
    fn the_typed_error_carries_the_resume_time_to_the_ui() {
        let i = AppError::SteamRateLimited { until: 1234 }.info();
        assert_eq!(i.code, "steamRateLimited");
        assert_eq!(i.params.until, Some(1234));
        assert_eq!(i.params.source.as_deref(), Some("steam"));
        let json = serde_json::to_value(AppError::SteamRateLimited { until: 1234 }).unwrap();
        assert_eq!(json["params"]["until"], 1234);
    }

    #[tokio::test]
    async fn store_wait_keeps_the_gap_after_a_pause_ends_and_skips_it_during_one() {
        let s = Steam::new();
        // A 1 s pause that has run out: calls are spaced again.
        s.pause().start(Some("1"), pause::now_secs() - 3600);
        assert_eq!(s.paused_until(), None);
        s.store_wait().await;
        let t = std::time::Instant::now();
        s.store_wait().await;
        assert!(
            t.elapsed() >= Duration::from_millis(1450),
            "gap between store calls: {:?}",
            t.elapsed()
        );
        // During a pause the wait is skipped (the call fails at once without the network).
        s.pause().start(Some("300"), pause::now_secs());
        let t = std::time::Instant::now();
        s.store_wait().await;
        s.store_wait().await;
        assert!(t.elapsed() < Duration::from_millis(500));
    }

    #[tokio::test]
    async fn a_stale_wishlist_is_used_while_paused() {
        let db = Db::open_in_memory().unwrap();
        let s = Steam::new();
        let body = r#"{"response":{"items":[{"appid":10,"priority":1,"date_added":5}]}}"#;
        db.cache_put("wishlist:7", body).unwrap();
        db.lock_conn()
            .execute("UPDATE cache SET stored_at = stored_at - 10000000", [])
            .unwrap();
        s.pause().start(Some("300"), pause::now_secs());
        let w = s.wishlist_entries(&db, "7", false).await.unwrap();
        assert_eq!(w.len(), 1);
        // No cache at all: the typed error.
        let e = s.wishlist_entries(&db, "8", false).await.unwrap_err();
        assert!(matches!(e, AppError::SteamRateLimited { .. }));
    }

    #[test]
    fn store_gap_floor_is_kept() {
        assert!(crate::ratelimit::STEAM_STORE_GAP >= Duration::from_millis(1500));
    }

    #[test]
    fn empty_wishlist_has_no_items_field() {
        assert!(parse_wishlist(r#"{"response":{}}"#).unwrap().is_empty());
    }
}
