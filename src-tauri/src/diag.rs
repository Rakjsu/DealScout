//! App log and the "Copy diagnostics" text (item 67).
//!
//! The release build has no console (`windows_subsystem = "windows"`), so everything worth knowing
//! goes through the `log` macros into a small rotating file in the app log folder. Nothing that
//! identifies the user may reach that file or the diagnostics text: `sanitize` masks SteamID64
//! numbers, `key=...` style parameters and the user profile folder, and the log formatter runs
//! every line through it.

use crate::{
    db::Db,
    error::{AppError, AppResult, Code},
    scan::{LAST_SCAN_KEY, ScanResult},
    secrets, watch,
};
use std::{
    fmt::Write as _,
    io::{Read, Seek, SeekFrom},
    path::PathBuf,
};
use tauri::{AppHandle, Manager, Wry, plugin::TauriPlugin};
use tauri_plugin_log::{RotationStrategy, Target, TargetKind};

/// One log file is rotated past this size; a few older ones are kept (about 4 MB at most).
const MAX_LOG_BYTES: u128 = 1_000_000;
const KEEP_OLD_LOGS: usize = 3;
const LOG_NAME: &str = "dealscout";
/// How many of the last log lines go into the diagnostics text.
const TAIL_LINES: usize = 50;
/// The tail is read from the end of the file; a line is never longer than this in practice.
const TAIL_BYTES: u64 = 64 * 1024;
const MASK: &str = "***";

// ---------------------------------------------------------------------------------------------
// Sanitizer
// ---------------------------------------------------------------------------------------------

/// Hides what must never be shared: SteamID64 numbers, secret-looking `name=value` pairs and the
/// user profile folder. Safe to run twice.
pub fn sanitize(text: &str) -> String {
    let home = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .ok();
    let s = mask_profile(text, home.as_deref());
    let s = mask_params(&s);
    mask_steam_ids(&s)
}

/// Names whose value is a secret or an account id (matched case-insensitively, before `=`).
const SECRET_NAMES: [&str; 7] = [
    "key", "apikey", "token", "secret", "password", "steamid", "auth",
];

