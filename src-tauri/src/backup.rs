//! Database backup and integrity check (item 72).
//!
//! The database holds what cannot be downloaded again: muted items, the alert history and the
//! price history. Two safeguards:
//!
//! * A consistent copy (`VACUUM INTO`, never a file copy of an open WAL database) goes to a
//!   `backups` folder beside the database, at most one per day (plus the manual button). It is
//!   written under a temporary name, checked, and renamed when complete. Three groups are kept
//!   apart: the last `KEEP` automatic, the last `KEEP_MANUAL` manual (the button) and the last
//!   `KEEP_UPDATE` made right before an update or a schema migration (item 93). One group can never
//!   push out another, and a copy that fails its check is never kept, so it cannot push out good ones.
//! * Before the database is opened (before the migrations) `PRAGMA quick_check` runs on it. A
//!   corrupted file is set aside (renamed, never deleted) and the newest backup that itself passes
//!   the check is restored; with no good backup the app starts with a fresh database.
//!
//! Why `VACUUM INTO` and not the backup API: no extra rusqlite feature, one statement, a single
//! read transaction (so a consistent snapshot even while the app writes), and the copy comes out
//! compacted. The database is a few MB, so holding the connection lock for it is brief.

use crate::{
    db::Db,
    diag::utc_stamp,
    error::{AppError, AppResult, Code},
};
use rusqlite::{Connection, ErrorCode, OpenFlags};
use serde::Serialize;
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicI64, Ordering},
    },
};
use tauri::{AppHandle, Manager};

pub const DIR_NAME: &str = "backups";
pub const DB_NAME: &str = "dealscout.db";
/// How many automatic backups stay; older ones are deleted.
pub const KEEP: usize = 5;
/// How many manual ("Back up now") backups stay, apart from the automatic ones.
pub const KEEP_MANUAL: usize = 3;
/// How many copies made before an update or a schema migration stay, apart from the others.
pub const KEEP_UPDATE: usize = 3;
/// A backup made less than this long ago is good enough before an update.
pub const UPDATE_FRESH_SECS: i64 = 3_600;
/// How long the update backup waits for another backup or a cache cleanup to finish.
const UPDATE_WAIT: std::time::Duration = std::time::Duration::from_secs(10);
/// A new automatic backup is made when the newest one is older than this.
pub const MIN_GAP_SECS: i64 = 86_400;
/// After a failed automatic attempt, wait this long before trying again.
const RETRY_AFTER_FAILURE: i64 = 3_600;
const PREFIX: &str = "dealscout-";
const SUFFIX: &str = ".db";
const MANUAL_MARK: &str = "-manual";
const UPDATE_MARK: &str = "-update";
const TMP_SUFFIX: &str = ".tmp";

pub fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub(crate) fn internal(e: impl ToString) -> AppError {
    AppError::coded(Code::Internal, None, e.to_string())
}

// ---------------------------------------------------------------------------------------------
// Names and decisions (pure)
// ---------------------------------------------------------------------------------------------

/// "20261220-140503" (UTC), sortable as text.
pub(crate) fn stamp(secs: i64) -> String {
    let s = utc_stamp(secs); // "2026-12-20 14:05:03"
    s.replace(['-', ':'], "").replace(' ', "-")
}

/// "dealscout-20261220-140503.db"
#[cfg(test)]
pub fn backup_name(secs: i64) -> String {
    format!("{PREFIX}{}{SUFFIX}", stamp(secs))
}

/// Which group a backup belongs to (each has its own name mark and its own limit).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// The daily copy.
    Auto,
    /// The "Back up now" button.
    Manual,
    /// Right before an update is installed, or before a schema migration.
    Update,
}

impl Kind {
    pub(crate) fn mark(self) -> &'static str {
        match self {
            Kind::Auto => "",
            Kind::Manual => MANUAL_MARK,
            Kind::Update => UPDATE_MARK,
        }
    }
    pub(crate) fn keep(self) -> usize {
        match self {
            Kind::Auto => KEEP,
            Kind::Manual => KEEP_MANUAL,
            Kind::Update => KEEP_UPDATE,
        }
    }
}

/// "dealscout-20261220-140503-manual.db" for the button, "...-update.db" before an update,
/// "dealscout-20261220-140503.db" otherwise.
pub fn backup_name_for(secs: i64, kind: Kind) -> String {
    format!("{PREFIX}{}{}{SUFFIX}", stamp(secs), kind.mark())
}

/// Days since 1970-01-01 of a civil date (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = y - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The Unix seconds and the kind in a backup file name, or `None` when the name is not exactly
/// ours (so other files in the folder are never touched).
pub fn parse_name(name: &str) -> Option<(i64, Kind)> {
    let body = name.strip_prefix(PREFIX)?.strip_suffix(SUFFIX)?;
    let (body, kind) = if let Some(b) = body.strip_suffix(MANUAL_MARK) {
        (b, Kind::Manual)
    } else if let Some(b) = body.strip_suffix(UPDATE_MARK) {
        (b, Kind::Update)
    } else {
        (body, Kind::Auto)
    };
    let b = body.as_bytes();
    if b.len() != 15 || b[8] != b'-' {
        return None;
    }
    if !b
        .iter()
        .enumerate()
        .all(|(i, c)| i == 8 || c.is_ascii_digit())
    {
        return None;
    }
    let n = |r: std::ops::Range<usize>| body[r].parse::<i64>().ok();
    let (y, mo, d) = (n(0..4)?, n(4..6)?, n(6..8)?);
    let (h, mi, s) = (n(9..11)?, n(11..13)?, n(13..15)?);
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || s > 59 {
        return None;
    }
    Some((
        days_from_civil(y, mo, d) * 86_400 + h * 3600 + mi * 60 + s,
        kind,
    ))
}

/// The Unix seconds in a backup file name (automatic or manual), see `parse_name`.
#[cfg(test)]
pub fn parse_backup_name(name: &str) -> Option<i64> {
    parse_name(name).map(|(t, _)| t)
}

/// Whether an automatic backup is due: none yet, or the newest is older than a day. A newest one
/// dated in the future (the clock was wrong when it was made) does not count.
pub fn needs_backup(newest: Option<i64>, now: i64) -> bool {
    newest.is_none_or(|t| t > now || now - t > MIN_GAP_SECS)
}

#[derive(Clone)]
pub(crate) struct Entry {
    pub(crate) at: i64,
    pub(crate) path: PathBuf,
    pub(crate) kind: Kind,
}

/// Our backup files in `dir`, newest name first.
pub(crate) fn entries(dir: &Path) -> Vec<Entry> {
    let mut v: Vec<Entry> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| {
            let (at, kind) = parse_name(&e.file_name().to_string_lossy())?;
            Some(Entry {
                at,
                path: e.path(),
                kind,
            })
        })
        .collect();
    v.sort_by_key(|b| std::cmp::Reverse((b.at, b.kind)));
    v
}

/// The backups in `dir` (automatic and manual), newest first (only files whose name is exactly ours).
#[cfg(test)]
pub fn list(dir: &Path) -> Vec<(i64, PathBuf)> {
    entries(dir).into_iter().map(|e| (e.at, e.path)).collect()
}

