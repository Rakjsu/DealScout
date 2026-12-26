use crate::{
    buying,
    db::Db,
    error::{AppError, AppResult, Code, ErrorInfo, Source},
    owned_marks, ownership, recheck, scan, secrets,
    sources::{
        augmented::{self, Augmented},
        ggdeals::{GgDeals, GgPrices},
        itad::{Itad, ItadPrices},
        steam::{AppDetails, Steam},
    },
    watch, wishbundle,
};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use tauri::{Emitter, State};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    steam_id: Option<String>,
    region: Option<String>,
    has_steam_key: bool,
    has_ggdeals_key: bool,
    has_itad_key: bool,
    // Augmented Steam (temporary, remove when the ITAD key exists — item 66)
    augmented_steam: bool,
}

#[tauri::command]
pub fn get_settings(db: State<'_, Db>) -> AppResult<Settings> {
    Ok(Settings {
        steam_id: db.get_setting("steam_id")?,
        region: db.get_setting("region")?,
        has_steam_key: secrets::get(secrets::STEAM_KEY)?.is_some(),
        has_ggdeals_key: secrets::get(secrets::GGDEALS_KEY)?.is_some(),
        has_itad_key: secrets::get(secrets::ITAD_KEY)?.is_some(),
        augmented_steam: augmented::enabled(&db),
    })
}

// Augmented Steam (temporary, remove when the ITAD key exists — item 66)
/// Turns the unofficial Augmented Steam price source on or off (off by default).
#[tauri::command]
pub fn set_augmented_steam(db: State<'_, Db>, enabled: bool) -> AppResult<()> {
    db.set_setting(augmented::SETTING, if enabled { "1" } else { "0" })
}

// Augmented Steam (temporary, remove when the ITAD key exists — item 66)
/// Whether Compare and the lows use Augmented Steam: turned on, and no ITAD key (the official
/// IsThereAnyDeal source wins when there is one).
pub(crate) fn augmented_active(db: &Db, itad_key: &Option<String>) -> bool {
    itad_key.is_none() && augmented::enabled(db)
}

#[tauri::command]
pub fn save_settings(
    db: State<'_, Db>,
    state: State<'_, scan::ScanState>,
    steam_id: String,
    region: String,
) -> AppResult<()> {
    let id = valid_steam_id(&steam_id)?;
    let region = valid_region(&region)?;
    let changed = db.get_setting("steam_id")?.as_deref() != Some(id.as_str())
        || db.get_setting("region")?.as_deref() != Some(region.as_str());
    db.set_setting("steam_id", &id)?;
    db.set_setting("region", &region)?;
    if changed {
        // Another account or region: the saved lists (and the DLCs the price check follows)
        // belong to the old one and must not be shown as current.
        for key in [LAST_WISHLIST_KEY, scan::LAST_SCAN_KEY, watch::DLC_KEY] {
            db.cache_delete(key)?;
        }
        wishbundle::clear(&db)?;
        watch::clear_bundle_state(&db)?;
        state.clear_last();
    }
    Ok(())
}

/// Keep in sync with REGIONS in src/lib/api.ts.
const REGIONS: [&str; 12] = [
    "br", "us", "gb", "de", "fr", "es", "pt", "ar", "mx", "ca", "au", "jp",
];

fn valid_steam_id(s: &str) -> AppResult<String> {
    let id = s.trim();
    if id.len() != 17 || !id.chars().all(|c| c.is_ascii_digit()) {
        return Err(AppError::InvalidSteamId);
    }
    Ok(id.to_string())
}

fn valid_region(s: &str) -> AppResult<String> {
    let r = s.trim().to_lowercase();
    if REGIONS.contains(&r.as_str()) {
        Ok(r)
    } else {
        Err(AppError::InvalidInput)
    }
}

/// Store API languages the UI may request.
fn valid_lang(s: &str) -> AppResult<&str> {
    match s {
        "english" | "brazilian" => Ok(s),
        _ => Err(AppError::InvalidInput),
    }
}

fn valid_key(s: &str) -> AppResult<&str> {
    let k = s.trim();
    if k.is_empty() {
        Err(AppError::InvalidInput)
    } else {
        Ok(k)
    }
}

/// Result of testing a key right after saving it. The key is kept either way (a network failure
/// must not lose it); `error` says why the test failed, never containing the key.
#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct KeyCheck {
    /// False when the key could not be tested (no SteamID yet, or no test for this service).
    tested: bool,
    error: Option<ErrorInfo>,
}

fn key_name(service: &str) -> AppResult<&'static str> {
    match service {
        "steam" => Ok(secrets::STEAM_KEY),
        "ggdeals" => Ok(secrets::GGDEALS_KEY),
        "itad" => Ok(secrets::ITAD_KEY),
        _ => Err(AppError::InvalidInput),
    }
}

/// Saves a key ("steam", "ggdeals" or "itad") in the system keychain, then tests it with one
/// real request when there is a way to (IsThereAnyDeal keys can't be had yet, so not tested).
#[tauri::command]
pub async fn save_api_key(
    db: State<'_, Db>,
    steam: State<'_, Steam>,
    gg: State<'_, GgDeals>,
    service: String,
    key: String,
) -> AppResult<KeyCheck> {
    let key = valid_key(&key)?;
    secrets::set(key_name(&service)?, key)?;
    let result = match service.as_str() {
        "steam" => match db.get_setting("steam_id")? {
            Some(id) => Some(
                steam
                    .test_key(key, &id)
                    .await
                    .map_err(|e| e.with_source(Source::Steam)),
            ),
            None => None,
        },
        "ggdeals" => Some(
            gg.test_key(key, &region(&db)?)
                .await
                .map_err(|e| e.with_source(Source::GgDeals)),
        ),
        _ => None,
    };
    Ok(KeyCheck {
        tested: result.is_some(),
        error: result.and_then(|r| r.err()).map(|e| e.info()),
    })
}

/// Removes a saved key from the system keychain.
#[tauri::command]
pub fn delete_api_key(service: String) -> AppResult<()> {
    secrets::delete(key_name(&service)?)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Comparison {
    gg: Option<GgPrices>,
    itad: Option<ItadPrices>,
    /// Unix seconds when each source's data was fetched (cache age); None when unknown.
    gg_fetched_at: Option<i64>,
    itad_fetched_at: Option<i64>,
}

/// Prices outside Steam for some apps. A source without a key is skipped (`has*Key` false); a
/// source that fails reports its error and the other one still answers.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompareResult {
    items: HashMap<u32, Comparison>,
    has_ggdeals_key: bool,
    /// True when the IsThereAnyDeal slot is filled: by the owner's key, or by Augmented Steam.
    has_itad_key: bool,
    ggdeals_error: Option<ErrorInfo>,
    /// Also carries the Augmented Steam error (its `params.source` says so).
    itad_error: Option<ErrorInfo>,
    // Augmented Steam (temporary, remove when the ITAD key exists — item 66)
    via_augmented: bool,
    /// How long (seconds) a stored answer counts as fresh; older shown prices say how old they are (item 111).
    fresh_secs: i64,
}

/// The three sources keep prices for the same time (a test keeps them equal), so one number says
/// when a shown price has aged.
const COMPARE_FRESH_SECS: i64 = crate::sources::ggdeals::PRICE_TTL;

/// Upper bound per call: a whole wishlist, not the whole DLC list (GG.deals quota).
// Keep in sync with MAX_COMPARE_IDS in src/lib/completeCost.ts.
const MAX_COMPARE: usize = 1000;