fn mask_params(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let lower: Vec<char> = text.to_lowercase().chars().collect();
    // Lowercasing can change the length for exotic characters; then do not guess.
    if lower.len() != chars.len() {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    'scan: while i < chars.len() {
        for name in SECRET_NAMES {
            let n: Vec<char> = name.chars().collect();
            let end = i + n.len();
            if end < chars.len()
                && lower[i..end] == n[..]
                && chars[end] == '='
                && (i == 0 || !chars[i - 1].is_alphabetic())
            {
                out.extend(&chars[i..=end]);
                out.push_str(MASK);
                let mut j = end + 1;
                while j < chars.len()
                    && !chars[j].is_whitespace()
                    && !matches!(chars[j], '&' | '"' | '\'' | ')' | ',' | ';')
                {
                    j += 1;
                }
                i = j;
                continue 'scan;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn mask_steam_ids(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut run = String::new();
    let flush = |run: &mut String, out: &mut String| {
        if run.len() == 17 {
            out.push_str(MASK);
        } else {
            out.push_str(run);
        }
        run.clear();
    };
    for c in text.chars() {
        if c.is_ascii_digit() {
            run.push(c);
        } else {
            flush(&mut run, &mut out);
            out.push(c);
        }
    }
    flush(&mut run, &mut out);
    out
}

/// Replaces `X:\Users\name`, `/Users/name`, `/home/name` (and the current profile folder, wherever
/// it lives) with `%USERPROFILE%`.
fn mask_profile(text: &str, home: Option<&str>) -> String {
    let mut s = text.to_string();
    if let Some(h) = home.filter(|h| h.len() > 3) {
        s = replace_ci(&s, h, "%USERPROFILE%");
        s = replace_ci(&s, &h.replace('\\', "/"), "%USERPROFILE%");
    }
    for marker in ["\\users\\", "/users/", "/home/"] {
        s = mask_after_marker(&s, marker);
    }
    s
}

/// Case-insensitive (ASCII) replace-all.
fn replace_ci(text: &str, from: &str, to: &str) -> String {
    let (t, f) = (text.to_ascii_lowercase(), from.to_ascii_lowercase());
    let mut out = String::new();
    let mut last = 0;
    while let Some(p) = t[last..].find(&f) {
        let at = last + p;
        out.push_str(&text[last..at]);
        out.push_str(to);
        last = at + f.len();
    }
    out.push_str(&text[last..]);
    out
}

/// `<prefix>users/<name>` becomes `%USERPROFILE%` (a drive letter and colon before it go too).
fn mask_after_marker(text: &str, marker: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let mut out = String::new();
    let mut last = 0;
    while let Some(p) = lower[last..].find(marker) {
        let at = last + p;
        let mut name_start = at + marker.len();
        // Escaped paths (Debug/JSON output) double the separators: `C:\\Users\\Name`.
        while text[name_start..].starts_with('\\') {
            name_start += 1;
        }
        let name_len = text[name_start..]
            .find(['\\', '/', '"', '\'', '\n', '\r'])
            .unwrap_or(text.len() - name_start);
        // "C:" in front belongs to the profile path.
        let mut from = at;
        let b = text.as_bytes();
        if marker != "/home/" && at >= 2 && b[at - 1] == b':' && b[at - 2].is_ascii_alphabetic() {
            from = at - 2;
        }
        if name_len == 0 || from < last {
            out.push_str(&text[last..name_start]);
        } else {
            out.push_str(&text[last..from]);
            out.push_str("%USERPROFILE%");
        }
        last = name_start + name_len;
    }
    out.push_str(&text[last..]);
    out
}

// ---------------------------------------------------------------------------------------------
// Update steps (item 98)
// ---------------------------------------------------------------------------------------------

/// The installed app has no console, so the front end reports each step of an update here. The step
/// is a closed set (never free text); only the failure detail is text, and it is cleaned first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum UpdateStep {
    Found,
    Click,
    BackupSkipped,
    Installing,
    CheckFailed,
    BackupFailed,
    InstallFailed,
}

/// The most characters of a failure reason that reach the log.
const MAX_DETAIL_CHARS: usize = 300;
const MAX_VERSION_CHARS: usize = 32;

/// One line, no control characters, paths/SteamID/keys masked, at most `MAX_DETAIL_CHARS` characters.
/// Masking runs before the cut, so a path that is cut in half was never written in full.
fn clean_detail(text: &str) -> String {
    let flat: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let flat = flat.split_whitespace().collect::<Vec<_>>().join(" ");
    let masked = sanitize(&flat);
    if masked.chars().count() <= MAX_DETAIL_CHARS {
        return masked;
    }
    let cut: String = masked.chars().take(MAX_DETAIL_CHARS).collect();
    format!("{cut}...")
}

/// A version number as the log shows it: only characters a version has, or "?".
fn clean_version(v: Option<&str>) -> String {
    let v: String = v
        .unwrap_or("")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+'))
        .take(MAX_VERSION_CHARS)
        .collect();
    if v.is_empty() { "?".into() } else { v }
}

/// The log line for a step (without the level).
fn update_line(
    step: UpdateStep,
    current: Option<&str>,
    new: Option<&str>,
    detail: Option<&str>,
) -> String {
    let (cur, new) = (clean_version(current), clean_version(new));
    let why = clean_detail(detail.unwrap_or(""));
    let why = if why.is_empty() {
        "no detail".into()
    } else {
        why
    };
    match step {
        UpdateStep::Found => format!("update: new version found: {new}"),
        UpdateStep::Click => format!("update: user clicked update, current {cur}, new {new}"),
        UpdateStep::BackupSkipped => {
            format!("update: backup skipped, user chose to update anyway (new {new})")
        }
        UpdateStep::Installing => format!("update: starting download and install of {new}"),
        UpdateStep::CheckFailed => format!("update: check failed: {why}"),
        UpdateStep::BackupFailed => format!("update: backup before the update failed: {why}"),
        UpdateStep::InstallFailed => format!("update: download or install of {new} failed: {why}"),
    }
}

/// Writes one update step to the app log. Never fails: the update must not depend on the log.
#[tauri::command]
pub fn log_update_step(
    step: UpdateStep,
    current: Option<String>,
    new_version: Option<String>,
    detail: Option<String>,
) {
    let line = update_line(
        step,
        current.as_deref(),
        new_version.as_deref(),
        detail.as_deref(),
    );
    match step {
        UpdateStep::CheckFailed | UpdateStep::BackupFailed | UpdateStep::InstallFailed => {
            log::warn!("{line}")
        }
        _ => log::info!("{line}"),
    }
}

// ---------------------------------------------------------------------------------------------
// Log setup
// ---------------------------------------------------------------------------------------------

/// "2026-12-20 14:05:03" in UTC from Unix seconds (no date crate needed).
pub fn utc_stamp(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    // Civil-from-days (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// The log plugin: a small rotating file (plus the console while developing), every line sanitized.
pub fn plugin() -> TauriPlugin<Wry> {
    let level = if cfg!(debug_assertions) {
        log::LevelFilter::Debug
    } else {
        log::LevelFilter::Info
    };
    let mut builder = tauri_plugin_log::Builder::new()
        .clear_targets()
        .target(Target::new(TargetKind::LogDir {
            file_name: Some(LOG_NAME.into()),
        }))
        .max_file_size(MAX_LOG_BYTES)
        .rotation_strategy(RotationStrategy::KeepSome(KEEP_OLD_LOGS))
        .level(level)
        // The HTTP and webview crates are chatty at debug level and add nothing we need.
        .level_for("hyper", log::LevelFilter::Warn)
        .level_for("hyper_util", log::LevelFilter::Warn)
        .level_for("reqwest", log::LevelFilter::Warn)
        .level_for("rustls", log::LevelFilter::Warn)
        .level_for("tao", log::LevelFilter::Warn)
        .level_for("wry", log::LevelFilter::Warn)
        .format(|out, message, record| {
            out.finish(format_args!(
                "[{}][{}][{}] {}",
                utc_stamp(now_secs()),
                record.level(),
                record.target(),
                sanitize(&message.to_string())
            ))
        });
    if cfg!(debug_assertions) {
        builder = builder.target(Target::new(TargetKind::Stdout));
    }
    builder.build()
}

/// Logs every panic (message and place) before the default handler runs. Without it a panic in the
/// windowless release build leaves no trace at all.
pub fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let place = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_else(|| "unknown place".into());
        log::error!("panic at {place}: {}", panic_text(info.payload()));
        previous(info);
    }));
}