/// Newest first, but the ones dated after `now` (made with a wrong clock) come last: they are the
/// first to be rotated out and the last to be tried for a restore.
pub(crate) fn by_trust(mut v: Vec<Entry>, now: i64) -> Vec<Entry> {
    v.sort_by_key(|e| (e.at > now, std::cmp::Reverse(e.at)));
    v
}

/// Deletes, group by group, all but the newest `Kind::keep` backups (backups dated after `now`
/// count as the oldest) and any leftover temporary file of ours.
pub fn rotate(dir: &Path, now: i64) {
    let all = entries(dir);
    for kind in [Kind::Auto, Kind::Manual, Kind::Update] {
        let group: Vec<Entry> = all.iter().filter(|e| e.kind == kind).cloned().collect();
        for e in by_trust(group, now).into_iter().skip(kind.keep()) {
            if let Err(err) = remove_even_readonly(&e.path) {
                log::warn!("could not remove an old backup: {err}");
            }
        }
    }
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if let Some(stem) = name.strip_suffix(TMP_SUFFIX)
            && parse_name(stem).is_some()
        {
            let _ = fs::remove_file(e.path());
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Creating a backup
// ---------------------------------------------------------------------------------------------

/// Deletes a file, clearing a read-only mark first when that is what blocks it (Windows).
pub fn remove_even_readonly(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
            let mut perm = fs::metadata(path)?.permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            perm.set_readonly(false);
            fs::set_permissions(path, perm)?;
            fs::remove_file(path)
        }
        other => other,
    }
}

/// `fs::copy` that leaves the copy writable even when the source is read-only (the attribute is
/// copied with the file, and the checks that follow need to open the copy for writing).
pub fn copy_writable(from: &Path, to: &Path) -> io::Result<()> {
    fs::copy(from, to)?;
    let mut perm = fs::metadata(to)?.permissions();
    if perm.readonly() {
        #[allow(clippy::permissions_set_readonly_false)]
        perm.set_readonly(false);
        fs::set_permissions(to, perm)?;
    }
    Ok(())
}

/// Writes a consistent copy of the open database into `dir` and rotates. Returns the file made.
/// The copy is built as `<name>.tmp`, checked, and renamed, so no half-written or damaged file ever
/// has the final name (and so never pushes a good backup out in `rotate`).
pub fn create(db: &Db, dir: &Path, at: i64, kind: Kind) -> AppResult<PathBuf> {
    create_checked(db, dir, at, kind, &health)
}

fn create_checked(
    db: &Db,
    dir: &Path,
    at: i64,
    kind: Kind,
    verify: &dyn Fn(&Path) -> Health,
) -> AppResult<PathBuf> {
    fs::create_dir_all(dir).map_err(internal)?;
    let name = backup_name_for(at, kind);
    let target = dir.join(&name);
    if target.exists() {
        return Ok(target); // two backups in the same second: the first one stands
    }
    let tmp = dir.join(format!("{name}{TMP_SUFFIX}"));
    let _ = fs::remove_file(&tmp);
    let done = {
        // One short statement under the lock: a read transaction over a few MB.
        let conn = db.lock_conn();
        conn.execute("VACUUM INTO ?1", [tmp.to_string_lossy().as_ref()])
    };
    if let Err(e) = done {
        let _ = fs::remove_file(&tmp);
        return Err(e.into());
    }
    if verify(&tmp) != Health::Ok {
        let _ = fs::remove_file(&tmp);
        return Err(internal("the new backup failed its integrity check"));
    }
    if let Err(e) = fs::rename(&tmp, &target) {
        let _ = fs::remove_file(&tmp);
        return Err(internal(e));
    }
    rotate(dir, at);
    Ok(target)
}

// ---------------------------------------------------------------------------------------------
// Integrity check and recovery
// ---------------------------------------------------------------------------------------------

#[derive(Debug, PartialEq, Eq)]
pub enum Health {
    Ok,
    /// `quick_check` reported problems, or the file is not a database at all.
    Corrupt,
    /// Could not be checked (locked, no permission...): says nothing about the file itself.
    Unreadable,
}

/// Reads the answer of `PRAGMA quick_check` (one row per problem; a single "ok" when clean).
fn verdict(r: rusqlite::Result<String>) -> Health {
    match r {
        Ok(s) if s == "ok" => Health::Ok,
        Ok(_) => Health::Corrupt,
        Err(rusqlite::Error::SqliteFailure(e, _))
            if matches!(e.code, ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt) =>
        {
            Health::Corrupt
        }
        Err(_) => Health::Unreadable,
    }
}

/// Runs `PRAGMA quick_check` on an existing file (never creates one).
pub fn health(path: &Path) -> Health {
    let conn = match Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE) {
        Ok(c) => c,
        Err(_) => return Health::Unreadable,
    };
    verdict(conn.query_row("PRAGMA quick_check", [], |r| r.get::<_, String>(0)))
}

/// `PRAGMA user_version` of an existing file, read without writing anything (read-only open).
/// `None` when it cannot be read (not a database, locked...).
pub fn file_version(path: &Path) -> Option<i64> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    conn.query_row("PRAGMA user_version", [], |r| r.get(0)).ok()
}

/// True when the file was written by a newer DealScout (its schema version is above ours).
pub fn is_from_newer_version(path: &Path) -> bool {
    file_version(path).is_some_and(|v| v > crate::db::SCHEMA_VERSION)
}

/// What the UI shows once, after a start that had to deal with a corrupted database.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Notice {
    /// The database was restored from the backup made at `at` (Unix seconds).
    Restored { at: i64 },
    /// No usable backup: the app started with an empty database.
    ResetFresh,
    /// The owner restored the backup made at `at` from the Backup card (item 96).
    RestoredByUser { at: i64 },
    /// The owner asked for a restore but the swap failed: the previous database is back.
    RestoreFailed,
}

/// Checks the database file in `data_dir` before it is opened. A corrupted one is set aside and
/// replaced by the newest good backup (or left absent, so a fresh one is created). `Err` only when
/// the corrupted file cannot be moved out of the way: opening it would fail, so the start stops with
/// a clear message instead.
pub fn prepare(data_dir: &Path, at: i64) -> Result<Option<Notice>, String> {
    let db_path = data_dir.join(DB_NAME);
    if !db_path.is_file() {
        return Ok(None);
    }
    // A database from a newer DealScout is not damaged: it is neither set aside nor replaced by a
    // backup. `Db::open` refuses it with a clear message and the file stays as it is.
    if is_from_newer_version(&db_path) {
        return Ok(None);
    }
    match health(&db_path) {
        Health::Ok => Ok(None),
        Health::Unreadable => {
            log::warn!("database integrity could not be checked; opening it as is");
            Ok(None)
        }
        Health::Corrupt => recover(data_dir, at).map(Some),
    }
}

/// Moves `from` to `to`: a few renames (a virus scan or an indexer may hold the file for a moment),
/// then copy and delete.
pub(crate) fn set_aside(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut last = None;
    for i in 0..3 {
        match fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(e) => last = Some(e),
        }
        if i < 2 {
            std::thread::sleep(std::time::Duration::from_millis(150));
        }
    }
    match fs::copy(from, to).and_then(|_| fs::remove_file(from)) {
        Ok(()) => Ok(()),
        Err(e) => Err(last.unwrap_or(e)),
    }
}