#[tauri::command]
pub async fn compare_prices(
    db: State<'_, Db>,
    gg: State<'_, GgDeals>,
    itad: State<'_, Itad>,
    aug: State<'_, Augmented>, // Augmented Steam (temporary, remove when the ITAD key exists — item 66)
    ids: Vec<u32>,
    fresh: Option<bool>,
) -> AppResult<CompareResult> {
    let fresh = fresh.unwrap_or(false);
    if ids.is_empty() || ids.len() > MAX_COMPARE {
        return Err(AppError::InvalidInput);
    }
    let cc = region(&db)?;
    let gg_key = secrets::get(secrets::GGDEALS_KEY)?;
    let itad_key = secrets::get(secrets::ITAD_KEY)?;
    let mut ggdeals_error = None;
    let mut itad_error = None;
    let gg_prices = match &gg_key {
        Some(k) => gg
            .prices(&db, k, &ids, &cc, fresh)
            .await
            .unwrap_or_else(|e| {
                log::warn!("compare: {}", e.clone().with_source(Source::GgDeals));
                ggdeals_error = Some(e.with_source(Source::GgDeals).info());
                HashMap::new()
            }),
        None => HashMap::new(),
    };
    let itad_prices = match &itad_key {
        Some(k) => itad
            .prices(&db, k, &ids, &cc, fresh)
            .await
            .unwrap_or_else(|e| {
                log::warn!("compare: {}", e.clone().with_source(Source::Itad));
                itad_error = Some(e.with_source(Source::Itad).info());
                HashMap::new()
            }),
        None => HashMap::new(),
    };
    // Augmented Steam (temporary, remove when the ITAD key exists — item 66)
    let via_augmented = augmented_active(&db, &itad_key);
    let aug_items = if via_augmented {
        let a = aug.prices(&db, &ids, &cc, fresh).await;
        if let Some(e) = &a.error {
            log::warn!("compare: {}", e.clone().with_source(Source::Augmented));
        }
        itad_error = a.error.map(|e| e.with_source(Source::Augmented).info());
        a.items
    } else {
        HashMap::new()
    };
    let items = ids
        .iter()
        .map(|id| {
            (
                *id,
                Comparison {
                    gg: gg_prices.get(id).cloned().flatten(),
                    itad: itad_prices
                        .get(id)
                        .cloned()
                        // Augmented Steam (temporary, remove when the ITAD key exists — item 66)
                        .or_else(|| aug_items.get(id).map(|a| a.to_itad())),
                    gg_fetched_at: gg_prices
                        .contains_key(id)
                        .then(|| {
                            crate::sources::ggdeals::fetched_at(&db, *id, &cc)
                                .ok()
                                .flatten()
                        })
                        .flatten(),
                    itad_fetched_at: itad_prices
                        .contains_key(id)
                        .then(|| {
                            crate::sources::itad::fetched_at(&db, *id, &cc)
                                .ok()
                                .flatten()
                        })
                        .flatten()
                        // Augmented Steam (temporary, remove when the ITAD key exists — item 66)
                        .or_else(|| {
                            aug_items
                                .contains_key(id)
                                .then(|| augmented::fetched_at(&db, *id, &cc).ok().flatten())
                                .flatten()
                        }),
                },
            )
        })
        .collect();
    Ok(CompareResult {
        items,
        has_ggdeals_key: gg_key.is_some(),
        has_itad_key: itad_key.is_some() || via_augmented,
        ggdeals_error,
        itad_error,
        via_augmented,
        fresh_secs: COMPARE_FRESH_SECS,
    })
}

/// Historical lows already known (no network): the lists mark items at or near their lowest price.
#[tauri::command]
pub fn history_lows(
    db: State<'_, Db>,
) -> AppResult<HashMap<u32, crate::sources::ggdeals::HistoryLow>> {
    let cc = region(&db)?;
    let mut lows = crate::sources::ggdeals::cached_lows(&db, &cc)?;
    // Augmented Steam (temporary, remove when the ITAD key exists — item 66): its cached lows only
    // (no network call here); the lower of the two, same currency.
    // The setting is checked first so the keyring is only read when the source is on.
    if augmented::enabled(&db) && secrets::get(secrets::ITAD_KEY)?.is_none() {
        augmented::merge_lows(&mut lows, augmented::cached_lows(&db, &cc)?);
    }
    Ok(lows)
}

#[derive(Serialize)]
pub struct HistoryPoint {
    day: i64,
    #[serde(rename = "final")]
    final_: i64,
    discount: u32,
}

#[derive(Serialize)]
pub struct PriceHistory {
    currency: String,
    points: Vec<HistoryPoint>,
}

/// What the app has stored of this item's Steam price (no network): one point per day.
#[tauri::command]
pub fn price_history(db: State<'_, Db>, appid: u32) -> AppResult<PriceHistory> {
    let (currency, points) = db.price_history(appid, now_secs())?.unwrap_or_default();
    Ok(PriceHistory {
        currency,
        points: points
            .into_iter()
            .map(|(day, final_, discount)| HistoryPoint {
                day,
                final_,
                discount,
            })
            .collect(),
    })
}

fn region(db: &Db) -> AppResult<String> {
    Ok(db.get_setting("region")?.unwrap_or_else(|| "us".into()))
}
fn steam_id(db: &Db) -> AppResult<String> {
    db.get_setting("steam_id")?.ok_or(AppError::MissingKey)
}

/// The wishlist in its own order, plus how many items could not be checked (network, rate limit).
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WishlistResult {
    pub(crate) items: Vec<AppDetails>,
    /// The user's Steam order and date added per item (item 82). Absent in lists saved before.
    #[serde(default)]
    pub(crate) entries: Vec<crate::sources::steam::WishlistEntry>,
    pub(crate) failed: u32,
    /// Unix seconds when this list was fetched.
    #[serde(default)]
    pub(crate) saved_at: i64,
}

/// The last wishlist fetched, kept on disk so the page shows it at once after a restart.
pub(crate) const LAST_WISHLIST_KEY: &str = "last:wishlist";

/// Builds the saved wishlist, the ONE place that does it (the screen's fetch and the price check
/// both use it): the items in the wishlist's own order, an id listed twice once. An item without a
/// fresh copy in `found` keeps its copy from `prev` (when given) instead of vanishing.
pub fn build_wishlist(
    entries: Vec<crate::sources::steam::WishlistEntry>,
    mut found: HashMap<u32, AppDetails>,
    failed: u32,
    prev: Option<&WishlistResult>,
    saved_at: i64,
) -> WishlistResult {
    let old: HashMap<u32, &AppDetails> = prev
        .map(|p| p.items.iter().map(|d| (d.appid, d)).collect())
        .unwrap_or_default();
    let mut seen = std::collections::HashSet::new();
    let items = entries
        .iter()
        .filter(|e| seen.insert(e.appid))
        .filter_map(|e| {
            found
                .remove(&e.appid)
                .or_else(|| old.get(&e.appid).map(|d| (*d).clone()))
        })
        .collect();
    WishlistResult {
        items,
        entries,
        failed,
        saved_at,
    }
}

/// Which account, region and language a price check started with (see `keep_wishlist_fresh`).
pub struct WishlistOwner<'a> {
    pub steam_id: &'a str,
    pub region: &'a str,
    pub lang: &'a str,
}