/// The text of a panic payload (`&str` or `String`, which is what `panic!` produces).
pub fn panic_text(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "non-text panic payload".into()
    }
}

fn log_dir(app: &AppHandle) -> AppResult<PathBuf> {
    app.path()
        .app_log_dir()
        .map_err(|e| AppError::coded(Code::Internal, None, e.to_string()))
}

/// Opens the log folder in the file manager.
#[tauri::command]
pub async fn open_log_dir(app: AppHandle) -> AppResult<()> {
    // Off the main thread: creating the folder and launching the file manager can block.
    tauri::async_runtime::spawn_blocking(move || open_log_dir_blocking(&app))
        .await
        .map_err(|e| AppError::coded(Code::Internal, None, e.to_string()))?
}

fn open_log_dir_blocking(app: &AppHandle) -> AppResult<()> {
    use tauri_plugin_opener::OpenerExt;
    let dir = log_dir(app)?;
    std::fs::create_dir_all(&dir)
        .map_err(|e| AppError::coded(Code::Internal, None, e.to_string()))?;
    app.opener()
        .open_path(dir.to_string_lossy().to_string(), None::<&str>)
        .map_err(|e| AppError::coded(Code::Internal, None, e.to_string()))
}

/// Reads the last `TAIL_LINES` lines of one log file (fewer when the file is small).
fn tail_of(path: &std::path::Path) -> Vec<String> {
    let Ok(mut f) = std::fs::File::open(path) else {
        return vec![];
    };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let start = len.saturating_sub(TAIL_BYTES);
    let mut buf = Vec::new();
    if f.seek(SeekFrom::Start(start)).is_err() || f.take(TAIL_BYTES).read_to_end(&mut buf).is_err()
    {
        return vec![];
    }
    let text = String::from_utf8_lossy(&buf);
    let mut lines: Vec<&str> = text.lines().collect();
    if start > 0 && !lines.is_empty() {
        lines.remove(0); // cut in the middle of a line
    }
    let from = lines.len().saturating_sub(TAIL_LINES);
    lines[from..].iter().map(|l| sanitize(l)).collect()
}