/// Makes sure a journal file of the corrupted database is no longer next to the new one: set
/// aside, else deleted, else emptied (SQLite ignores an empty journal).
pub(crate) fn clear_sidecar(from: &Path, to: &Path) -> std::io::Result<()> {
    if set_aside(from, to).is_ok() || fs::remove_file(from).is_ok() {
        return Ok(());
    }
    fs::OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(from)
        .map(|_| ())
}

fn recover(data_dir: &Path, at: i64) -> Result<Notice, String> {
    let tag = stamp(at);
    // The journal files belong to the corrupted database: they go first and must really go, or a
    // stale one could be replayed onto the restored file. Then the main file.
    for ext in ["-wal", "-shm", "-journal", ""] {
        let from = data_dir.join(format!("{DB_NAME}{ext}"));
        if !from.exists() {
            continue;
        }
        let to = data_dir.join(format!("{DB_NAME}{ext}.corrupt-{tag}"));
        let moved = if ext.is_empty() {
            set_aside(&from, &to)
        } else {
            clear_sidecar(&from, &to)
        };
        if let Err(e) = moved {
            log::error!("could not set the corrupted database aside ({DB_NAME}{ext}): {e}");
            return Err(format!(
                "O banco de dados está danificado e não foi possível separá-lo. Feche outros programas que possam estar usando a pasta de dados do DealScout e abra de novo.\n\nThe database is damaged and could not be moved out of the way ({e}). Close other programs that may be using DealScout's data folder and start again."
            ));
        }
    }
    log::error!("the database failed its integrity check; kept as {DB_NAME}.corrupt-{tag}");
    let db_path = data_dir.join(DB_NAME);
    for e in by_trust(entries(&data_dir.join(DIR_NAME)), at) {
        if health(&e.path) != Health::Ok {
            log::warn!(
                "backup {} is not usable, trying the previous one",
                backup_name_for(e.at, e.kind)
            );
            continue;
        }
        // Never restore a copy written by a newer version than this one understands.
        if is_from_newer_version(&e.path) {
            log::warn!(
                "backup {} is from a newer version, skipped",
                backup_name_for(e.at, e.kind)
            );
            continue;
        }
        let tmp = data_dir.join(format!("{DB_NAME}.restoring"));
        let copied = fs::copy(&e.path, &tmp).and_then(|_| fs::rename(&tmp, &db_path));
        match copied {
            Ok(()) => {
                log::warn!("database restored from the backup of {}", utc_stamp(e.at));
                return Ok(Notice::Restored { at: e.at });
            }
            Err(err) => {
                let _ = fs::remove_file(&tmp);
                log::error!("could not restore from a backup: {err}");
            }
        }
    }
    log::error!("no usable backup; starting with a new database");
    Ok(Notice::ResetFresh)
}

// ---------------------------------------------------------------------------------------------
// App state and commands
// ---------------------------------------------------------------------------------------------

/// Shared by the startup backup, the periodic loop and the manual button.
pub struct BackupState {
    busy: AtomicBool,
    /// The busy flag is held by a cache cleanup (`exclusive`), not by a backup.
    cleaning: AtomicBool,
    last_attempt: AtomicI64,
    failed: AtomicBool,
    notice: Mutex<Option<Notice>>,
    /// Copies to the second folder (item 96); they never use the busy flag.
    pub(crate) mirror: std::sync::Arc<crate::mirror::MirrorState>,
    /// The ids handed out by the last restore list (item 96).
    pub(crate) listed: Mutex<Vec<crate::restore::Listed>>,
    list_generation: std::sync::atomic::AtomicU64,
    /// A restore is copying its staging file (also while a copy abandoned by a timeout runs).
    pub(crate) staging_copy: std::sync::Arc<AtomicBool>,
}

/// Clears the busy flag when a backup ends, even by panic.
pub(crate) struct BusyGuard<'a>(&'a AtomicBool);
impl Drop for BusyGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupStatus {
    /// Unix seconds of the newest backup.
    pub last_backup: Option<i64>,
    pub count: usize,
    /// The last attempt failed (details only in the log).
    pub failed: bool,
    pub notice: Option<Notice>,
    /// The second folder (item 96).
    pub mirror: crate::mirror::MirrorStatus,
}

impl BackupState {
    pub fn new(notice: Option<Notice>) -> Self {
        BackupState {
            busy: AtomicBool::new(false),
            cleaning: AtomicBool::new(false),
            last_attempt: AtomicI64::new(0),
            failed: AtomicBool::new(false),
            notice: Mutex::new(notice),
            mirror: Default::default(),
            listed: Mutex::new(Vec::new()),
            list_generation: std::sync::atomic::AtomicU64::new(0),
            staging_copy: Default::default(),
        }
    }

    pub(crate) fn next_generation(&self) -> u64 {
        self.list_generation.fetch_add(1, Ordering::AcqRel) + 1
    }

    /// Takes the busy flag for a longer job (a restore); `None` when a backup or a cleanup holds it.
    pub(crate) fn try_hold(&self) -> Option<BusyGuard<'_>> {
        self.busy
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| BusyGuard(&self.busy))
    }

    /// Starts the copy to the second folder, if one is set. Never blocks and never fails.
    pub fn kick_mirror(&self, db: &Db, data_dir: &Path) {
        if let Some(root) = crate::mirror::configured(db) {
            self.mirror.kick(root, data_dir.join(DIR_NAME));
        }
    }

    /// Makes a backup. `Kind::Auto` only when one is due and the last failure is not recent; the
    /// other kinds always. `Ok(false)` = nothing to do, or another backup is running. Only
    /// automatic attempts set the failure flag and the retry wait: a failed manual or update
    /// attempt is reported to the user by its own error and must not read as "the automatic backup
    /// failed".
    pub fn run(&self, db: &Db, data_dir: &Path, at: i64, kind: Kind) -> AppResult<bool> {
        let made = self.run_local(db, data_dir, at, kind)?;
        if made {
            // After the local backup, with the busy flag already released (item 96).
            self.kick_mirror(db, data_dir);
        }
        Ok(made)
    }

    fn run_local(&self, db: &Db, data_dir: &Path, at: i64, kind: Kind) -> AppResult<bool> {
        let auto = kind == Kind::Auto;
        if self
            .busy
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return Ok(false);
        }
        let _busy = BusyGuard(&self.busy);
        let dir = data_dir.join(DIR_NAME);
        if auto {
            // Backups dated after `at` (a wrong clock when they were made) do not count; only the
            // daily ones count (a manual or update copy does not replace the daily one).
            let newest = entries(&dir)
                .into_iter()
                .filter(|e| e.kind == Kind::Auto && e.at <= at)
                .map(|e| e.at)
                .max();
            let retry_at = self.last_attempt.load(Ordering::Acquire) + RETRY_AFTER_FAILURE;
            if !needs_backup(newest, at) || (self.failed.load(Ordering::Acquire) && at < retry_at) {
                return Ok(false);
            }
        }
        if auto {
            self.last_attempt.store(at, Ordering::Release);
        }
        match create(db, &dir, at, kind) {
            Ok(_) => {
                if auto {
                    self.failed.store(false, Ordering::Release);
                }
                log::info!(
                    "database backup made ({KEEP} automatic, {KEEP_MANUAL} manual and {KEEP_UPDATE} update kept at most)"
                );
                Ok(true)
            }
            Err(e) => {
                if auto {
                    self.failed.store(true, Ordering::Release);
                }
                log::warn!("database backup failed: {e}");
                Err(e)
            }
        }
    }

    /// Runs `f` only while no backup runs, and keeps backups from starting meanwhile (they report
    /// "nothing to do" and the next tick tries again). `None` = a backup was running, `f` did not run.
    /// The cache cleanup uses it so it never rewrites the database during a backup.
    pub fn exclusive<T>(&self, f: impl FnOnce() -> T) -> Option<T> {
        if self
            .busy
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return None;
        }
        let _busy = BusyGuard(&self.busy);
        self.cleaning.store(true, Ordering::Release);
        let _cleaning = BusyGuard(&self.cleaning);
        Some(f())
    }

    /// True while a cache cleanup (not a backup) holds the busy flag.
    pub fn is_cleaning(&self) -> bool {
        self.cleaning.load(Ordering::Acquire)
    }

    pub fn status(&self, data_dir: &Path, now: i64) -> BackupStatus {
        let all = by_trust(entries(&data_dir.join(DIR_NAME)), now);
        BackupStatus {
            last_backup: all.first().map(|e| e.at),
            count: all.len(),
            failed: self.failed.load(Ordering::Acquire),
            notice: crate::guard::lock(&self.notice).clone(),
            mirror: self.mirror.status(None),
        }
    }

    pub fn dismiss_notice(&self) {
        *crate::guard::lock(&self.notice) = None;
    }
}