/// End of a price check: keeps the saved wishlist (`last:wishlist`) up to date with what the check
/// read. Nothing is saved for an empty list, or when the account, region or language changed while
/// the check ran (the list of the old account would come back). `found` holds only the wishlist
/// items with a fresh copy; only the items in `failed_ids` (their fetch failed) keep their saved
/// copy, the ones Steam stopped listing are dropped, as the screen's own fetch does. A copy saved
/// at or after `started_at` (a manual refresh during the check) is newer than what the check read,
/// so it is left alone. Returns whether it was saved.
pub fn keep_wishlist_fresh(
    db: &Db,
    owner: &WishlistOwner,
    entries: Vec<crate::sources::steam::WishlistEntry>,
    found: HashMap<u32, AppDetails>,
    failed_ids: &std::collections::HashSet<u32>,
    started_at: i64,
    saved_at: i64,
) -> bool {
    if entries.is_empty() {
        return false;
    }
    let same = matches!(
        (db.get_setting("steam_id"), region(db), watch::saved_lang(db)),
        (Ok(Some(id)), Ok(cc), Ok(l))
            if id == owner.steam_id && cc == owner.region && l == owner.lang
    );
    if !same {
        log::info!(
            "wishlist copy not refreshed: account, region or language changed during the check"
        );
        return false;
    }
    let mut prev: Option<WishlistResult> = load_last(db, LAST_WISHLIST_KEY).unwrap_or(None);
    if prev.as_ref().is_some_and(|p| p.saved_at >= started_at) {
        log::info!("wishlist copy not refreshed: a newer one was saved during the check");
        return false;
    }
    if let Some(p) = prev.as_mut() {
        p.items.retain(|d| failed_ids.contains(&d.appid));
    }
    let failed = u32::try_from(failed_ids.len()).unwrap_or(u32::MAX);
    let r = build_wishlist(entries, found, failed, prev.as_ref(), saved_at);
    save_last(db, LAST_WISHLIST_KEY, &r);
    true
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// Saves a copy for the next start; failing to save only costs that copy.
fn save_last<T: Serialize>(db: &Db, key: &str, value: &T) {
    if let Err(e) = serde_json::to_string(value)
        .map_err(AppError::from)
        .and_then(|v| db.cache_put(key, &v))
    {
        log::warn!("could not keep a copy of {key}: {e}");
    }
}

/// Reads a saved copy; one that no longer parses (older format) counts as none.
fn load_last<T: serde::de::DeserializeOwned>(db: &Db, key: &str) -> AppResult<Option<T>> {
    Ok(db
        .cache_get_aged(key)?
        .and_then(|(v, _)| serde_json::from_str(&v).ok()))
}

/// An item on sale now, from the saved wishlist or the last scan's missing DLCs.
#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BestDeal {
    #[serde(flatten)]
    item: AppDetails,
    /// The game a missing DLC belongs to; None for wishlist items.
    game_name: Option<String>,
    game_appid: Option<u32>,
    /// The scan's `includes` for this id (also for a wishlist item the scan lists too).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    includes: Vec<u32>,
    /// The scan says a pass is already covered; only a wishlist item can be (the scan's are filtered).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    covered: bool,
    /// A wishlist DLC (not in the scan) whose base game may not be in the user's games.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    needs_base: bool,
    /// The user's Steam wishlist order (1 = first); 0 = no order.
    #[serde(skip_serializing_if = "is_zero")]
    priority: u32,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// Items on sale from the saved wishlist and last scan, each with the newest price known (the
/// price check refreshes the price cache every few hours, the saved lists only when reloaded).
/// Skips passes already covered, DLCs not sold in the region and items listed twice. Also the
/// "I will buy" marks with their state, judged against the same saved lists.
fn best_deals_from(db: &Db, cc: &str) -> AppResult<BestDeals> {
    // Items marked as owned (item 120) leave both lists here; the saved copies stay whole.
    let owned = owned_marks::ids(db)?;
    let mut wishlist: Option<WishlistResult> = load_last(db, LAST_WISHLIST_KEY)?;
    if let Some(w) = wishlist.as_mut() {
        w.items.retain(|d| !owned.contains(&d.appid));
    }
    let scan = load_last::<scan::ScanResult>(db, scan::LAST_SCAN_KEY)?
        .map(|s| owned_marks::without_marked(s, &owned));
    let has_lists = wishlist.is_some() || scan.is_some();
    // What the scan knows about each id, and what the wishlist ranks, before the lists are consumed.
    let scan_info: HashMap<u32, (Vec<u32>, bool)> = scan
        .iter()
        .flat_map(|s| &s.items)
        .map(|m| (m.dlc.appid, (m.includes.clone(), !m.covered_by.is_empty())))
        .collect();
    let priorities: HashMap<u32, u32> = wishlist
        .iter()
        .flat_map(|w| &w.entries)
        .map(|e| (e.appid, e.priority))
        .collect();
    let wish_ids: Option<HashSet<u32>> = wishlist.as_ref().map(|w| {
        let mut ids: HashSet<u32> = w.items.iter().map(|d| d.appid).collect();
        ids.extend(w.entries.iter().map(|e| e.appid));
        ids
    });
    let scan_ids: Option<HashSet<u32>> = scan.as_ref().map(|_| scan_info.keys().copied().collect());
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    // Candidates for `needs_base`: wishlist DLCs the scan does not list.
    let mut base_cands: Vec<(u32, Option<u32>)> = Vec::new();
    let from_wishlist = wishlist
        .into_iter()
        .flat_map(|w| w.items)
        .map(|d| (d, None, None));
    let from_scan = scan
        .into_iter()
        .flat_map(|s| s.items)
        .filter(|m| m.covered_by.is_empty() && !m.dlc.region_locked)
        .map(|m| (m.dlc, Some(m.game_name), Some(m.game_appid)));
    for (mut item, game_name, game_appid) in from_wishlist.chain(from_scan) {
        if item.is_free || !seen.insert(item.appid) {
            continue;
        }
        if let Some((v, _)) = db.cache_get_aged(&format!("price:{}:{cc}", item.appid))? {
            item.price = crate::sources::steam::cached_price(&v);
        }
        if item.price.as_ref().is_some_and(|p| p.discount_percent > 0) {
            let (includes, covered) = scan_info.get(&item.appid).cloned().unwrap_or_default();
            if game_appid.is_none() && item.kind == "dlc" && !scan_info.contains_key(&item.appid) {
                base_cands.push((item.appid, item.parent));
            }
            out.push(BestDeal {
                priority: priorities.get(&item.appid).copied().unwrap_or(0),
                item,
                game_name,
                game_appid,
                includes,
                covered,
                needs_base: false,
            });
        }
    }
    let no_base = buying::needs_base(db, &base_cands);
    for d in &mut out {
        d.needs_base = no_base.contains(&d.item.appid);
    }
    // A failed read is an error, never an empty list: the screen saves the whole list back, so an
    // empty one here would wipe the marks at the next click.
    let marks = buying::buying_list(db)?;
    let on_sale: HashSet<u32> = out.iter().map(|d| d.item.appid).collect();
    let mut buying = buying::views(&marks, wish_ids.as_ref(), scan_ids.as_ref(), &on_sale);
    // Already owned = nothing left to buy, whichever list the mark came from.
    for b in buying.iter_mut().filter(|b| owned.contains(&b.appid)) {
        b.state = buying::BuyingState::Gone;
    }
    Ok(BestDeals {
        deals: out,
        has_lists,
        buying,
    })
}

/// `has_lists`: a wishlist or scan was saved (so no deals means nothing is on sale right now).
/// `buying`: the "I will buy" marks in saved order, each with its state.
#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BestDeals {
    deals: Vec<BestDeal>,
    has_lists: bool,
    buying: Vec<buying::BuyingView>,
}

/// The official bundles that save money on wishlist items (item 95), biggest saving first. Uses the
/// newest prices stored (like `best_deals_from`) and the same rule as the alerts. Empty without a
/// saved wishlist or bundle result.
fn wishlist_bundles_from(db: &Db, cc: &str) -> AppResult<Vec<wishbundle::BundleValue>> {
    let saved = wishbundle::load_saved(db);
    let Some(wishlist) = load_last::<WishlistResult>(db, LAST_WISHLIST_KEY)? else {
        return Ok(Vec::new());
    };
    if saved.bundles.is_empty() {
        return Ok(Vec::new());
    }
    let mut items = wishlist.items;
    for item in &mut items {
        if let Some((v, _)) = db.cache_get_aged(&format!("price:{}:{cc}", item.appid))? {
            item.price = crate::sources::steam::cached_price(&v);
        }
    }
    let map: std::collections::HashMap<u32, &AppDetails> =
        items.iter().map(|d| (d.appid, d)).collect();
    let muted: std::collections::HashSet<u32> = watch::muted_list(db)?
        .into_iter()
        .map(|m| m.appid)
        .collect();
    // An item marked as owned is not wanted either; only itself, never its DLCs.
    let owned = owned_marks::ids(db)?;
    let is_mut = |d: &AppDetails| watch::is_muted(&muted, d) || owned.contains(&d.appid);
    Ok(wishbundle::screen_values(
        &saved.bundles,
        &map,
        &is_mut,
        &wishbundle::known_owned(db),
    ))
}

#[tauri::command]
pub fn wishlist_bundles(db: State<'_, Db>) -> AppResult<Vec<wishbundle::BundleValue>> {
    wishlist_bundles_from(&db, &region(&db)?)
}

#[tauri::command]
pub fn best_deals(db: State<'_, Db>) -> AppResult<BestDeals> {
    best_deals_from(&db, &region(&db)?)
}

#[tauri::command]
pub fn last_wishlist(db: State<'_, Db>) -> AppResult<Option<WishlistResult>> {
    load_last(&db, LAST_WISHLIST_KEY)
}

#[tauri::command]
pub async fn get_wishlist(
    app: tauri::AppHandle,
    db: State<'_, Db>,
    steam: State<'_, Steam>,
    rechecks: State<'_, recheck::RecheckState>,
    lang: String,
    fresh: Option<bool>,
) -> AppResult<WishlistResult> {
    let read_at = rechecks.mark();
    let lang = valid_lang(&lang)?;
    db.set_setting(watch::LANG_SETTING, lang)?;
    let (id, cc) = (steam_id(&db)?, region(&db)?);
    // `fresh` (the "refresh now" button): ids and prices are read again, ignoring the caches.
    let fresh = fresh.unwrap_or(false);
    let mut entries = steam.wishlist_entries(&db, &id, fresh).await?;
    let ids: Vec<u32> = entries.iter().map(|e| e.appid).collect();
    let found = steam
        .items_details(
            &db,
            &ids,
            &cc,
            lang,
            if fresh { 0 } else { 24 * 3600 },
            |done, total| {
                let _ = app.emit(
                    "wishlist-progress",
                    serde_json::json!({ "done": done, "total": total }),
                );
            },
        )
        .await?;
    crate::sources::steam::record_history(&db, found.items.values());
    // DLCs "Check purchases" took out meanwhile stay out; locked until the list is saved.
    let log = rechecks.confirmed();
    let bought = recheck::confirmed_since(&log, read_at, &found.items);
    entries.retain(|e| !bought.contains(&e.appid));
    let failed = found.failed.iter().filter(|id| !bought.contains(id));
    // Keep the wishlist's own order; an id listed twice shows once.
    let r = build_wishlist(
        entries,
        found.items,
        failed.count() as u32,
        None,
        now_secs(),
    );
    save_last(&db, LAST_WISHLIST_KEY, &r);
    Ok(r)
}

