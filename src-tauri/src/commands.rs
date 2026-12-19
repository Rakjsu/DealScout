use crate::{
    db::Db,
    error::{AppError, AppResult},
    scan, secrets,
    sources::steam::{AppDetails, Steam},
};
use serde::Serialize;
use tauri::{Emitter, State};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    steam_id: Option<String>,
    region: Option<String>,
    has_steam_key: bool,
}

#[tauri::command]
pub fn get_settings(db: State<'_, Db>) -> AppResult<Settings> {
    Ok(Settings {
        steam_id: db.get_setting("steam_id")?,
        region: db.get_setting("region")?,
        has_steam_key: secrets::get(secrets::STEAM_KEY)?.is_some(),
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
    // The outcome is delivered via state + event, so a remounted page gets it too.
    state.store(outcome);
    // Release the slot first so a page remounting on "scan-done" never sees is_scanning() == true.
    drop(guard);
    let _ = app.emit("scan-done", ());
    Ok(())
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
