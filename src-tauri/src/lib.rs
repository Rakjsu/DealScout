mod backup;
mod buying;
mod cleanup;
mod commands;
mod coverage;
mod db;
mod diag;
mod error;
mod guard;
mod migrate;
mod mirror;
mod notify_open;
mod owned_marks;
pub mod ownership;
mod ratelimit;
mod recheck;
mod restore;
mod scan;
mod secrets;
mod sources;
mod updater;
mod watch;
mod wishbundle;

use tauri::{
    Emitter, Manager, WindowEvent,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};
use tauri_plugin_notification::NotificationExt;

/// Tray menu items, kept so the UI can translate them (`set_tray_labels`).
pub struct TrayMenu {
    pub open: MenuItem<tauri::Wry>,
    pub offers: MenuItem<tauri::Wry>,
    pub check: MenuItem<tauri::Wry>,
    pub quit: MenuItem<tauri::Wry>,
}

/// Passed by the login item ("start with the system"): the app starts hidden in the tray.
const AUTOSTART_ARG: &str = "--minimized";

fn show_main(app: &tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// A click on one of our notifications: show the window and tell the UI where to go. The target is
/// also kept, because the click can arrive before the UI is listening (window hidden at login).
fn on_notification_click(
    app: &tauri::AppHandle,
    action: &tauri_plugin_notification::ActionPerformed,
) {
    // Only a click on the notification itself (not a button, which we do not use).
    if action.action_id() != "tap" {
        return;
    }
    let extra = action
        .notification()
        .map(|n| serde_json::Value::Object(n.extra().clone().into_iter().collect()))
        .unwrap_or_default();
    open_target(app, notify_open::parse_open_target(&extra));
}

/// Shows the window and tells the UI where to go (a notification click or the tray's "Best deals").
fn open_target(app: &tauri::AppHandle, target: notify_open::OpenTarget) {
    if let Some(p) = app.try_state::<notify_open::PendingOpen>() {
        *p.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(target);
    }
    show_main(app);
    let _ = app.emit("notification-open", target);
}

/// Windows shows at most 127 UTF-16 units of a tray tooltip; longer text is cut with an ellipsis
/// (never inside a character).
pub fn clamp_tooltip(text: &str) -> String {
    const MAX: usize = 120;
    let text = text.trim();
    if text.encode_utf16().count() <= MAX {
        return text.to_string();
    }
    let mut out = String::new();
    let mut units = 0;
    for c in text.chars() {
        units += c.len_utf16();
        if units > MAX - 1 {
            break;
        }
        out.push(c);
    }
    out.trim_end().to_string() + "…"
}

fn build_tray(app: &tauri::App) -> tauri::Result<()> {
    // English until the UI sends its translations a moment later.
    let open = MenuItem::with_id(app, "open", "Open DealScout", true, None::<&str>)?;
    let offers = MenuItem::with_id(app, "offers", "Best deals", true, None::<&str>)?;
    let check = MenuItem::with_id(app, "check", "Check prices now", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &offers, &check, &quit])?;
    let mut tray = TrayIconBuilder::with_id("main")
        .tooltip("DealScout")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_main(app),
            "offers" => open_target(
                app,
                notify_open::OpenTarget {
                    tab: Some(notify_open::Tab::Deals),
                    appid: None,
                },
            ),
            "check" => {
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    // The UI turns this into a notification (in its language), so a click on
                    // "Check now" in the tray always gets an answer.
                    let r = watch::run_and_emit(&app, false).await;
                    let payload = match &r {
                        Ok(s) => {
                            // Alerts already got their own notification when notifications are on.
                            let notified = !s.alerts.is_empty()
                                && watch::notify_enabled(&app.state::<db::Db>());
                            serde_json::json!({ "summary": s, "notified": notified })
                        }
                        Err(e) => serde_json::json!({ "error": e }),
                    };
                    let _ = app.emit("tray-check-done", payload);
                });
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    app.manage(TrayMenu {
        open,
        offers,
        check,
        quit,
    });
    Ok(())
}