#[tauri::command]
pub async fn scan_missing_dlcs(
    app: tauri::AppHandle,
    db: State<'_, Db>,
    steam: State<'_, Steam>,
    state: State<'_, scan::ScanState>,
    lang: String,
    fresh: Option<bool>,
) -> AppResult<()> {
    let fresh = fresh.unwrap_or(false);
    let lang = valid_lang(&lang)?;
    db.set_setting(watch::LANG_SETTING, lang)?;
    let guard = state.try_start().ok_or(AppError::ScanInProgress)?;
    log::info!("scan started (fresh: {fresh})");
    let mut outcome = async {
        let key = secrets::get(secrets::STEAM_KEY)?.ok_or(AppError::MissingKey)?;
        let (id, cc) = (steam_id(&db)?, region(&db)?);
        // Dropping the scan future on cancel also drops any request in flight.
        tokio::select! {
            r = scan::run(&steam, &db, &key, &id, &cc, lang, fresh, |p| {
                // Kept in state so a page that remounts mid-scan can show it at once.
                state.set_progress(p.clone());
                let _ = app.emit("scan-progress", p);
            }) => r,
            _ = state.cancelled() => Err(AppError::Cancelled),
        }
    }
    .await;
    if matches!(outcome, Err(AppError::Cancelled)) {
        log::info!("scan cancelled");
        // Keep the previous result (and the watch list): only an old error would hide it.
        if matches!(state.last(), Some(Err(_))) {
            state.clear_last();
        }
        drop(guard);
        let _ = app.emit("scan-done", ScanDone { cancelled: true });
        return Ok(());
    }
    if let Ok(r) = &mut outcome {
        // `failed` batches are not in the scan's items, so only fresh prices get here.
        crate::sources::steam::record_history(&db, r.items.iter().map(|m| &m.dlc));
        r.scanned_at = now_secs();
        log::info!(
            "scan finished: {} missing DLCs, {} bundles, {} games and {} items failed",
            r.items.len(),
            r.bundles.len(),
            r.failed_games,
            r.failed_items
        );
        save_last(&db, scan::LAST_SCAN_KEY, &*r);
    }
    // The background price check follows the DLCs still worth buying (not covered, sold here).
    if let Ok(r) = &outcome {
        let ids: Vec<u32> = r
            .items
            .iter()
            .filter(|m| m.covered_by.is_empty() && !m.dlc.region_locked)
            .map(|m| m.dlc.appid)
            .collect();
        if let Err(e) = serde_json::to_string(&ids)
            .map_err(AppError::from)
            .and_then(|v| db.cache_put(watch::DLC_KEY, &v))
        {
            log::warn!("could not save the DLC list for price checks: {e}");
        }
    }
    if let Err(e) = &outcome {
        log::warn!("scan failed: {e}");
    }
    // The outcome is delivered via state + event, so a remounted page gets it too.
    state.store(outcome);
    // Release the slot first so a page remounting on "scan-done" never sees is_scanning() == true.
    drop(guard);
    let _ = app.emit("scan-done", ScanDone { cancelled: false });
    Ok(())
}

/// Payload of "scan-done"; `cancelled` scans keep the previous result.
#[derive(Serialize, Clone)]
struct ScanDone {
    cancelled: bool,
}

/// "Check purchases" (item 121): asks Steam which DLCs of the saved lists are owned now and takes
/// them out, with no full scan.
#[tauri::command]
pub async fn recheck_owned(
    app: tauri::AppHandle,
    db: State<'_, Db>,
    scans: State<'_, scan::ScanState>,
    rechecks: State<'_, recheck::RecheckState>,
) -> AppResult<recheck::RecheckResult> {
    if scans.is_running() {
        return Err(AppError::ScanInProgress);
    }
    let _guard = rechecks.try_start().ok_or(AppError::ScanInProgress)?;
    let before = recheck::account(&db)?;
    let ids = recheck::ids_to_ask(&db, &scans)?;
    if ids.is_empty() {
        return Ok(recheck::RecheckResult::default());
    }
    let confirmed = ownership::owned_subset(&ids)
        .await
        .inspect_err(|e| log::warn!("purchase check failed: {e}"))?;
    match rechecks.apply(&db, &scans, &before, &confirmed)? {
        recheck::Applied::OtherAccount => {
            log::info!("purchase check dropped: account or region changed meanwhile");
            Ok(recheck::RecheckResult::default())
        }
        recheck::Applied::Done { changed, owned } => {
            log::info!(
                "purchase check: {} DLCs asked, {} owned",
                ids.len(),
                confirmed.len()
            );
            if changed {
                let _ = app.emit("owned-changed", ());
            }
            Ok(recheck::RecheckResult {
                asked: ids.len() as u32,
                owned,
            })
        }
    }
}