/// The newest rotated log file (`dealscout_<date>.log`), if any.
fn newest_rotated(dir: &std::path::Path) -> Option<PathBuf> {
    let current = format!("{LOG_NAME}.log");
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            n != current && n.starts_with(LOG_NAME) && n.ends_with(".log")
        })
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .max_by_key(|(t, _)| *t)
        .map(|(_, p)| p)
}

/// The last `TAIL_LINES` lines of the log, sanitized (empty when there is none). Right after a
/// rotation the current file is nearly empty, so the newest rotated file fills the rest.
fn log_tail(app: &AppHandle) -> Vec<String> {
    let Ok(dir) = log_dir(app) else {
        return vec![];
    };
    let mut lines = tail_of(&dir.join(format!("{LOG_NAME}.log")));
    if lines.len() < TAIL_LINES
        && let Some(old) = newest_rotated(&dir)
    {
        let mut older = tail_of(&old);
        let keep = TAIL_LINES - lines.len();
        let from = older.len().saturating_sub(keep);
        older.drain(..from);
        older.extend(lines);
        lines = older;
    }
    lines
}

// ---------------------------------------------------------------------------------------------
// Diagnostics text
// ---------------------------------------------------------------------------------------------

/// What the last scan left behind (counts only).
pub struct ScanBrief {
    pub at: i64,
    pub items: usize,
    pub failed_games: u32,
    pub failed_items: u32,
    pub bundles: usize,
}

/// Everything the diagnostics text reports; built from the live app by `get_diagnostics`.
pub struct Facts {
    pub version: String,
    pub os: String,
    pub has_itad_key: bool,
    pub has_ggdeals_key: bool,
    pub augmented: bool,
    pub interval_hours: u32,
    pub notify: bool,
    pub keep_in_tray: bool,
    pub last_check: Option<watch::CheckSummary>,
    pub last_scan: Option<ScanBrief>,
    pub db_bytes: Option<u64>,
    /// The second backup folder: "off", "ok" or "failed". Never its path (item 96).
    pub backup_mirror: &'static str,
    pub log_tail: Vec<String>,
}

fn yes_no(b: bool) -> &'static str {
    if b { "yes" } else { "no" }
}

/// The text the user pastes into a bug report. No keys, no SteamID, no paths.
pub fn build_report(f: &Facts) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "DealScout diagnostics");
    let _ = writeln!(s, "Version: {}", f.version);
    let _ = writeln!(s, "System: {}", f.os);
    let _ = writeln!(s, "ITAD key set: {}", yes_no(f.has_itad_key));
    let _ = writeln!(s, "GG.deals key set: {}", yes_no(f.has_ggdeals_key));
    let _ = writeln!(
        s,
        "Augmented Steam: {}",
        if f.augmented { "on" } else { "off" }
    );
    let _ = writeln!(
        s,
        "Price check: every {} h, notifications {}, keep in tray {}",
        f.interval_hours,
        if f.notify { "on" } else { "off" },
        yes_no(f.keep_in_tray)
    );
    match &f.last_check {
        None => {
            let _ = writeln!(s, "Last check: never");
        }
        Some(c) => {
            let _ = writeln!(
                s,
                "Last check: {} UTC, {} checked, {} failed, {} alerts",
                utc_stamp(c.at),
                c.checked,
                c.failed,
                c.alerts.len()
            );
            if let Some(e) = &c.empty {
                let _ = writeln!(s, "Last check was empty: {e}");
            }
            match &c.error {
                None => {
                    let _ = writeln!(s, "Last check error: none");
                }
                Some(e) => {
                    let more = if c.more_errors > 0 {
                        format!(" (+{} more)", c.more_errors)
                    } else {
                        String::new()
                    };
                    let _ = writeln!(s, "Last check error: {}: {}{more}", e.code, e.message);
                }
            }
        }
    }
    match &f.last_scan {
        None => {
            let _ = writeln!(s, "Last scan: never");
        }
        Some(c) => {
            let _ = writeln!(
                s,
                "Last scan: {} UTC, {} missing DLCs, {} bundles, {} games and {} items failed",
                utc_stamp(c.at),
                c.items,
                c.bundles,
                c.failed_games,
                c.failed_items
            );
        }
    }
    match f.db_bytes {
        Some(b) => {
            let _ = writeln!(s, "Database: {:.1} MB", b as f64 / 1_048_576.0);
        }
        None => {
            let _ = writeln!(s, "Database: unknown size");
        }
    }
    let _ = writeln!(s, "Second backup folder: {}", f.backup_mirror);
    let _ = writeln!(s, "\nLast log lines ({}):", f.log_tail.len());
    for l in &f.log_tail {
        let _ = writeln!(s, "{l}");
    }
    sanitize(&s)
}