/// Checks and opens the database (see `backup::prepare` and `db::Db::open`).
fn open_database(dir: &std::path::Path) -> Result<(Option<backup::Notice>, db::Db), String> {
    // A restore the owner asked for (item 96) is applied before anything looks at the database.
    let had_db = dir.join(backup::DB_NAME).exists();
    let applied = restore::apply_pending(dir, backup::now_secs())?;
    let had_pending = restore::has_pending(dir);
    let notice = backup::prepare(dir, backup::now_secs())?;
    let db = db::Db::open(&dir.join(backup::DB_NAME)).map_err(|e| e.to_string())?;
    if !applied.swapped && !had_pending && had_db {
        // The files an earlier restore set aside go only after a later start that opened fine, with
        // its own database in place and no restore waiting.
        restore::purge_replaced(dir);
    }
    Ok((applied.notice.or(notice), db))
}

/// Shows why the app cannot start. Windows: a message box (the release build has no console).
/// Elsewhere the message goes to stderr (and the log, written by the caller).
fn show_start_error(msg: &str) {
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn MessageBoxW(
                hwnd: *mut std::ffi::c_void,
                text: *const u16,
                caption: *const u16,
                kind: u32,
            ) -> i32;
        }
        let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
        let (text, caption) = (wide(msg), wide("DealScout"));
        const MB_OK_ICONERROR: u32 = 0x10;
        // SAFETY: both buffers are NUL-terminated and outlive the call; no owner window.
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                text.as_ptr(),
                caption.as_ptr(),
                MB_OK_ICONERROR,
            );
        }
    }
    #[cfg(not(windows))]
    eprintln!("DealScout: {msg}");
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    diag::install_panic_hook();
    let context = tauri::generate_context!();
    migrate::from_old_identifier(&context.config().identifier);
    let updater_on =
        updater::is_configured(updater::configured_pubkey(context.config()).as_deref());
    let builder = tauri::Builder::default();
    // Closing hides to the tray, so launching again must bring that window back, not start a
    // second copy (two price checks, two trays, twice the Steam rate limit). Registered first.
    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
        show_main(app)
    }));
    #[cfg(desktop)]
    let builder = builder.plugin(
        tauri_plugin_autostart::Builder::new()
            .args([AUTOSTART_ARG])
            .build(),
    );
    // Updates need a real signing key; with the placeholder the plugin is not registered at all.
    #[cfg(desktop)]
    let builder = if updater_on {
        builder
            .plugin(tauri_plugin_updater::Builder::new().build())
            .plugin(tauri_plugin_process::init())
    } else {
        builder
    };
    builder
        .plugin(diag::plugin())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .on_window_event(|window, event| {
            // Closing hides to the tray (unless turned off), so price checks keep running.
            if let WindowEvent::CloseRequested { api, .. } = event
                && window.label() == "main"
                && window
                    .try_state::<db::Db>()
                    .is_some_and(|db| watch::flag(&db, watch::TRAY_SETTING))
                && window.app_handle().try_state::<TrayMenu>().is_some()
            {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .setup(move |app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            // Integrity check before the database is used (and before the migrations): a corrupted
            // file is set aside and the newest good backup restored (item 72).
            // A start that cannot go on (damaged file that cannot be moved, database from a newer
            // version) tells the user in a message box first: the release build has no console and
            // the window is not created yet, so it would close without a word (items 72 and 93).
            let (notice, db) = open_database(&dir).inspect_err(|e| {
                log::error!("start stopped: {e}");
                show_start_error(e);
            })?;
            // One-time shrink of the old cache format; on failure the app still works with it.
            if let Err(e) = sources::steam::compact_cache(&db) {
                log::warn!("cache compaction skipped: {e}");
            }
            // A notice (restored backup, recovery) must be seen: it overrides the hidden autostart.
            let has_notice = notice.is_some();
            app.manage(db);
            app.manage(backup::BackupState::new(notice));
            // The daily backup runs in the background, so the window is not delayed.
            let for_backup = app.handle().clone();
            tauri::async_runtime::spawn_blocking(move || backup::auto_blocking(&for_backup));
            let steam = sources::steam::Steam::new();
            // A Steam rate-limit pause outlives a restart (item 85): read it now, save each new one.
            steam
                .pause()
                .load(&app.state::<db::Db>(), sources::pause::now_secs());
            let for_pause = app.handle().clone();
            steam.pause().set_persist(move |until| {
                if let Err(e) = for_pause
                    .state::<db::Db>()
                    .set_setting(sources::pause::SETTING, &until.to_string())
                {
                    log::warn!("could not save the Steam pause: {e}");
                }
            });
            app.manage(steam);
            app.manage(sources::ggdeals::GgDeals::new());
            app.manage(sources::itad::Itad::new());
            // Augmented Steam (temporary, remove when the ITAD key exists — item 66)
            app.manage(sources::augmented::Augmented::new());
            app.manage(scan::ScanState::default());
            app.manage(recheck::RecheckState::default());
            app.manage(watch::WatchState::default());
            app.manage(notify_open::PendingOpen::default());
            app.manage(updater::UpdaterEnabled(updater_on));
            if !updater_on {
                log::info!("updates off: no updater public key in tauri.conf.json");
            }
            // Registered at startup: the plugin only reports clicks when a handler exists at the
            // moment a notification is sent. Windows reports them only while the toast is on
            // screen, not after it moved to the Action Center.
            let handle = app.handle().clone();
            let _ = app
                .notification()
                .on_action(move |a| on_notification_click(&handle, a));
            // Without a tray (some Linux desktops) closing the window just quits.
            let has_tray = match build_tray(app) {
                Ok(()) => true,
                Err(e) => {
                    log::warn!("tray icon unavailable: {e}");
                    false
                }
            };
            // The window starts hidden (tauri.conf.json): started at login it stays in the tray;
            // otherwise, or with no tray to bring it back from, it is shown now.
            if has_notice || !(has_tray && std::env::args().any(|a| a == AUTOSTART_ARG)) {
                show_main(app.handle());
            }
            log::info!(
                "DealScout {} started ({})",
                app.package_info().version,
                std::env::consts::OS
            );
            watch::spawn(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::save_settings,
            commands::save_notify_sales,
            commands::set_sale_starts,
            commands::get_extra_cost,
            commands::save_extra_cost,
            commands::save_api_key,
            commands::delete_api_key,
            commands::compare_prices,
            commands::history_lows,
            // Augmented Steam (temporary, remove when the ITAD key exists — item 66)
            commands::set_augmented_steam,
            commands::price_history,
            commands::best_deals,
            commands::wishlist_bundles,
            commands::get_wishlist,
            commands::scan_missing_dlcs,
            commands::is_scanning,
            commands::cancel_scan,
            commands::scan_progress,
            commands::recheck_owned,
            commands::last_scan,
            commands::last_wishlist,
            commands::get_watch,
            commands::save_watch,
            commands::check_now,
            commands::get_alert_log,
            commands::clear_alert_log,
            commands::save_alert_rules,
            commands::get_only_low,
            commands::set_alert_mode,
            commands::save_buying,
            commands::get_muted,
            commands::set_muted,
            commands::set_muted_many,
            commands::get_owned_marks,
            commands::set_owned_mark,
            commands::set_tray_labels,
            commands::set_tray_tooltip,
            commands::take_pending_open,
            backup::get_backup_status,
            backup::backup_now,
            backup::ensure_update_backup,
            backup::open_backup_dir,
            backup::dismiss_backup_notice,
            mirror::choose_backup_mirror,
            mirror::stop_backup_mirror,
            restore::list_restore_points,
            restore::restore_backup,
            cleanup::get_cache_status,
            cleanup::clean_cache_now,
            updater::updater_enabled,
            diag::open_log_dir,
            diag::get_diagnostics,
            diag::log_update_step
        ])
        .run(context)
        .expect("error while running DealScout");
}

#[cfg(test)]
mod tests {
    use super::clamp_tooltip;

    #[test]
    fn short_tooltips_pass_through() {
        assert_eq!(clamp_tooltip("  DealScout "), "DealScout");
    }

    #[test]
    fn long_tooltips_fit_the_windows_limit() {
        let long = "ação ".repeat(60);
        let out = clamp_tooltip(&long);
        assert!(out.encode_utf16().count() <= 120);
        assert!(out.ends_with('…'));
        // Astral characters (two UTF-16 units) are never split.
        let emoji = "🎮".repeat(100);
        let out = clamp_tooltip(&emoji);
        assert!(out.encode_utf16().count() <= 120);
        assert!(out.trim_end_matches('…').chars().all(|c| c == '🎮'));
    }
}