pub(crate) fn data_dir(app: &AppHandle) -> AppResult<PathBuf> {
    app.path().app_data_dir().map_err(internal)
}

/// An automatic backup if one is due (startup and the periodic loop). Blocking: call it off the
/// async threads. Failures are only logged and shown in the status.
pub fn auto_blocking(app: &AppHandle) {
    let (Some(db), Some(state)) = (app.try_state::<Db>(), app.try_state::<BackupState>()) else {
        return;
    };
    let Ok(dir) = data_dir(app) else { return };
    let _ = state.run(&db, &dir, now_secs(), Kind::Auto);
    // Also when nothing was due: a folder that was away gets what it missed (item 96).
    state.kick_mirror(&db, &dir);
}

/// The status with the folder of the second copy filled in.
pub(crate) fn full_status(app: &AppHandle, state: &BackupState, dir: &Path) -> BackupStatus {
    let mut s = state.status(dir, now_secs());
    s.mirror.dir = app
        .try_state::<Db>()
        .and_then(|db| crate::mirror::configured(&db))
        .map(|p| p.to_string_lossy().to_string());
    s
}

/// `auto_blocking` on the blocking pool, for async callers.
pub async fn auto(app: &AppHandle) {
    let app = app.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || auto_blocking(&app)).await;
}

pub(crate) async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> AppResult<T> + Send + 'static,
) -> AppResult<T> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(internal)?
}

#[tauri::command]
pub async fn get_backup_status(app: AppHandle) -> AppResult<BackupStatus> {
    blocking(move || {
        let state = app.state::<BackupState>();
        Ok(full_status(&app, &state, &data_dir(&app)?))
    })
    .await
}

/// Result of the "Back up now" button.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupNow {
    /// `false`: another backup was running and nothing was made.
    pub made: bool,
    /// `made` is false because a cache cleanup (not a backup) was running.
    pub cleaning: bool,
    pub status: BackupStatus,
}

/// The "Back up now" button.
#[tauri::command]
pub async fn backup_now(app: AppHandle) -> AppResult<BackupNow> {
    blocking(move || {
        let state = app.state::<BackupState>();
        let dir = data_dir(&app)?;
        let at = now_secs();
        let made = state.run(&app.state::<Db>(), &dir, at, Kind::Manual)?;
        Ok(BackupNow {
            made,
            cleaning: !made && state.is_cleaning(),
            status: full_status(&app, &state, &dir),
        })
    })
    .await
}

/// Whether a valid backup of ours, made less than `UPDATE_FRESH_SECS` ago, exists. One dated after
/// `now` (wrong clock) does not count.
fn has_fresh_backup(dir: &Path, now: i64) -> bool {
    entries(dir)
        .into_iter()
        .filter(|e| e.at <= now && now - e.at < UPDATE_FRESH_SECS)
        .any(|e| health(&e.path) == Health::Ok)
}

