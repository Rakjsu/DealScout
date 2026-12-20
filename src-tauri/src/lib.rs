mod commands;
mod coverage;
mod db;
mod error;
pub mod ownership;
mod ratelimit;
mod scan;
mod secrets;
mod sources;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            use tauri::Manager;
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let db = db::Db::open(&dir.join("dealscout.db")).map_err(|e| e.to_string())?;
            // One-time shrink of the old cache format; on failure the app still works with it.
            if let Err(e) = sources::steam::compact_cache(&db) {
                eprintln!("cache compaction skipped: {e}");
            }
            app.manage(db);
            app.manage(sources::steam::Steam::new());
            app.manage(sources::ggdeals::GgDeals::new());
            app.manage(sources::itad::Itad::new());
            app.manage(scan::ScanState::default());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::save_settings,
            commands::save_steam_key,
            commands::save_api_key,
            commands::compare_prices,
            commands::get_wishlist,
            commands::scan_missing_dlcs,
            commands::is_scanning,
            commands::scan_progress,
            commands::last_scan
        ])
        .run(tauri::generate_context!())
        .expect("error while running DealScout");
}
