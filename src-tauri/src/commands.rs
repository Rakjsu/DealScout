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
    let id = steam_id.trim();
    if id.len() != 17 || !id.chars().all(|c| c.is_ascii_digit()) {
        return Err(AppError::Other("SteamID64 must be 17 digits".into()));
    }
    db.set_setting("steam_id", id)?;
    db.set_setting("region", &region.trim().to_lowercase())
}

#[tauri::command]
pub fn save_steam_key(key: String) -> AppResult<()> {
    secrets::set(secrets::STEAM_KEY, key.trim())
}

fn region(db: &Db) -> AppResult<String> {
    Ok(db.get_setting("region")?.unwrap_or_else(|| "us".into()))
}
fn steam_id(db: &Db) -> AppResult<String> {
    db.get_setting("steam_id")?.ok_or(AppError::MissingKey)
}

#[tauri::command]
pub async fn get_wishlist(
    db: State<'_, Db>,
    steam: State<'_, Steam>,
    lang: String,
) -> AppResult<Vec<AppDetails>> {
    let (id, cc) = (steam_id(&db)?, region(&db)?);
    let mut out = Vec::new();
    for appid in steam.wishlist(&db, &id).await? {
        if let Ok(Some(d)) = steam.app_details(&db, appid, &cc, &lang, 24 * 3600).await {
            out.push(d);
        }
    }
    Ok(out)
}

#[tauri::command]
pub async fn scan_missing_dlcs(
    app: tauri::AppHandle,
    db: State<'_, Db>,
    steam: State<'_, Steam>,
    lang: String,
) -> AppResult<Vec<scan::MissingDlc>> {
    let key = secrets::get(secrets::STEAM_KEY)?.ok_or(AppError::MissingKey)?;
    let (id, cc) = (steam_id(&db)?, region(&db)?);
    scan::run(&steam, &db, &key, &id, &cc, &lang, |p| {
        let _ = app.emit("scan-progress", p);
    })
    .await
}