impl BackupState {
    /// Makes sure a recent backup exists before an update is installed (item 93): none is made
    /// when a valid one is less than an hour old. When another backup or a cache cleanup holds the
    /// busy flag, waits up to `wait` for it and looks again (the one that finished may already be
    /// the recent backup); "busy" is never taken as success. Blocking: call it off the async threads.
    pub fn ensure_recent(
        &self,
        db: &Db,
        data_dir: &Path,
        clock: &dyn Fn() -> i64,
        wait: std::time::Duration,
    ) -> AppResult<()> {
        let dir = data_dir.join(DIR_NAME);
        let start = std::time::Instant::now();
        loop {
            if has_fresh_backup(&dir, clock()) {
                return Ok(());
            }
            if self.run(db, data_dir, clock(), Kind::Update)? {
                return Ok(());
            }
            if start.elapsed() >= wait {
                return Err(internal(
                    "another backup or cleanup is still running; no backup was made",
                ));
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
    }
}

/// Backs up the database before an update is installed, unless a recent valid backup exists.
/// The front end installs only after this succeeds (or the user chose "update anyway").
#[tauri::command]
pub async fn ensure_update_backup(app: AppHandle) -> AppResult<()> {
    blocking(move || {
        let state = app.state::<BackupState>();
        let dir = data_dir(&app)?;
        state.ensure_recent(&app.state::<Db>(), &dir, &now_secs, UPDATE_WAIT)?;
        state.kick_mirror(&app.state::<Db>(), &dir);
        Ok(())
    })
    .await
}

#[tauri::command]
pub fn dismiss_backup_notice(app: AppHandle) {
    app.state::<BackupState>().dismiss_notice();
}

/// Opens the backups folder in the file manager.
#[tauri::command]
pub async fn open_backup_dir(app: AppHandle) -> AppResult<()> {
    blocking(move || {
        use tauri_plugin_opener::OpenerExt;
        let dir = data_dir(&app)?.join(DIR_NAME);
        fs::create_dir_all(&dir).map_err(internal)?;
        app.opener()
            .open_path(dir.to_string_lossy().to_string(), None::<&str>)
            .map_err(internal)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU32;

    /// A unique empty folder under the system temp dir, removed on drop.
    struct Tmp(PathBuf);
    impl Tmp {
        fn new() -> Tmp {
            static N: AtomicU32 = AtomicU32::new(0);
            let p = std::env::temp_dir().join(format!(
                "dealscout-test-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = fs::remove_dir_all(&p);
            fs::create_dir_all(&p).unwrap();
            Tmp(p)
        }
    }
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const T0: i64 = 1_797_775_503; // 2026-12-20 14:05:03 UTC
    /// A "now" after every time the tests use.
    const NOW: i64 = T0 + 100 * 86_400;

    fn db_with(path: &Path, key: &str) -> Db {
        let db = Db::open(path).unwrap();
        db.set_setting("marker", key).unwrap();
        db
    }

    fn marker(path: &Path) -> Option<String> {
        let c = Connection::open(path).ok()?;
        c.query_row("SELECT value FROM settings WHERE key='marker'", [], |r| {
            r.get(0)
        })
        .ok()
    }

    fn garbage(path: &Path) {
        fs::write(path, vec![b'x'; 4096]).unwrap();
    }

    #[test]
    fn names_are_sortable_and_round_trip() {
        assert_eq!(backup_name(T0), "dealscout-20261220-140503.db");
        assert_eq!(parse_backup_name("dealscout-20261220-140503.db"), Some(T0));
        assert_eq!(parse_backup_name(&backup_name(0)), Some(0));
        assert!(backup_name(T0) < backup_name(T0 + 1));
        assert!(backup_name(T0) < backup_name(T0 + 86_400 * 40));
    }

    #[test]
    fn only_exact_names_parse() {
        for bad in [
            "dealscout.db",
            "dealscout-20261220-140503.db.tmp",
            "dealscout-20261220-140503.db.corrupt-1",
            "dealscout-20261320-140503.db",
            "dealscout-20261220-250503.db",
            "dealscout-2026122-1405030.db",
            "dealscout-2026122a-140503.db",
            "other-20261220-140503.db",
            "",
        ] {
            assert_eq!(parse_backup_name(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_backup_is_due_after_a_day() {
        assert!(needs_backup(None, T0));
        assert!(!needs_backup(Some(T0), T0 + 3600));
        assert!(!needs_backup(Some(T0), T0 + MIN_GAP_SECS));
        assert!(needs_backup(Some(T0), T0 + MIN_GAP_SECS + 1));
        assert!(
            needs_backup(Some(T0 + 100), T0),
            "a backup dated in the future does not count"
        );
    }

    #[test]
    fn create_copies_the_data_and_keeps_only_the_last_five() {
        let t = Tmp::new();
        let db = db_with(&t.0.join(DB_NAME), "v1");
        let dir = t.0.join(DIR_NAME);
        // A stranger in the folder, and a stale temp file of ours.
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("notes.txt"), "mine").unwrap();
        fs::write(dir.join(format!("{}.tmp", backup_name(T0 - 5))), "half").unwrap();
        for i in 0..8 {
            create(&db, &dir, T0 + i * 86_400, Kind::Auto).unwrap();
        }
        let all = list(&dir);
        assert_eq!(all.len(), KEEP);
        assert_eq!(all[0].0, T0 + 7 * 86_400, "newest first");
        assert_eq!(all[KEEP - 1].0, T0 + 3 * 86_400, "the oldest three went");
        assert!(
            dir.join("notes.txt").exists(),
            "other files are never touched"
        );
        assert!(
            !dir.join(format!("{}.tmp", backup_name(T0 - 5))).exists(),
            "a stale temporary file is cleaned"
        );
        assert_eq!(health(&all[0].1), Health::Ok);
        assert_eq!(marker(&all[0].1).as_deref(), Some("v1"));
    }

    #[test]
    fn two_backups_in_one_second_keep_the_first() {
        let t = Tmp::new();
        let db = db_with(&t.0.join(DB_NAME), "v1");
        let dir = t.0.join(DIR_NAME);
        create(&db, &dir, T0, Kind::Auto).unwrap();
        db.set_setting("marker", "v2").unwrap();
        create(&db, &dir, T0, Kind::Auto).unwrap();
        assert_eq!(list(&dir).len(), 1);
        assert_eq!(marker(&list(&dir)[0].1).as_deref(), Some("v1"));
    }

    #[test]
    fn a_failed_backup_leaves_no_file_with_the_final_name() {
        let t = Tmp::new();
        let db = Db::open_in_memory().unwrap();
        // The "folder" is a file, so nothing can be created in it.
        let blocker = t.0.join(DIR_NAME);
        fs::write(&blocker, "x").unwrap();
        assert!(create(&db, &blocker, T0, Kind::Auto).is_err());
        assert!(list(&t.0).is_empty());
    }

    #[test]
    fn a_healthy_database_is_left_alone() {
        let t = Tmp::new();
        drop(db_with(&t.0.join(DB_NAME), "v1"));
        assert_eq!(prepare(&t.0, T0), Ok(None));
        assert_eq!(marker(&t.0.join(DB_NAME)).as_deref(), Some("v1"));
        // No database yet (first run): nothing to check.
        let fresh = Tmp::new();
        assert_eq!(prepare(&fresh.0, T0), Ok(None));
    }

    #[test]
    fn garbage_is_corrupt_and_a_missing_file_is_unreadable() {
        let t = Tmp::new();
        garbage(&t.0.join("bad.db"));
        assert_eq!(health(&t.0.join("bad.db")), Health::Corrupt);
        assert_eq!(health(&t.0.join("nope.db")), Health::Unreadable);
        assert!(
            !t.0.join("nope.db").exists(),
            "the check never creates a file"
        );
    }

    #[test]
    fn a_corrupted_database_is_restored_from_the_newest_good_backup() {
        let t = Tmp::new();
        let path = t.0.join(DB_NAME);
        let dir = t.0.join(DIR_NAME);
        let db = db_with(&path, "old");
        create(&db, &dir, T0, Kind::Auto).unwrap();
        db.set_setting("marker", "newer").unwrap();
        create(&db, &dir, T0 + 86_400, Kind::Auto).unwrap();
        drop(db);
        garbage(&path);
        fs::write(t.0.join("dealscout.db-wal"), "stale journal").unwrap();

        let notice = prepare(&t.0, T0 + 3 * 86_400);
        assert_eq!(notice, Ok(Some(Notice::Restored { at: T0 + 86_400 })));
        assert_eq!(marker(&path).as_deref(), Some("newer"));
        assert!(
            !t.0.join("dealscout.db-wal").exists(),
            "the old journal must not follow"
        );
        let aside: Vec<String> = fs::read_dir(&t.0)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.contains(".corrupt-"))
            .collect();
        assert!(!aside.is_empty(), "the corrupted file is kept: {aside:?}");
        assert_eq!(list(&dir).len(), 2, "the backups stay where they were");
        // The restored file opens like any other.
        assert_eq!(
            Db::open(&path)
                .unwrap()
                .get_setting("marker")
                .unwrap()
                .as_deref(),
            Some("newer")
        );
    }

    #[test]
    fn a_bad_newest_backup_is_skipped() {
        let t = Tmp::new();
        let path = t.0.join(DB_NAME);
        let dir = t.0.join(DIR_NAME);
        let db = db_with(&path, "good");
        create(&db, &dir, T0, Kind::Auto).unwrap();
        drop(db);
        // A newer backup that is itself damaged.
        garbage(&dir.join(backup_name(T0 + 86_400)));
        garbage(&path);
        assert_eq!(
            prepare(&t.0, T0 + 2 * 86_400),
            Ok(Some(Notice::Restored { at: T0 }))
        );
        assert_eq!(marker(&path).as_deref(), Some("good"));
    }

    #[test]
    fn with_no_good_backup_the_app_starts_fresh_and_keeps_the_corrupted_file() {
        let t = Tmp::new();
        let path = t.0.join(DB_NAME);
        garbage(&path);
        let dir = t.0.join(DIR_NAME);
        fs::create_dir_all(&dir).unwrap();
        garbage(&dir.join(backup_name(T0)));
        assert_eq!(prepare(&t.0, T0 + 10), Ok(Some(Notice::ResetFresh)));
        assert!(
            !path.exists(),
            "a new database is created by the normal open"
        );
        assert!(
            t.0.join(format!("{DB_NAME}.corrupt-{}", stamp(T0 + 10)))
                .exists()
        );
        assert!(Db::open(&path).is_ok());
    }

    #[test]
    fn no_backups_at_all_also_starts_fresh() {
        let t = Tmp::new();
        garbage(&t.0.join(DB_NAME));
        assert_eq!(prepare(&t.0, T0), Ok(Some(Notice::ResetFresh)));
    }

    #[test]
    fn state_backs_up_once_a_day_and_never_twice_at_once() {
        let t = Tmp::new();
        let db = db_with(&t.0.join(DB_NAME), "v1");
        let st = BackupState::new(None);
        assert!(st.run(&db, &t.0, T0, Kind::Auto).unwrap());
        assert!(
            !st.run(&db, &t.0, T0 + 3600, Kind::Auto).unwrap(),
            "not due yet"
        );
        assert!(
            st.run(&db, &t.0, T0 + 3600, Kind::Manual).unwrap(),
            "the button always works"
        );
        assert!(
            st.run(&db, &t.0, T0 + MIN_GAP_SECS + 7200, Kind::Auto)
                .unwrap()
        );
        assert_eq!(st.status(&t.0, NOW).count, 3);
        // Another backup in progress: skipped, and the flag is released afterwards.
        st.busy.store(true, Ordering::Release);
        assert!(!st.run(&db, &t.0, T0 + 9 * 86_400, Kind::Manual).unwrap());
        st.busy.store(false, Ordering::Release);
        assert!(st.run(&db, &t.0, T0 + 9 * 86_400, Kind::Manual).unwrap());
        assert!(!st.busy.load(Ordering::Acquire));
    }

    #[test]
    fn a_failure_shows_in_the_status_and_waits_before_retrying() {
        let t = Tmp::new();
        let db = Db::open_in_memory().unwrap();
        fs::write(t.0.join(DIR_NAME), "x").unwrap(); // a file where the folder should be
        let st = BackupState::new(None);
        assert!(st.run(&db, &t.0, T0, Kind::Auto).is_err());
        assert!(st.status(&t.0, NOW).failed);
        assert!(
            !st.run(&db, &t.0, T0 + 60, Kind::Auto).unwrap(),
            "too soon to retry"
        );
        assert!(
            st.run(&db, &t.0, T0 + RETRY_AFTER_FAILURE + 1, Kind::Auto)
                .is_err()
        );
    }

    #[test]
    fn the_notice_is_shown_until_dismissed() {
        let st = BackupState::new(Some(Notice::ResetFresh));
        let t = Tmp::new();
        assert_eq!(st.status(&t.0, NOW).notice, Some(Notice::ResetFresh));
        st.dismiss_notice();
        assert_eq!(st.status(&t.0, NOW).notice, None);
        let json = serde_json::to_string(&Notice::Restored { at: 5 }).unwrap();
        assert_eq!(json, r#"{"kind":"restored","at":5}"#);
        assert_eq!(
            serde_json::to_string(&Notice::ResetFresh).unwrap(),
            r#"{"kind":"resetFresh"}"#
        );
    }

    #[test]
    fn only_an_automatic_success_clears_the_automatic_failure() {
        let t = Tmp::new();
        let db = db_with(&t.0.join(DB_NAME), "v1");
        let blocker = t.0.join(DIR_NAME);
        fs::write(&blocker, "x").unwrap(); // a file where the folder should be
        let st = BackupState::new(None);
        assert!(st.run(&db, &t.0, T0, Kind::Auto).is_err());
        fs::remove_file(&blocker).unwrap();
        assert!(st.run(&db, &t.0, T0 + 1, Kind::Update).unwrap());
        assert!(st.run(&db, &t.0, T0 + 2, Kind::Manual).unwrap());
        assert!(st.status(&t.0, NOW).failed, "the daily one is still due");
        let later = T0 + RETRY_AFTER_FAILURE + 1;
        assert!(st.run(&db, &t.0, later, Kind::Auto).unwrap());
        assert!(!st.status(&t.0, NOW).failed);
    }

    #[test]
    fn manual_names_parse_and_are_told_apart() {
        let n = backup_name_for(T0, Kind::Manual);
        assert_eq!(n, "dealscout-20261220-140503-manual.db");
        assert_eq!(parse_name(&n), Some((T0, Kind::Manual)));
        assert_eq!(parse_name(&backup_name(T0)), Some((T0, Kind::Auto)));
        assert_eq!(parse_name("dealscout-20261220-140503-other.db"), None);
    }

    #[test]
    fn a_copy_that_fails_its_check_is_never_kept_and_pushes_nothing_out() {
        let t = Tmp::new();
        let db = db_with(&t.0.join(DB_NAME), "v1");
        let dir = t.0.join(DIR_NAME);
        for i in 0..KEEP as i64 {
            create(&db, &dir, T0 + i * 86_400, Kind::Auto).unwrap();
        }
        let before = list(&dir);
        for i in 0..8 {
            let r = create_checked(&db, &dir, T0 + (10 + i) * 86_400, Kind::Auto, &|_| {
                Health::Corrupt
            });
            assert!(r.is_err());
        }
        assert_eq!(list(&dir), before, "the good backups are untouched");
        assert!(
            fs::read_dir(&dir)
                .unwrap()
                .flatten()
                .all(|e| !e.file_name().to_string_lossy().ends_with(".tmp")),
            "no temporary file is left"
        );
    }

    #[test]
    fn manual_backups_keep_their_own_count_and_never_evict_the_daily_ones() {
        let t = Tmp::new();
        let db = db_with(&t.0.join(DB_NAME), "v1");
        let dir = t.0.join(DIR_NAME);
        for i in 0..KEEP as i64 {
            create(&db, &dir, T0 + i * 86_400, Kind::Auto).unwrap();
        }
        for i in 0..10 {
            create(&db, &dir, T0 + 10 * 86_400 + i, Kind::Manual).unwrap();
        }
        let all = entries(&dir);
        assert_eq!(all.iter().filter(|e| e.kind == Kind::Auto).count(), KEEP);
        assert_eq!(
            all.iter().filter(|e| e.kind == Kind::Manual).count(),
            KEEP_MANUAL
        );
        assert_eq!(
            all.iter()
                .filter(|e| e.kind == Kind::Auto)
                .map(|e| e.at)
                .min(),
            Some(T0),
            "the oldest daily copy is still there"
        );
    }

    #[test]
    fn a_manual_backup_does_not_count_as_the_daily_one() {
        let t = Tmp::new();
        let db = db_with(&t.0.join(DB_NAME), "v1");
        let st = BackupState::new(None);
        assert!(st.run(&db, &t.0, T0, Kind::Manual).unwrap());
        assert!(
            st.run(&db, &t.0, T0 + 60, Kind::Auto).unwrap(),
            "no automatic one yet, so one is due"
        );
    }

    #[test]
    fn backups_dated_in_the_future_neither_block_the_daily_one_nor_stay() {
        let t = Tmp::new();
        let db = db_with(&t.0.join(DB_NAME), "v1");
        let dir = t.0.join(DIR_NAME);
        fs::create_dir_all(&dir).unwrap();
        let future = T0 + 3 * 365 * 86_400;
        fs::copy(
            create(&db, &dir, T0 - 10 * 86_400, Kind::Auto).unwrap(),
            dir.join(backup_name(future)),
        )
        .unwrap();
        let st = BackupState::new(None);
        assert!(
            st.run(&db, &t.0, T0, Kind::Auto).unwrap(),
            "the one from the future does not count"
        );
        // Filling the folder with real ones rotates the future one out first.
        for i in 1..=KEEP as i64 {
            create(&db, &dir, T0 + i * 86_400, Kind::Auto).unwrap();
        }
        assert!(!dir.join(backup_name(future)).exists());
        assert_eq!(entries(&dir).len(), KEEP);
        // And it would be the last one tried for a restore.
        let e = by_trust(
            vec![
                Entry {
                    at: future,
                    path: PathBuf::from("f"),
                    kind: Kind::Auto,
                },
                Entry {
                    at: T0,
                    path: PathBuf::from("a"),
                    kind: Kind::Auto,
                },
            ],
            T0 + 10,
        );
        assert_eq!(e[0].at, T0);
    }

    #[test]
    fn a_failed_manual_backup_is_not_an_automatic_failure() {
        let t = Tmp::new();
        let db = Db::open_in_memory().unwrap();
        fs::write(t.0.join(DIR_NAME), "x").unwrap();
        let st = BackupState::new(None);
        assert!(st.run(&db, &t.0, T0, Kind::Manual).is_err());
        assert!(!st.status(&t.0, NOW).failed);
        // Nor does it hold back the automatic one.
        assert!(st.run(&db, &t.0, T0 + 1, Kind::Auto).is_err());
    }

    #[test]
    fn a_busy_backup_reports_that_nothing_was_made() {
        let t = Tmp::new();
        let db = db_with(&t.0.join(DB_NAME), "v1");
        let st = BackupState::new(None);
        st.busy.store(true, Ordering::Release);
        assert!(!st.run(&db, &t.0, T0, Kind::Manual).unwrap());
        assert_eq!(st.status(&t.0, NOW).count, 0);
    }

    /// A valid database with enough rows to span many pages.
    fn big_db(path: &Path) {
        let db = db_with(path, "big");
        for i in 0..60 {
            db.set_setting(&format!("pad{i}"), &"x".repeat(3000))
                .unwrap();
        }
    }

    /// Overwrites one page in the middle of the file, leaving the header and the rest valid.
    fn damage_a_page(path: &Path) {
        let mut bytes = fs::read(path).unwrap();
        let from = 4096 * 12;
        assert!(
            bytes.len() > from + 4096,
            "the database must span many pages"
        );
        bytes[from..from + 4096].fill(0xFF);
        fs::write(path, bytes).unwrap();
    }

    #[test]
    fn a_damaged_page_in_a_valid_file_is_corrupt() {
        let t = Tmp::new();
        let path = t.0.join(DB_NAME);
        big_db(&path);
        assert_eq!(health(&path), Health::Ok);
        damage_a_page(&path);
        assert_eq!(health(&path), Health::Corrupt);
        // A quick_check that answers with a problem row (not an error) is corrupt too.
        assert_eq!(
            verdict(Ok(
                "*** in database main ***\nPage 3: btreeInitPage() returns error code 11".into()
            )),
            Health::Corrupt
        );
        assert_eq!(verdict(Ok("ok".into())), Health::Ok);
        assert_eq!(
            verdict(Err(rusqlite::Error::QueryReturnedNoRows)),
            Health::Unreadable
        );
    }

    #[test]
    fn a_database_with_a_damaged_page_is_restored_from_backup() {
        let t = Tmp::new();
        let path = t.0.join(DB_NAME);
        let dir = t.0.join(DIR_NAME);
        big_db(&path);
        create(&Db::open(&path).unwrap(), &dir, T0, Kind::Auto).unwrap();
        damage_a_page(&path);
        assert_eq!(
            prepare(&t.0, T0 + 86_400),
            Ok(Some(Notice::Restored { at: T0 }))
        );
        assert_eq!(marker(&path).as_deref(), Some("big"));
        assert_eq!(health(&path), Health::Ok);
    }

    #[test]
    fn journal_files_next_to_the_corrupted_database_do_not_follow_it() {
        let t = Tmp::new();
        let path = t.0.join(DB_NAME);
        let dir = t.0.join(DIR_NAME);
        let db = db_with(&path, "good");
        create(&db, &dir, T0, Kind::Auto).unwrap();
        drop(db);
        garbage(&path);
        for ext in ["-wal", "-shm", "-journal"] {
            fs::write(t.0.join(format!("{DB_NAME}{ext}")), "stale").unwrap();
        }
        // The wal cannot be renamed (its aside name is taken by a folder): it is deleted instead.
        fs::create_dir_all(t.0.join(format!("{DB_NAME}-wal.corrupt-{}", stamp(T0 + 5)))).unwrap();
        assert_eq!(prepare(&t.0, T0 + 5), Ok(Some(Notice::Restored { at: T0 })));
        for ext in ["-wal", "-shm", "-journal"] {
            assert!(!t.0.join(format!("{DB_NAME}{ext}")).exists(), "{ext}");
        }
        assert_eq!(marker(&path).as_deref(), Some("good"));
    }

    #[test]
    fn when_the_corrupted_file_cannot_be_set_aside_the_start_reports_it() {
        let t = Tmp::new();
        let path = t.0.join(DB_NAME);
        garbage(&path);
        // The name it would be moved to is taken by a folder, so the move cannot work.
        fs::create_dir_all(t.0.join(format!("{DB_NAME}.corrupt-{}", stamp(T0)))).unwrap();
        let r = prepare(&t.0, T0);
        assert!(r.is_err(), "{r:?}");
        assert!(path.is_file(), "the damaged file is left where it was");
    }

    #[test]
    fn update_names_parse_and_have_their_own_group() {
        let n = backup_name_for(T0, Kind::Update);
        assert_eq!(n, "dealscout-20261220-140503-update.db");
        assert_eq!(parse_name(&n), Some((T0, Kind::Update)));
        assert_eq!(parse_name("dealscout-20261220-140503-update-x.db"), None);
    }

    #[test]
    fn update_backups_keep_their_own_count_and_evict_nobody_else() {
        let t = Tmp::new();
        let db = db_with(&t.0.join(DB_NAME), "v1");
        let dir = t.0.join(DIR_NAME);
        for i in 0..KEEP as i64 {
            create(&db, &dir, T0 + i * 86_400, Kind::Auto).unwrap();
        }
        for i in 0..KEEP_MANUAL as i64 {
            create(&db, &dir, T0 + 20 * 86_400 + i, Kind::Manual).unwrap();
        }
        for i in 0..10 {
            create(&db, &dir, T0 + 30 * 86_400 + i, Kind::Update).unwrap();
        }
        let all = entries(&dir);
        let n = |k| all.iter().filter(|e| e.kind == k).count();
        assert_eq!(
            (n(Kind::Auto), n(Kind::Manual), n(Kind::Update)),
            (KEEP, KEEP_MANUAL, KEEP_UPDATE)
        );
    }

    #[test]
    fn an_update_backup_is_not_the_daily_one_but_counts_for_status_and_restore() {
        let t = Tmp::new();
        let db = db_with(&t.0.join(DB_NAME), "v1");
        let st = BackupState::new(None);
        assert!(st.run(&db, &t.0, T0, Kind::Update).unwrap());
        assert!(
            st.run(&db, &t.0, T0 + 60, Kind::Auto).unwrap(),
            "no daily one yet, so one is due"
        );
        // Only an update copy in the folder: it is what a restore uses.
        let t2 = Tmp::new();
        let db2 = db_with(&t2.0.join("src.db"), "kept");
        create(&db2, &t2.0.join(DIR_NAME), T0, Kind::Update).unwrap();
        garbage(&t2.0.join(DB_NAME));
        assert_eq!(
            prepare(&t2.0, NOW).unwrap(),
            Some(Notice::Restored { at: T0 })
        );
        assert_eq!(marker(&t2.0.join(DB_NAME)).as_deref(), Some("kept"));
        assert_eq!(st.status(&t.0, NOW).count, 2);
    }

    #[test]
    fn a_failed_update_backup_is_not_an_automatic_failure() {
        let t = Tmp::new();
        let db = Db::open_in_memory().unwrap();
        fs::write(t.0.join(DIR_NAME), "x").unwrap();
        let st = BackupState::new(None);
        assert!(st.run(&db, &t.0, T0, Kind::Update).is_err());
        assert!(!st.status(&t.0, NOW).failed);
    }

    const NO_WAIT: std::time::Duration = std::time::Duration::from_millis(0);

    #[test]
    fn ensure_recent_makes_one_then_reuses_it_for_an_hour() {
        let t = Tmp::new();
        let db = db_with(&t.0.join(DB_NAME), "v1");
        let st = BackupState::new(None);
        st.ensure_recent(&db, &t.0, &|| T0, NO_WAIT).unwrap();
        let dir = t.0.join(DIR_NAME);
        assert_eq!(entries(&dir).len(), 1);
        assert_eq!(entries(&dir)[0].kind, Kind::Update);
        st.ensure_recent(&db, &t.0, &|| T0 + 3_000, NO_WAIT)
            .unwrap();
        assert_eq!(entries(&dir).len(), 1, "less than an hour: no new one");
        st.ensure_recent(&db, &t.0, &|| T0 + UPDATE_FRESH_SECS + 5, NO_WAIT)
            .unwrap();
        assert_eq!(entries(&dir).len(), 2, "older than an hour: a new one");
    }

    #[test]
    fn ensure_recent_accepts_a_recent_manual_or_daily_backup_but_not_a_damaged_one() {
        let t = Tmp::new();
        let db = db_with(&t.0.join(DB_NAME), "v1");
        let dir = t.0.join(DIR_NAME);
        let st = BackupState::new(None);
        create(&db, &dir, T0, Kind::Manual).unwrap();
        st.ensure_recent(&db, &t.0, &|| T0 + 60, NO_WAIT).unwrap();
        assert_eq!(entries(&dir).len(), 1, "the manual one is recent enough");
        // A recent file with our name that is not a database does not count.
        let t2 = Tmp::new();
        let db2 = db_with(&t2.0.join(DB_NAME), "v1");
        fs::create_dir_all(t2.0.join(DIR_NAME)).unwrap();
        garbage(&t2.0.join(DIR_NAME).join(backup_name(T0)));
        st.ensure_recent(&db2, &t2.0, &|| T0 + 60, NO_WAIT).unwrap();
        assert!(
            entries(&t2.0.join(DIR_NAME))
                .iter()
                .any(|e| e.kind == Kind::Update)
        );
    }

    #[test]
    fn ensure_recent_ignores_a_backup_dated_in_the_future() {
        let t = Tmp::new();
        let db = db_with(&t.0.join(DB_NAME), "v1");
        let dir = t.0.join(DIR_NAME);
        create(&db, &dir, T0 + 1_000, Kind::Auto).unwrap();
        BackupState::new(None)
            .ensure_recent(&db, &t.0, &|| T0, NO_WAIT)
            .unwrap();
        assert!(entries(&dir).iter().any(|e| e.kind == Kind::Update));
    }

    #[test]
    fn ensure_recent_waits_for_a_busy_backup_and_does_not_take_busy_as_success() {
        let t = Tmp::new();
        let db = db_with(&t.0.join(DB_NAME), "v1");
        let st = std::sync::Arc::new(BackupState::new(None));
        // Stays busy: it gives up with an error and nothing was made.
        st.busy.store(true, Ordering::Release);
        let r = st.ensure_recent(&db, &t.0, &|| T0, std::time::Duration::from_millis(300));
        assert!(r.is_err());
        assert!(entries(&t.0.join(DIR_NAME)).is_empty());
        // Frees up while waiting: the backup is made.
        let st2 = std::sync::Arc::clone(&st);
        let h = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(250));
            st2.busy.store(false, Ordering::Release);
        });
        st.ensure_recent(&db, &t.0, &|| T0, std::time::Duration::from_secs(10))
            .unwrap();
        h.join().unwrap();
        assert_eq!(entries(&t.0.join(DIR_NAME)).len(), 1);
    }

    /// Stamps a user_version into a file (as a newer DealScout would have).
    fn set_version(path: &Path, v: i64) {
        Connection::open(path)
            .unwrap()
            .pragma_update(None, "user_version", v)
            .unwrap();
    }

    #[test]
    fn a_database_from_a_newer_version_is_not_touched_by_prepare() {
        let t = Tmp::new();
        let path = t.0.join(DB_NAME);
        drop(db_with(&path, "new"));
        set_version(&path, crate::db::SCHEMA_VERSION + 1);
        let before = fs::read(&path).unwrap();
        // A good backup exists; it must not be restored over the newer file.
        let other = db_with(&t.0.join("o.db"), "old");
        create(&other, &t.0.join(DIR_NAME), T0, Kind::Auto).unwrap();
        assert_eq!(prepare(&t.0, NOW).unwrap(), None);
        assert_eq!(fs::read(&path).unwrap(), before);
        assert_eq!(
            fs::read_dir(&t.0).unwrap().flatten().count(),
            3,
            "no .corrupt file"
        );
    }

    #[test]
    fn recover_skips_backups_from_a_newer_version() {
        let t = Tmp::new();
        let src = t.0.join("src.db");
        let a = db_with(&src, "older-schema");
        let dir = t.0.join(DIR_NAME);
        let good = create(&a, &dir, T0, Kind::Auto).unwrap();
        let newer = create(&a, &dir, T0 + 86_400, Kind::Auto).unwrap();
        set_version(&newer, crate::db::SCHEMA_VERSION + 1);
        let _ = good;
        garbage(&t.0.join(DB_NAME));
        assert_eq!(
            prepare(&t.0, NOW).unwrap(),
            Some(Notice::Restored { at: T0 })
        );
    }
}