/// "Windows 11 ... (x86_64)": the OS name and, on Windows, the version `cmd` reports.
fn os_text() -> String {
    let base = format!("{} {}", std::env::consts::OS, std::env::consts::ARCH);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        if let Ok(o) = std::process::Command::new("cmd")
            .args(["/C", "ver"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        {
            let v = String::from_utf8_lossy(&o.stdout).trim().to_string();
            if !v.is_empty() {
                return format!("{v} ({})", std::env::consts::ARCH);
            }
        }
    }
    base
}

#[tauri::command]
pub async fn get_diagnostics(app: AppHandle) -> AppResult<String> {
    // Off the main thread: `cmd /C ver`, the keychain, SQLite and the log file can all be slow.
    tauri::async_runtime::spawn_blocking(move || diagnostics_blocking(&app))
        .await
        .map_err(|e| AppError::coded(Code::Internal, None, e.to_string()))?
}

/// "off" (no second folder), "ok" or "failed" (the last copy failed). The folder is never named.
fn mirror_text(app: &AppHandle, db: &Db) -> &'static str {
    if crate::mirror::configured(db).is_none() {
        "off"
    } else if app
        .try_state::<crate::backup::BackupState>()
        .is_some_and(|s| s.mirror.failed())
    {
        "failed"
    } else {
        "ok"
    }
}

