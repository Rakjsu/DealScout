use crate::{
    coupons::{self, Coupon},
    db::Db,
    error::{AppError, AppResult},
    scan, secrets,
    sources::{
        ggdeals::{GgDeals, GgPrices},
        itad::{Itad, ItadPrices},
        steam::{AppDetails, Steam},
    },
    watch,
};
use serde::Serialize;
use std::collections::HashMap;
use tauri::{Emitter, State};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    steam_id: Option<String>,
    region: Option<String>,
    has_steam_key: bool,
    has_ggdeals_key: bool,
    has_itad_key: bool,
}

#[tauri::command]
pub fn get_settings(db: State<'_, Db>) -> AppResult<Settings> {
    Ok(Settings {
        steam_id: db.get_setting("steam_id")?,
        region: db.get_setting("region")?,
        has_steam_key: secrets::get(secrets::STEAM_KEY)?.is_some(),
        has_ggdeals_key: secrets::get(secrets::GGDEALS_KEY)?.is_some(),
        has_itad_key: secrets::get(secrets::ITAD_KEY)?.is_some(),
    })
}

#[tauri::command]
pub fn save_settings(db: State<'_, Db>, steam_id: String, region: String) -> AppResult<()> {
    let id = valid_steam_id(&steam_id)?;
    let region = valid_region(&region)?;
    db.set_setting("steam_id", &id)?;
    db.set_setting("region", &region)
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

#[tauri::command]
pub fn save_steam_key(key: String) -> AppResult<()> {
    secrets::set(secrets::STEAM_KEY, valid_key(&key)?)
}

/// Saves the key of a price source ("ggdeals" or "itad") in the system keychain.
#[tauri::command]
pub fn save_api_key(service: String, key: String) -> AppResult<()> {
    let name = match service.as_str() {
        "ggdeals" => secrets::GGDEALS_KEY,
        "itad" => secrets::ITAD_KEY,
        _ => return Err(AppError::InvalidInput),
    };
    secrets::set(name, valid_key(&key)?)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Comparison {
    gg: Option<GgPrices>,
    itad: Option<ItadPrices>,
}

/// Prices outside Steam for some apps. A source without a key is skipped (`has*Key` false); a
/// source that fails reports its error and the other one still answers.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompareResult {
    items: HashMap<u32, Comparison>,
    has_ggdeals_key: bool,
    has_itad_key: bool,
    ggdeals_error: Option<String>,
    itad_error: Option<String>,
}

/// Upper bound per call: a whole wishlist, not the whole DLC list (GG.deals quota).
const MAX_COMPARE: usize = 1000;

#[tauri::command]
pub async fn compare_prices(
    db: State<'_, Db>,
    gg: State<'_, GgDeals>,
    itad: State<'_, Itad>,
    ids: Vec<u32>,
) -> AppResult<CompareResult> {
    if ids.is_empty() || ids.len() > MAX_COMPARE {
        return Err(AppError::InvalidInput);
    }
    let cc = region(&db)?;
    let gg_key = secrets::get(secrets::GGDEALS_KEY)?;
    let itad_key = secrets::get(secrets::ITAD_KEY)?;
    let mut ggdeals_error = None;
    let mut itad_error = None;
    let gg_prices = match &gg_key {
        Some(k) => gg.prices(&db, k, &ids, &cc).await.unwrap_or_else(|e| {
            ggdeals_error = Some(e.to_string());
            HashMap::new()
        }),
        None => HashMap::new(),
    };
    let itad_prices = match &itad_key {
        Some(k) => itad.prices(&db, k, &ids, &cc).await.unwrap_or_else(|e| {
            itad_error = Some(e.to_string());
            HashMap::new()
        }),
        None => HashMap::new(),
    };
    let items = ids
        .iter()
        .map(|id| {
            (
                *id,
                Comparison {
                    gg: gg_prices.get(id).cloned().flatten(),
                    itad: itad_prices.get(id).cloned(),
                },
            )
        })
        .collect();
    Ok(CompareResult {
        items,
        has_ggdeals_key: gg_key.is_some(),
        has_itad_key: itad_key.is_some(),
        ggdeals_error,
        itad_error,
    })
}

fn region(db: &Db) -> AppResult<String> {
    Ok(db.get_setting("region")?.unwrap_or_else(|| "us".into()))
}
fn steam_id(db: &Db) -> AppResult<String> {
    db.get_setting("steam_id")?.ok_or(AppError::MissingKey)
}

/// The wishlist in its own order, plus how many items could not be checked (network, rate limit).
#[derive(serde::Serialize)]
pub struct WishlistResult {
    items: Vec<AppDetails>,
    failed: u32,
}

#[tauri::command]
pub async fn get_wishlist(
    db: State<'_, Db>,
    steam: State<'_, Steam>,
    lang: String,
) -> AppResult<WishlistResult> {
    let lang = valid_lang(&lang)?;
    db.set_setting(watch::LANG_SETTING, lang)?;
    let (id, cc) = (steam_id(&db)?, region(&db)?);
    let ids = steam.wishlist(&db, &id).await?;
    let mut found = steam
        .items_details(&db, &ids, &cc, lang, 24 * 3600, |_, _| {})
        .await?;
    Ok(WishlistResult {
        // Keep the wishlist's own order; an id listed twice shows once.
        items: ids.iter().filter_map(|id| found.items.remove(id)).collect(),
        failed: found.failed.len() as u32,
    })
}

#[tauri::command]
pub async fn scan_missing_dlcs(
    app: tauri::AppHandle,
    db: State<'_, Db>,
    steam: State<'_, Steam>,
    state: State<'_, scan::ScanState>,
    lang: String,
) -> AppResult<()> {
    let lang = valid_lang(&lang)?;
    db.set_setting(watch::LANG_SETTING, lang)?;
    let guard = state.try_start().ok_or(AppError::ScanInProgress)?;
    let outcome = async {
        let key = secrets::get(secrets::STEAM_KEY)?.ok_or(AppError::MissingKey)?;
        let (id, cc) = (steam_id(&db)?, region(&db)?);
        scan::run(&steam, &db, &key, &id, &cc, lang, |p| {
            // Kept in state so a page that remounts mid-scan can show it at once.
            state.set_progress(p.clone());
            let _ = app.emit("scan-progress", p);
        })
        .await
    }
    .await;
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
            eprintln!("could not save the DLC list for price checks: {e}");
        }
    }
    // The outcome is delivered via state + event, so a remounted page gets it too.
    state.store(outcome);
    // Release the slot first so a page remounting on "scan-done" never sees is_scanning() == true.
    drop(guard);
    let _ = app.emit("scan-done", ());
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchInfo {
    interval_hours: u32,
    notify: bool,
    keep_in_tray: bool,
    running: bool,
    last: Option<watch::CheckSummary>,
    /// Unix seconds; 0 = as soon as the app has been open for a minute and a half.
    next_due: i64,
}