/// Stops the running scan; false when none runs.
#[tauri::command]
pub fn cancel_scan(state: State<'_, scan::ScanState>) -> bool {
    state.cancel()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchInfo {
    interval_hours: u32,
    notify: bool,
    keep_in_tray: bool,
    /// Remind when a seasonal Steam sale starts (the front decides and sends it).
    notify_sales: bool,
    /// "Cheaper outside Steam" threshold in percent (0 = off).
    cheaper_pct: u32,
    /// Ordinary sales below this percent do not notify (0 = every sale does).
    min_alert_discount: u32,
    /// Own floor for missing DLCs; null = same as the list.
    min_dlc_alert_discount: Option<u32>,
    /// The first N items of the Steam wishlist order ignore that floor (0 = off).
    top_priority_always: u32,
    running: bool,
    last: Option<watch::CheckSummary>,
    /// Unix seconds; 0 = as soon as the app has been open for a minute and a half.
    next_due: i64,
    /// Unix seconds of the last saved DLC scan; 0 = none, or not known (item 110).
    scanned_at: i64,
    /// Seconds after which a scan counts as old: the same number the bundle alerts use.
    scan_max_age: i64,
}

#[tauri::command]
pub fn get_watch(db: State<'_, Db>, w: State<'_, watch::WatchState>) -> AppResult<WatchInfo> {
    let hours = watch::interval_hours(&db)?;
    let last = watch::last_summary(&db)?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    Ok(WatchInfo {
        interval_hours: hours,
        notify: watch::notify_enabled(&db),
        keep_in_tray: watch::flag(&db, watch::TRAY_SETTING),
        notify_sales: watch::flag(&db, watch::SALES_NOTIFY_SETTING),
        cheaper_pct: watch::cheaper_pct(&db),
        min_alert_discount: watch::min_alert_discount(&db),
        min_dlc_alert_discount: watch::min_dlc_alert_discount(&db),
        top_priority_always: watch::top_priority_always(&db),
        running: w.is_running(),
        next_due: watch::next_due_with_sales(last.as_ref(), hours, &w.sale_starts(), now),
        last,
        scanned_at: watch::stored_scan_at(&db),
        scan_max_age: watch::BUNDLE_SCAN_MAX_AGE,
    })
}

#[tauri::command]
pub fn save_watch(
    db: State<'_, Db>,
    interval_hours: u32,
    notify: bool,
    keep_in_tray: bool,
    cheaper_pct: u32,
) -> AppResult<()> {
    watch::save_settings(&db, interval_hours, notify, keep_in_tray, cheaper_pct)
}

#[tauri::command]
pub fn save_alert_rules(
    db: State<'_, Db>,
    min_discount: u32,
    top_priority: u32,
    min_dlc_discount: Option<u32>,
) -> AppResult<()> {
    watch::save_alert_rules(&db, min_discount, top_priority, min_dlc_discount)
}

/// Appids set to "only the lowest price ever".
#[tauri::command]
pub fn get_only_low(db: State<'_, Db>) -> AppResult<Vec<u32>> {
    watch::only_low_list(&db)
}

/// Sets how one item alerts: "any", "onlyLow" or "muted" (muted uses the mute list).
#[tauri::command]
pub fn set_alert_mode(
    app: tauri::AppHandle,
    db: State<'_, Db>,
    appid: u32,
    name: String,
    mode: watch::AlertMode,
) -> AppResult<()> {
    watch::set_alert_mode(&db, appid, &name, mode)?;
    let _ = app.emit("muted-changed", ());
    Ok(())
}

/// The start (Unix seconds) of the confirmed seasonal sales, so the check loop can run once soon
/// after each start (item 94). Kept in memory only; the front sends it at every startup.
#[tauri::command]
pub fn set_sale_starts(w: State<'_, watch::WatchState>, starts: Vec<i64>) -> AppResult<()> {
    w.set_sale_starts(watch::sanitize_sale_starts(starts)?);
    Ok(())
}

#[tauri::command]
pub fn save_notify_sales(db: State<'_, Db>, on: bool) -> AppResult<()> {
    watch::save_sales_notify(&db, on)
}

/// Extra cost of buying outside Steam, in percent (0 = off).
#[tauri::command]
pub fn get_extra_cost(db: State<'_, Db>) -> f64 {
    watch::extra_cost_pct(&db)
}

#[tauri::command]
pub fn save_extra_cost(db: State<'_, Db>, pct: f64) -> AppResult<()> {
    watch::save_extra_cost(&db, pct)
}

#[tauri::command]
pub fn get_alert_log(db: State<'_, Db>) -> AppResult<Vec<watch::LoggedAlert>> {
    watch::alert_log(&db)
}

#[tauri::command]
pub fn clear_alert_log(app: tauri::AppHandle, db: State<'_, Db>) -> AppResult<()> {
    watch::clear_alert_log(&db)?;
    let _ = app.emit("watch-updated", ());
    Ok(())
}

/// Replaces the whole "I will buy" list (the screen keeps the list and sends it back changed).
#[tauri::command]
pub fn save_buying(db: State<'_, Db>, items: Vec<buying::Buying>) -> AppResult<()> {
    buying::save_buying(&db, items)
}

#[tauri::command]
pub fn get_owned_marks(db: State<'_, Db>) -> AppResult<Vec<owned_marks::OwnedMark>> {
    owned_marks::list(&db)
}

/// "I already have it" (item 120): marks a DLC as owned, or takes the mark back.
#[tauri::command]
pub fn set_owned_mark(
    app: tauri::AppHandle,
    db: State<'_, Db>,
    appid: u32,
    name: String,
    game: Option<String>,
    owned: bool,
) -> AppResult<Vec<owned_marks::OwnedMark>> {
    let mark = owned_marks::OwnedMark { appid, name, game };
    let list = owned_marks::set(&db, mark, owned)?;
    let _ = app.emit("owned-changed", ());
    Ok(list)
}

#[tauri::command]
pub fn get_muted(db: State<'_, Db>) -> AppResult<Vec<watch::Muted>> {
    watch::muted_list(&db)
}

#[tauri::command]
pub fn set_muted(
    app: tauri::AppHandle,
    db: State<'_, Db>,
    appid: u32,
    name: String,
    muted: bool,
) -> AppResult<Vec<watch::Muted>> {
    let list = watch::set_muted(&db, appid, &name, muted)?;
    let _ = app.emit("muted-changed", ());
    Ok(list)
}

/// Mutes or unmutes many items at once (e.g. all the DLCs of a game), in one write.
#[tauri::command]
pub fn set_muted_many(
    app: tauri::AppHandle,
    db: State<'_, Db>,
    items: Vec<watch::Muted>,
    muted: bool,
) -> AppResult<Vec<watch::Muted>> {
    let list = watch::set_muted_many(&db, &items, muted)?;
    let _ = app.emit("muted-changed", ());
    Ok(list)
}

#[tauri::command]
pub async fn check_now(
    app: tauri::AppHandle,
    fresh: Option<bool>,
) -> AppResult<watch::CheckSummary> {
    watch::run_and_emit(&app, fresh.unwrap_or(false)).await
}

/// The target of the last notification click, once: the UI asks on start in case the click came
/// before it was listening.
#[tauri::command]
pub fn take_pending_open(
    pending: State<'_, crate::notify_open::PendingOpen>,
) -> Option<crate::notify_open::OpenTarget> {
    pending.0.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// Tray menu texts come from the UI's translations (the tray is built before the UI loads).
#[tauri::command]
pub fn set_tray_labels(
    tray: State<'_, crate::TrayMenu>,
    open: String,
    offers: String,
    check: String,
    quit: String,
) -> AppResult<()> {
    let set = |item: &tauri::menu::MenuItem<tauri::Wry>, text: &str| {
        let text: String = text.trim().chars().take(60).collect();
        if text.is_empty() {
            return Err(AppError::InvalidInput);
        }
        item.set_text(text)
            .map_err(|e| AppError::coded(Code::Internal, None, e.to_string()))
    };
    set(&tray.open, &open)?;
    set(&tray.offers, &offers)?;
    set(&tray.check, &check)?;
    set(&tray.quit, &quit)
}

/// The tray icon's tooltip (live counts), built by the UI in its language. No tray: nothing to do.
#[tauri::command]
pub fn set_tray_tooltip(app: tauri::AppHandle, text: String) -> AppResult<()> {
    let text = crate::clamp_tooltip(&text);
    if text.is_empty() {
        return Err(AppError::InvalidInput);
    }
    match app.tray_by_id("main") {
        Some(tray) => tray
            .set_tooltip(Some(text))
            .map_err(|e| AppError::coded(Code::Internal, None, e.to_string())),
        None => Ok(()),
    }
}

#[tauri::command]
pub fn last_scan(
    db: State<'_, Db>,
    state: State<'_, scan::ScanState>,
) -> AppResult<Option<scan::ScanResult>> {
    shown_scan(&db, state.last())
}

/// The scan as the screens get it: this session's outcome, else the last one kept on disk, without
/// the DLCs marked as owned (item 120).
fn shown_scan(
    db: &Db,
    session: Option<AppResult<scan::ScanResult>>,
) -> AppResult<Option<scan::ScanResult>> {
    let scan = match session {
        Some(r) => Some(r?),
        None => load_last(db, scan::LAST_SCAN_KEY)?,
    };
    let Some(scan) = scan else {
        return Ok(None);
    };
    Ok(Some(owned_marks::without_marked(
        scan,
        &owned_marks::ids(db)?,
    )))
}

#[tauri::command]
pub fn scan_progress(state: State<'_, scan::ScanState>) -> Option<scan::Progress> {
    state.progress()
}

#[tauri::command]
pub fn is_scanning(state: State<'_, scan::ScanState>) -> bool {
    state.is_running()
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_three_sources_keep_prices_for_the_same_time() {
        use crate::sources::{augmented, ggdeals, itad};
        assert_eq!(ggdeals::PRICE_TTL, itad::PRICE_TTL);
        assert_eq!(ggdeals::PRICE_TTL, augmented::PRICE_TTL);
        assert_eq!(super::COMPARE_FRESH_SECS, ggdeals::PRICE_TTL);
        // The screen reads it by this name.
        let r = super::CompareResult {
            items: HashMap::new(),
            has_ggdeals_key: true,
            has_itad_key: false,
            ggdeals_error: None,
            itad_error: None,
            via_augmented: false,
            fresh_secs: super::COMPARE_FRESH_SECS,
        };
        assert_eq!(serde_json::to_value(r).unwrap()["freshSecs"], 21_600);
    }

    #[test]
    fn augmented_steam_yields_to_an_itad_key() {
        let db = Db::open_in_memory().unwrap();
        let key = Some("k".to_string());
        assert!(!augmented_active(&db, &None), "off by default");
        db.set_setting(augmented::SETTING, "1").unwrap();
        assert!(augmented_active(&db, &None));
        assert!(!augmented_active(&db, &key), "the official source wins");
        db.set_setting(augmented::SETTING, "0").unwrap();
        assert!(!augmented_active(&db, &None));
    }

    use super::*;
    #[test]
    fn validates_inputs() {
        assert!(valid_steam_id(" 12345678901234567 ").is_ok());
        assert!(matches!(
            valid_steam_id("123"),
            Err(AppError::InvalidSteamId)
        ));
        assert_eq!(valid_region(" BR ").unwrap(), "br");
        assert!(valid_region("").is_err());
        assert!(valid_region("zz").is_err());
        assert!(valid_key("  ").is_err());
        assert_eq!(valid_key(" k ").unwrap(), "k");
    }
    #[test]
    fn validates_lang() {
        assert_eq!(valid_lang("english").unwrap(), "english");
        assert_eq!(valid_lang("brazilian").unwrap(), "brazilian");
        assert!(valid_lang("").is_err());
        assert!(valid_lang("english&x=1").is_err());
    }

    #[test]
    fn best_deals_merge_lists_with_the_newest_prices() {
        use crate::sources::steam::Price;
        let db = Db::open_in_memory().unwrap();
        assert!(!best_deals_from(&db, "br").unwrap().has_lists);
        let price = |final_: i64, discount_percent: u32| Price {
            currency: "BRL".into(),
            initial: 10000,
            final_,
            discount_percent,
        };
        let item = |appid: u32, p: Option<Price>| AppDetails {
            appid,
            name: format!("Item {appid}"),
            kind: "dlc".into(),
            is_free: false,
            dlc: vec![],
            price: p,
            header_image: None,
            parent: None,
            region_locked: false,
            coming_soon: false,
            release: None,
        };
        let w = WishlistResult {
            entries: vec![],
            items: vec![
                item(1, Some(price(5000, 50))), // on sale
                item(2, Some(price(10000, 0))), // full price, but the cache says it is on sale now
                item(3, Some(price(5000, 50))), // was on sale, the cache says the sale ended
            ],
            failed: 0,
            saved_at: 0,
        };
        save_last(&db, LAST_WISHLIST_KEY, &w);
        db.cache_put(
            "price:2:br",
            &serde_json::to_string(&price(7000, 30)).unwrap(),
        )
        .unwrap();
        db.cache_put(
            "price:3:br",
            &serde_json::to_string(&price(10000, 0)).unwrap(),
        )
        .unwrap();
        let dlc = |d: AppDetails, covered: bool| scan::MissingDlc {
            game_appid: 100,
            game_name: "Game".into(),
            dlc: d,
            covered_by: if covered { vec!["x".into()] } else { vec![] },
            includes: vec![],
        };
        let mut locked = item(6, Some(price(5000, 50)));
        locked.region_locked = true;
        let s = scan::ScanResult {
            items: vec![
                dlc(item(1, Some(price(5000, 50))), false), // also on the wishlist: listed once
                dlc(item(4, Some(price(2000, 80))), false),
                dlc(item(5, Some(price(2000, 80))), true), // covered pass
                dlc(locked, false),
            ],
            ..Default::default()
        };
        save_last(&db, scan::LAST_SCAN_KEY, &s);
        let r = best_deals_from(&db, "br").unwrap();
        assert!(r.has_lists);
        let got: Vec<(u32, Option<u32>, u32)> = r
            .deals
            .iter()
            .map(|d| {
                (
                    d.item.appid,
                    d.game_appid,
                    d.item.price.as_ref().unwrap().discount_percent,
                )
            })
            .collect();
        assert_eq!(got, vec![(1, None, 50), (2, None, 30), (4, Some(100), 80)]);
    }

    /// A wishlist + scan fixture for the "I will buy" tests (fake ids only).
    fn buying_fixture(db: &Db) {
        use crate::sources::steam::{Price, WishlistEntry};
        let item = |appid: u32, kind: &str, parent: Option<u32>| AppDetails {
            appid,
            name: format!("Item {appid}"),
            kind: kind.into(),
            is_free: false,
            dlc: vec![],
            price: Some(Price {
                currency: "BRL".into(),
                initial: 10000,
                final_: 5000,
                discount_percent: 50,
            }),
            header_image: None,
            parent,
            region_locked: false,
            coming_soon: false,
            release: None,
        };
        let entry = |appid: u32, priority: u32| WishlistEntry {
            appid,
            priority,
            date_added: 0,
        };
        let w = WishlistResult {
            items: vec![
                item(1, "game", None),
                item(2, "dlc", Some(100)), // base owned
                item(3, "dlc", Some(200)), // base not owned
                item(4, "dlc", None),      // parent only in a saved meta
                item(5, "dlc", None),      // parent unknown
                item(6, "music", None),    // soundtrack never needs the game
                item(7, "dlc", Some(300)), // also in the scan: the scan decides
            ],
            entries: vec![entry(1, 2), entry(2, 0), entry(7, 1)],
            failed: 0,
            saved_at: 0,
        };
        save_last(db, LAST_WISHLIST_KEY, &w);
        let dlc = |appid: u32, includes: Vec<u32>, covered: bool| scan::MissingDlc {
            game_appid: 300,
            game_name: "Game".into(),
            dlc: item(appid, "dlc", Some(300)),
            covered_by: if covered { vec!["x".into()] } else { vec![] },
            includes,
        };
        let s = scan::ScanResult {
            items: vec![
                dlc(7, vec![8, 9], true), // wishlisted pass the scan calls covered
                dlc(8, vec![], false),
                dlc(10, vec![], false),
            ],
            ..Default::default()
        };
        save_last(db, scan::LAST_SCAN_KEY, &s);
        db.set_setting("steam_id", "1").unwrap();
        db.cache_put(
            "owned:1",
            r#"{"response":{"games":[{"appid":100,"name":"A"},{"appid":400,"name":"B"}]}}"#,
        )
        .unwrap();
        db.cache_put(
            "item:4:br:english",
            &serde_json::to_string(&item(4, "dlc", Some(400))).unwrap(),
        )
        .unwrap();
    }

    #[test]
    fn best_deals_carry_includes_covered_priority_and_need_base() {
        let db = Db::open_in_memory().unwrap();
        buying_fixture(&db);
        let r = best_deals_from(&db, "br").unwrap();
        let by = |id: u32| r.deals.iter().find(|d| d.item.appid == id).unwrap();
        // The wishlist item gets the scan's includes and covered flag.
        assert_eq!(by(7).includes, vec![8, 9]);
        assert!(by(7).covered);
        assert!(by(8).includes.is_empty() && !by(8).covered);
        assert_eq!(by(1).priority, 2);
        assert_eq!(by(7).priority, 1);
        assert_eq!(by(2).priority, 0);
        assert_eq!(by(10).priority, 0);
        let need: Vec<u32> = r
            .deals
            .iter()
            .filter(|d| d.needs_base)
            .map(|d| d.item.appid)
            .collect();
        // 3 (base not owned) and 5 (unknown); 4 has it through a saved meta, 7 is in the scan.
        assert_eq!(need, vec![3, 5]);
    }

    #[test]
    fn best_deals_json_omits_empty_extras_and_shows_the_rest() {
        let db = Db::open_in_memory().unwrap();
        buying_fixture(&db);
        let v = serde_json::to_value(best_deals_from(&db, "br").unwrap()).unwrap();
        let deal = |id: u64| {
            v["deals"]
                .as_array()
                .unwrap()
                .iter()
                .find(|d| d["appid"] == id)
                .unwrap()
                .clone()
        };
        let d7 = deal(7);
        assert_eq!(d7["includes"], serde_json::json!([8, 9]));
        assert_eq!(d7["covered"], true);
        assert_eq!(d7["priority"], 1);
        assert!(d7.get("needsBase").is_none());
        let d3 = deal(3);
        assert_eq!(d3["needsBase"], true);
        assert!(d3.get("includes").is_none() && d3.get("covered").is_none());
        assert!(d3.get("priority").is_none());
        assert_eq!(v["buying"], serde_json::json!([]));
    }

    #[test]
    fn best_deals_report_the_marks_with_their_state() {
        let db = Db::open_in_memory().unwrap();
        buying_fixture(&db);
        let mark = |appid: u32, dlc: bool, auto: bool| buying::Buying {
            appid,
            name: format!("Item {appid}"),
            dlc,
            auto,
        };
        buying::save_buying(
            &db,
            vec![
                mark(1, false, false),  // wishlist, on sale
                mark(50, false, false), // not on the wishlist any more: gone, even if in the scan
                mark(10, false, true),  // came from the wishlist, only the scan lists it: gone
                mark(10, true, true),   // replaces the line above (same id): DLC in the scan
                mark(60, true, false),  // DLC in neither list: gone
                mark(2, true, false),   // DLC on the wishlist, on sale
            ],
        )
        .unwrap();
        let v = serde_json::to_value(best_deals_from(&db, "br").unwrap()).unwrap();
        let got: Vec<(u64, String, bool)> = v["buying"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| {
                (
                    b["appid"].as_u64().unwrap(),
                    b["state"].as_str().unwrap().to_string(),
                    b["auto"].as_bool().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            got,
            vec![
                (1, "onSale".into(), false),
                (50, "gone".into(), false),
                (10, "onSale".into(), true),
                (60, "gone".into(), false),
                (2, "onSale".into(), false),
            ]
        );
        // The marks are not touched by reading them.
        assert_eq!(buying::buying_list(&db).unwrap().len(), 5);
    }

    #[test]
    fn a_marked_item_that_is_not_on_sale_is_off_sale() {
        let db = Db::open_in_memory().unwrap();
        buying_fixture(&db);
        db.cache_put(
            "price:1:br",
            &serde_json::to_string(&crate::sources::steam::Price {
                currency: "BRL".into(),
                initial: 10000,
                final_: 10000,
                discount_percent: 0,
            })
            .unwrap(),
        )
        .unwrap();
        buying::save_buying(
            &db,
            vec![buying::Buying {
                appid: 1,
                name: "Item 1".into(),
                dlc: false,
                auto: false,
            }],
        )
        .unwrap();
        let v = serde_json::to_value(best_deals_from(&db, "br").unwrap()).unwrap();
        assert_eq!(v["buying"][0]["state"], "offSale");
    }

    #[test]
    fn wishlist_bundles_use_the_newest_prices_and_the_saved_bundles() {
        use crate::sources::steam::{Price, SteamBundle};
        let db = Db::open_in_memory().unwrap();
        assert!(wishlist_bundles_from(&db, "br").unwrap().is_empty());
        let item = |appid: u32, final_: i64| AppDetails {
            appid,
            name: format!("Item {appid}"),
            kind: "game".into(),
            is_free: false,
            dlc: vec![],
            price: Some(Price {
                currency: "BRL".into(),
                initial: final_,
                final_,
                discount_percent: 0,
            }),
            header_image: None,
            parent: None,
            region_locked: false,
            coming_soon: false,
            release: None,
        };
        let w = WishlistResult {
            entries: vec![],
            items: vec![item(1, 5000), item(2, 3000)],
            failed: 0,
            saved_at: 0,
        };
        save_last(&db, LAST_WISHLIST_KEY, &w);
        let saved = wishbundle::SavedBundles {
            bundles: vec![SteamBundle {
                bundleid: 9,
                name: "Pack".into(),
                included_appids: vec![1, 2],
                final_price: 6000,
                bundle_discount_pct: 25,
                must_purchase_as_set: false,
            }],
            at: 1,
        };
        db.cache_put(
            wishbundle::SAVED_KEY,
            &serde_json::to_string(&saved).unwrap(),
        )
        .unwrap();
        let r = wishlist_bundles_from(&db, "br").unwrap();
        assert_eq!((r.len(), r[0].saving), (1, 2000));
        // The price check cached a lower price for item 1: the saving shrinks, even to nothing.
        db.cache_put(
            "price:1:br",
            &serde_json::to_string(&Price {
                currency: "BRL".into(),
                initial: 5000,
                final_: 2500,
                discount_percent: 50,
            })
            .unwrap(),
        )
        .unwrap();
        assert!(wishlist_bundles_from(&db, "br").unwrap().is_empty());
        // A wishlist item marked as owned is not wanted any more (like a muted one).
        db.cache_delete("price:1:br").unwrap();
        assert_eq!(wishlist_bundles_from(&db, "br").unwrap().len(), 1);
        own(&db, 2, true);
        assert!(wishlist_bundles_from(&db, "br").unwrap().is_empty());
        own(&db, 2, false);
        assert_eq!(wishlist_bundles_from(&db, "br").unwrap()[0].saving, 2000);
    }

    fn own(db: &Db, appid: u32, owned: bool) {
        let mark = owned_marks::OwnedMark {
            appid,
            name: format!("Item {appid}"),
            game: None,
        };
        owned_marks::set(db, mark, owned).unwrap();
    }

    #[test]
    fn the_shown_scan_hides_marked_dlcs_and_the_saved_one_stays_whole() {
        let db = Db::open_in_memory().unwrap();
        assert!(shown_scan(&db, None).unwrap().is_none());
        buying_fixture(&db);
        let saved = db.cache_get_aged(scan::LAST_SCAN_KEY).unwrap().unwrap().0;
        let session: scan::ScanResult = serde_json::from_str(&saved).unwrap();
        let ids = |r: Option<scan::ScanResult>| -> Vec<u32> {
            r.unwrap().items.iter().map(|m| m.dlc.appid).collect()
        };
        own(&db, 8, true);
        // From the disk and from this session's memory alike.
        assert_eq!(ids(shown_scan(&db, None).unwrap()), vec![7, 10]);
        let from_memory = shown_scan(&db, Some(Ok(session.clone()))).unwrap();
        assert_eq!(from_memory.as_ref().unwrap().items[0].includes, vec![9]);
        assert_eq!(ids(from_memory), vec![7, 10]);
        assert_eq!(
            db.cache_get_aged(scan::LAST_SCAN_KEY).unwrap().unwrap().0,
            saved
        );
        // A scan that failed still reports its error.
        assert!(shown_scan(&db, Some(Err(AppError::MissingKey))).is_err());
        // Undo: it is back, with no new scan.
        own(&db, 8, false);
        assert_eq!(
            ids(shown_scan(&db, Some(Ok(session))).unwrap()),
            vec![7, 8, 10]
        );
    }

    #[test]
    fn marked_items_leave_the_deals_and_their_buying_marks_are_gone() {
        let db = Db::open_in_memory().unwrap();
        buying_fixture(&db);
        let mark = |appid: u32, dlc: bool| buying::Buying {
            appid,
            name: format!("Item {appid}"),
            dlc,
            auto: false,
        };
        // 1: wishlist only; 7: wishlist and scan; 8: scan only.
        buying::save_buying(&db, vec![mark(1, false), mark(7, false), mark(8, true)]).unwrap();
        let shown = || {
            let r = best_deals_from(&db, "br").unwrap();
            let mut deals: Vec<u32> = r.deals.iter().map(|d| d.item.appid).collect();
            deals.sort_unstable();
            let states: Vec<buying::BuyingState> = r.buying.iter().map(|b| b.state).collect();
            (r, deals, states)
        };
        let all = vec![1, 2, 3, 4, 5, 6, 7, 8, 10];
        assert_eq!(shown().1, all);
        for id in [1, 7, 8] {
            own(&db, id, true);
        }
        let (_, deals, states) = shown();
        assert_eq!(deals, vec![2, 3, 4, 5, 6, 10]);
        assert_eq!(states, vec![buying::BuyingState::Gone; 3]);
        // Includes lose the marked ids too.
        own(&db, 7, false);
        let (r, _, _) = shown();
        let pass = r.deals.iter().find(|d| d.item.appid == 7).unwrap();
        assert_eq!(pass.includes, vec![9]);
        own(&db, 1, false);
        own(&db, 8, false);
        let (_, deals, states) = shown();
        assert_eq!(deals, all);
        assert_eq!(states, vec![buying::BuyingState::OnSale; 3]);
        // Both saved lists stayed whole, and so did the buying list.
        let w: WishlistResult = load_last(&db, LAST_WISHLIST_KEY).unwrap().unwrap();
        assert_eq!(w.items.len(), 7);
        assert_eq!(buying::buying_list(&db).unwrap().len(), 3);
    }

    #[test]
    fn dlcs_confirmed_as_owned_leave_the_deals_and_their_buying_marks_are_gone() {
        let db = Db::open_in_memory().unwrap();
        buying_fixture(&db);
        let mark = |appid: u32, dlc: bool| buying::Buying {
            appid,
            name: format!("Item {appid}"),
            dlc,
            auto: false,
        };
        // 2: wishlist only; 7: wishlist and scan, marked from each page; 8: scan only; 10: stays.
        for seven_from_scan in [false, true] {
            buying_fixture(&db);
            buying::save_buying(
                &db,
                vec![
                    mark(2, false),
                    mark(7, seven_from_scan),
                    mark(8, true),
                    mark(10, true),
                ],
            )
            .unwrap();
            let who = recheck::account(&db).unwrap();
            recheck::apply(&db, &scan::ScanState::default(), &who, &[2, 7, 8]).unwrap();
            let r = best_deals_from(&db, "br").unwrap();
            let mut deals: Vec<u32> = r.deals.iter().map(|d| d.item.appid).collect();
            deals.sort_unstable();
            assert_eq!(deals, vec![1, 3, 4, 5, 6, 10]);
            use buying::BuyingState::{Gone, OnSale};
            let states: Vec<_> = r.buying.iter().map(|b| b.state).collect();
            assert_eq!(states, vec![Gone, Gone, Gone, OnSale]);
            // The user's own list is not touched.
            assert_eq!(buying::buying_list(&db).unwrap().len(), 4);
        }
    }

    #[test]
    fn saved_copies_round_trip_and_tolerate_old_or_broken_data() {
        let db = Db::open_in_memory().unwrap();
        let none: Option<scan::ScanResult> = load_last(&db, scan::LAST_SCAN_KEY).unwrap();
        assert!(none.is_none());
        let r = scan::ScanResult {
            failed_games: 2,
            scanned_at: 1_700_000_000,
            ..Default::default()
        };
        save_last(&db, scan::LAST_SCAN_KEY, &r);
        let back: scan::ScanResult = load_last(&db, scan::LAST_SCAN_KEY).unwrap().unwrap();
        assert_eq!((back.failed_games, back.scanned_at), (2, 1_700_000_000));
        // Saved before scannedAt existed: still loads, with an unknown time.
        db.cache_put(
            scan::LAST_SCAN_KEY,
            r#"{"items":[],"failedGames":0,"failedItems":1}"#,
        )
        .unwrap();
        let old: scan::ScanResult = load_last(&db, scan::LAST_SCAN_KEY).unwrap().unwrap();
        assert_eq!((old.failed_items, old.scanned_at), (1, 0));
        // Unreadable copy: treated as none instead of an error on the page.
        db.cache_put(LAST_WISHLIST_KEY, "{not json").unwrap();
        let w: Option<WishlistResult> = load_last(&db, LAST_WISHLIST_KEY).unwrap();
        assert!(w.is_none());
    }

    fn plain(appid: u32, name: &str) -> AppDetails {
        AppDetails {
            appid,
            name: name.into(),
            kind: "game".into(),
            is_free: false,
            dlc: vec![],
            price: None,
            header_image: None,
            parent: None,
            region_locked: false,
            coming_soon: false,
            release: None,
        }
    }

    fn entry(appid: u32, priority: u32) -> crate::sources::steam::WishlistEntry {
        crate::sources::steam::WishlistEntry {
            appid,
            priority,
            date_added: 0,
        }
    }

    fn account(db: &Db) {
        db.set_setting("steam_id", "76561190000000001").unwrap();
        db.set_setting("region", "br").unwrap();
        db.set_setting(watch::LANG_SETTING, "brazilian").unwrap();
    }

    fn owner() -> WishlistOwner<'static> {
        WishlistOwner {
            steam_id: "76561190000000001",
            region: "br",
            lang: "brazilian",
        }
    }

    fn saved(db: &Db) -> Option<WishlistResult> {
        load_last(db, LAST_WISHLIST_KEY).unwrap()
    }

    #[test]
    fn check_saves_the_wishlist_in_its_own_order_and_keeps_failed_copies() {
        let db = Db::open_in_memory().unwrap();
        account(&db);
        let old = WishlistResult {
            items: vec![plain(2, "Old two"), plain(9, "Removed")],
            entries: vec![entry(2, 1), entry(9, 2)],
            failed: 0,
            saved_at: 10,
        };
        save_last(&db, LAST_WISHLIST_KEY, &old);
        let found: HashMap<u32, AppDetails> = [(3, plain(3, "Three")), (1, plain(1, "One"))].into();
        let entries = vec![entry(3, 1), entry(2, 2), entry(1, 3), entry(3, 4)];
        assert!(keep_wishlist_fresh(
            &db,
            &owner(),
            entries,
            found,
            &[2].into(),
            50,
            99
        ));
        let w = saved(&db).unwrap();
        let names: Vec<&str> = w.items.iter().map(|d| d.name.as_str()).collect();
        // Order of the wishlist, 2 keeps its old copy, 3 is listed twice but shown once, 9 is gone.
        assert_eq!(names, ["Three", "Old two", "One"]);
        assert_eq!((w.failed, w.saved_at, w.entries.len()), (1, 99, 4));
    }

    #[test]
    fn a_check_already_running_does_not_save_a_dlc_confirmed_meanwhile() {
        let db = Db::open_in_memory().unwrap();
        account(&db);
        let dlc = AppDetails {
            kind: "dlc".into(),
            ..plain(2, "Dlc")
        };
        let w = WishlistResult {
            items: vec![plain(1, "One"), dlc.clone()],
            entries: vec![entry(1, 1), entry(2, 2)],
            failed: 0,
            saved_at: 10,
        };
        save_last(&db, LAST_WISHLIST_KEY, &w);
        let rechecks = recheck::RecheckState::default();
        // The check reads the wishlist, then Steam confirms the DLC while it still runs.
        let (read_at, mut entries) = (rechecks.mark(), w.entries);
        let found: HashMap<u32, AppDetails> = [(1, plain(1, "New")), (2, dlc)].into();
        let who = recheck::account(&db).unwrap();
        rechecks
            .apply(&db, &scan::ScanState::default(), &who, &[2])
            .unwrap();
        let bought = recheck::confirmed_since(&rechecks.confirmed(), read_at, &found);
        entries.retain(|e| !bought.contains(&e.appid));
        let none = std::collections::HashSet::new();
        assert!(keep_wishlist_fresh(
            &db,
            &owner(),
            entries,
            found,
            &none,
            50,
            99
        ));
        let w = saved(&db).unwrap();
        let names: Vec<&str> = w.items.iter().map(|d| d.name.as_str()).collect();
        assert_eq!((names, w.entries.len()), (vec!["New"], 1));
    }

    #[test]
    fn check_does_not_save_an_empty_list_or_one_of_another_account() {
        let db = Db::open_in_memory().unwrap();
        account(&db);
        let found: HashMap<u32, AppDetails> = [(1, plain(1, "One"))].into();
        assert!(!keep_wishlist_fresh(
            &db,
            &owner(),
            vec![],
            found.clone(),
            &std::collections::HashSet::new(),
            1,
            5
        ));
        assert!(saved(&db).is_none());
        for (k, v) in [
            ("steam_id", "76561190000000002"),
            ("region", "us"),
            (watch::LANG_SETTING, "english"),
        ] {
            let db = Db::open_in_memory().unwrap();
            account(&db);
            db.set_setting(k, v).unwrap();
            assert!(!keep_wishlist_fresh(
                &db,
                &owner(),
                vec![entry(1, 1)],
                found.clone(),
                &std::collections::HashSet::new(),
                1,
                5
            ));
            assert!(saved(&db).is_none(), "{k} changed");
        }
    }

    #[test]
    fn check_leaves_a_newer_manual_copy_and_drops_unlisted_items() {
        let db = Db::open_in_memory().unwrap();
        account(&db);
        let manual = WishlistResult {
            items: vec![plain(1, "Manual")],
            entries: vec![entry(1, 1)],
            failed: 0,
            saved_at: 100,
        };
        save_last(&db, LAST_WISHLIST_KEY, &manual);
        let found: HashMap<u32, AppDetails> = [(1, plain(1, "Old read"))].into();
        let none = std::collections::HashSet::new();
        // The check started at 90, the manual copy is from 100: kept.
        assert!(!keep_wishlist_fresh(
            &db,
            &owner(),
            vec![entry(1, 1)],
            found.clone(),
            &none,
            90,
            120
        ));
        assert_eq!(saved(&db).unwrap().items[0].name, "Manual");
        // Item 7 was not listed (not failed, not found): it does not stay.
        let old = WishlistResult {
            items: vec![plain(1, "Old"), plain(7, "Gone")],
            entries: vec![entry(1, 1), entry(7, 2)],
            failed: 0,
            saved_at: 10,
        };
        save_last(&db, LAST_WISHLIST_KEY, &old);
        assert!(keep_wishlist_fresh(
            &db,
            &owner(),
            vec![entry(1, 1), entry(7, 2)],
            found,
            &none,
            90,
            120
        ));
        let w = saved(&db).unwrap();
        assert_eq!(w.items.len(), 1);
        assert_eq!(w.items[0].name, "Old read");
    }

    #[test]
    fn screen_fetch_builds_the_same_shape_without_old_copies() {
        let found: HashMap<u32, AppDetails> = [(1, plain(1, "One"))].into();
        let w = build_wishlist(vec![entry(2, 1), entry(1, 2)], found, 1, None, 7);
        assert_eq!(w.items.len(), 1);
        assert_eq!((w.failed, w.saved_at), (1, 7));
    }
}