fn diagnostics_blocking(app: &AppHandle) -> AppResult<String> {
    let db = app.state::<Db>();
    // A keychain hiccup must not block the report: an unreadable key counts as "not set".
    let key_set = |name| secrets::get(name).ok().flatten().is_some();
    let last_scan = db
        .cache_get_aged(LAST_SCAN_KEY)?
        .and_then(|(v, _)| serde_json::from_str::<ScanResult>(&v).ok())
        .map(|r| ScanBrief {
            at: r.scanned_at,
            items: r.items.len(),
            failed_games: r.failed_games,
            failed_items: r.failed_items,
            bundles: r.bundles.len(),
        });
    let db_bytes = app
        .path()
        .app_data_dir()
        .ok()
        .and_then(|d| std::fs::metadata(d.join("dealscout.db")).ok())
        .map(|m| m.len());
    let facts = Facts {
        version: app.package_info().version.to_string(),
        os: os_text(),
        has_itad_key: key_set(secrets::ITAD_KEY),
        has_ggdeals_key: key_set(secrets::GGDEALS_KEY),
        augmented: crate::sources::augmented::enabled(&db),
        interval_hours: watch::interval_hours(&db)?,
        notify: watch::notify_enabled(&db),
        keep_in_tray: watch::flag(&db, watch::TRAY_SETTING),
        last_check: watch::last_summary(&db)?,
        last_scan,
        db_bytes,
        backup_mirror: mirror_text(app, &db),
        log_tail: log_tail(app),
    };
    Ok(build_report(&facts))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_steam_ids_but_not_other_numbers() {
        let s = sanitize("id 76561190000000000 and 1234567890123456 and 123456789012345678 ok");
        assert_eq!(s, "id *** and 1234567890123456 and 123456789012345678 ok");
        assert_eq!(
            sanitize("steam/76561190000000000/wishlist"),
            "steam/***/wishlist"
        );
    }

    #[test]
    fn masks_key_parameters() {
        assert_eq!(
            sanitize("GET https://api.example.com/v1/prices?key=ABC123&ids=1,2 failed"),
            "GET https://api.example.com/v1/prices?key=***&ids=1,2 failed"
        );
        assert_eq!(sanitize("API_KEY=secretvalue next"), "API_KEY=*** next");
        assert_eq!(sanitize("x?apikey=abc&token=def"), "x?apikey=***&token=***");
        assert_eq!(sanitize("steamid=76561190000000000"), "steamid=***");
        // Words that merely end in "key" are not parameters, and no "=" means nothing to hide.
        assert_eq!(sanitize("monkey=banana"), "monkey=banana");
        assert_eq!(sanitize("the key is missing"), "the key is missing");
    }

    #[test]
    fn masks_the_profile_folder() {
        assert_eq!(
            sanitize(r"open C:\Users\SomeOne\AppData\Local\x\logs failed"),
            r"open %USERPROFILE%\AppData\Local\x\logs failed"
        );
        assert_eq!(
            sanitize("at c:/users/someone/.cargo/registry/src/x.rs:1"),
            "at %USERPROFILE%/.cargo/registry/src/x.rs:1"
        );
        assert_eq!(
            sanitize("/home/someone/.config/app"),
            "%USERPROFILE%/.config/app"
        );
        assert_eq!(
            mask_profile(r"D:\Profiles\Zed\f.txt", Some(r"D:\Profiles\Zed")),
            r"%USERPROFILE%\f.txt"
        );
    }

    #[test]
    fn sanitizing_twice_changes_nothing_more() {
        let once = sanitize(r"C:\Users\A\x key=1 76561190000000000");
        assert_eq!(sanitize(&once), once);
    }

    #[test]
    fn plain_text_is_untouched() {
        let t = "price check: 12 items, 3 alerts (app 440 failed: HTTP 503)";
        assert_eq!(sanitize(t), t);
    }

    #[test]
    fn update_detail_is_one_short_clean_line() {
        let d = clean_detail("boom\r\nsecond\tline\u{7}\u{0}end");
        assert_eq!(d, "boom second line end");
        let long = clean_detail(&"x".repeat(1000));
        assert_eq!(long.chars().count(), MAX_DETAIL_CHARS + 3);
        assert!(long.ends_with("..."));
        // Multi-byte characters are cut on a character boundary.
        let wide = clean_detail(&"\u{e9}".repeat(500));
        assert_eq!(wide.chars().count(), MAX_DETAIL_CHARS + 3);
    }

    #[test]
    fn update_detail_hides_paths_ids_and_keys() {
        let d = clean_detail(
            "os error 5: C:\\Users\\Some One\\AppData\\Local\\x\\a.db key=ABC123 id 76561190000000000",
        );
        assert!(!d.contains("Some One"), "{d}");
        assert!(!d.contains("ABC123"), "{d}");
        assert!(!d.contains("76561190000000000"), "{d}");
        assert!(d.contains("%USERPROFILE%"), "{d}");
        let d = clean_detail("failed to open c:/users/someone/x.msi and /home/someone/y");
        assert!(!d.contains("someone"), "{d}");
        // A path that ends the text, or sits in quotes.
        assert!(!clean_detail("C:\\Users\\Zed").contains("Zed"));
        // Escaped (doubled) separators, as in Debug/JSON output.
        assert!(!clean_detail(r"open C:\\Users\\Zed\\AppData\\a.msi").contains("Zed"));
        assert!(!sanitize(r"C:\\Users\\Zed\\x").contains("Zed"));
        assert!(!clean_detail("open 'C:\\Users\\Zed\\f'").contains("Zed"));
    }

    #[test]
    fn a_secret_past_the_cut_is_never_half_written() {
        let text = format!("{} C:\\Users\\Zed\\file key=SECRETVALUE", "a".repeat(285));
        let d = clean_detail(&text);
        assert!(!d.contains("Zed") && !d.contains("SECRET"), "{d}");
    }

    #[test]
    fn update_lines_per_step() {
        use UpdateStep::*;
        assert_eq!(
            update_line(Found, None, Some("0.3.0"), None),
            "update: new version found: 0.3.0"
        );
        assert_eq!(
            update_line(Click, Some("0.2.8"), Some("0.3.0"), None),
            "update: user clicked update, current 0.2.8, new 0.3.0"
        );
        assert!(update_line(BackupSkipped, Some("0.2.8"), Some("0.3.0"), None).contains("anyway"));
        assert!(update_line(Installing, None, Some("0.3.0"), None).contains("0.3.0"));
        assert_eq!(
            update_line(CheckFailed, None, None, Some("no network\nat x")),
            "update: check failed: no network at x"
        );
        assert!(update_line(BackupFailed, None, None, None).ends_with("no detail"));
        assert!(update_line(InstallFailed, None, Some("1.0"), Some("bad")).ends_with("bad"));
    }

    #[test]
    fn versions_are_restricted_to_version_characters() {
        assert_eq!(clean_version(Some("1.2.3-beta+4")), "1.2.3-beta+4");
        assert_eq!(clean_version(Some("1.2\n C:\\Users\\x")), "1.2CUsersx");
        assert_eq!(clean_version(None), "?");
        assert_eq!(clean_version(Some("")), "?");
        assert_eq!(
            clean_version(Some(&"9".repeat(100))).len(),
            MAX_VERSION_CHARS
        );
    }

    #[test]
    fn the_step_is_a_closed_set() {
        let ok: UpdateStep = serde_json::from_str("\"backupSkipped\"").unwrap();
        assert_eq!(ok, UpdateStep::BackupSkipped);
        assert!(serde_json::from_str::<UpdateStep>("\"anything else\"").is_err());
    }

    #[test]
    fn utc_stamp_formats_known_instants() {
        assert_eq!(utc_stamp(0), "1970-01-01 00:00:00");
        assert_eq!(utc_stamp(1_000_000_000), "2001-09-09 01:46:40");
        assert_eq!(utc_stamp(1_798_000_000), "2026-12-23 04:26:40");
        assert_eq!(utc_stamp(951_782_400), "2000-02-29 00:00:00");
    }

    #[test]
    fn panic_text_reads_both_payload_kinds() {
        assert_eq!(panic_text(&"boom"), "boom");
        assert_eq!(panic_text(&String::from("bang")), "bang");
        assert_eq!(panic_text(&5_u8), "non-text panic payload");
    }

    fn facts() -> Facts {
        Facts {
            version: "0.1.0".into(),
            os: "windows x86_64".into(),
            has_itad_key: false,
            has_ggdeals_key: true,
            augmented: true,
            interval_hours: 6,
            notify: true,
            keep_in_tray: true,
            last_check: Some(watch::CheckSummary {
                at: 1_798_000_000,
                checked: 40,
                failed: 2,
                alerts: vec![],
                error: Some(crate::error::ErrorInfo {
                    code: "network".into(),
                    params: Default::default(),
                    message: "GET https://x.test/p?key=TOPSECRET&id=1 76561190000000000".into(),
                }),
                empty: None,
                more_errors: 1,
                unchecked_lows: 0,
                unchecked_wishes: None,
                on_sale: None,
                at_low: None,
                low_unknown: None,
                price_at: None,
                throttled_in_a_row: 0,
                wishlist_on_sale: None,
                wishlist_at_low: None,
                wishlist_low_unknown: None,
            }),
            last_scan: Some(ScanBrief {
                at: 1_797_000_000,
                items: 2443,
                failed_games: 0,
                failed_items: 3,
                bundles: 7,
            }),
            db_bytes: Some(5_242_880),
            backup_mirror: "failed",
            log_tail: vec![r"[t] opened C:\Users\Someone\f".into()],
        }
    }

    #[test]
    fn the_report_has_the_facts_and_hides_secrets() {
        let r = build_report(&facts());
        assert!(r.contains("Version: 0.1.0"));
        assert!(r.contains("ITAD key set: no"));
        assert!(r.contains("GG.deals key set: yes"));
        assert!(r.contains("Augmented Steam: on"));
        assert!(r.contains("every 6 h"));
        assert!(r.contains("40 checked, 2 failed, 0 alerts"));
        assert!(r.contains("(+1 more)"));
        assert!(r.contains("2443 missing DLCs"));
        assert!(r.contains("Database: 5.0 MB"));
        assert!(r.contains("Second backup folder: failed"));
        assert!(!r.contains("TOPSECRET"));
        assert!(!r.contains("76561190000000000"));
        assert!(!r.contains("Someone"));
        assert!(r.contains("%USERPROFILE%"));
    }

    #[test]
    fn the_report_copes_with_nothing_yet() {
        let mut f = facts();
        f.last_check = None;
        f.last_scan = None;
        f.db_bytes = None;
        f.log_tail.clear();
        let r = build_report(&f);
        assert!(r.contains("Last check: never"));
        assert!(r.contains("Last scan: never"));
        assert!(r.contains("Database: unknown size"));
    }
}