#[tauri::command]
pub fn get_watch(db: State<'_, Db>, w: State<'_, watch::WatchState>) -> AppResult<WatchInfo> {
    let hours = watch::interval_hours(&db)?;
    let last = watch::last_summary(&db)?;
    Ok(WatchInfo {
        interval_hours: hours,
        notify: watch::notify_enabled(&db),
        keep_in_tray: watch::flag(&db, watch::TRAY_SETTING),
        running: w.is_running(),
        next_due: watch::next_due(last.as_ref(), hours),
        last,
    })
}

#[tauri::command]
pub fn save_watch(
    db: State<'_, Db>,
    interval_hours: u32,
    notify: bool,
    keep_in_tray: bool,
) -> AppResult<()> {
    watch::save_settings(&db, interval_hours, notify, keep_in_tray)
}

#[tauri::command]
pub async fn check_now(app: tauri::AppHandle) -> AppResult<watch::CheckSummary> {
    watch::run_and_emit(&app).await
}

/// Tray menu texts come from the UI's translations (the tray is built before the UI loads).
#[tauri::command]
pub fn set_tray_labels(
    tray: State<'_, crate::TrayMenu>,
    open: String,
    check: String,
    quit: String,
) -> AppResult<()> {
    let set = |item: &tauri::menu::MenuItem<tauri::Wry>, text: &str| {
        let text: String = text.trim().chars().take(60).collect();
        if text.is_empty() {
            return Err(AppError::InvalidInput);
        }
        item.set_text(text)
            .map_err(|e| AppError::Other(e.to_string()))
    };
    set(&tray.open, &open)?;
    set(&tray.check, &check)?;
    set(&tray.quit, &quit)
}

#[tauri::command]
pub fn list_coupons(db: State<'_, Db>) -> AppResult<Vec<Coupon>> {
    coupons::list(&db)
}

#[tauri::command]
pub fn save_coupon(db: State<'_, Db>, coupon: Coupon) -> AppResult<i64> {
    coupons::save(&db, coupon)
}

#[tauri::command]
pub fn delete_coupon(db: State<'_, Db>, id: i64) -> AppResult<()> {
    coupons::delete(&db, id)
}

#[tauri::command]
pub fn last_scan(state: State<'_, scan::ScanState>) -> AppResult<Option<scan::ScanResult>> {
    state.last().transpose()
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
}
