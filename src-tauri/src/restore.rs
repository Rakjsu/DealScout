//! Restoring a backup from the Backup card (item 96).
//!
//! The list shows the backups of this PC, of its second folder and of the other PCs' subfolders
//! (`DealScout - *`). The front end only ever holds an opaque id; the Rust side resolves it to a
//! path from the list it made itself, and still checks that the path is in a place it may read.
//!
//! The swap is split so that a power cut at any moment leaves a database to open:
//!
//! While the app runs (`stage`, the busy flag held, so no backup, cleanup or second copy starts):
//!   0. the chosen file must pass `quick_check` and not come from a newer DealScout;
//!   1. it is copied to `dealscout.db.restoring` (synced), BEFORE the safety backup, because that
//!      backup may rotate the very file chosen (the oldest of the "update" group);
//!   2. a backup of the current state is made (`Kind::Update`). If it fails, the staging copy is
//!      deleted and nothing else has changed;
//!   3. the staging copy is adjusted (this PC's second folder is kept; "quiet" first check when the
//!      backup is older than a day), checked again, and renamed `dealscout.db.restore-<at>.ready`.
//!      That rename is the commit point of the whole restore;
//!   4. the app restarts.
//!
//! On the next start, before anything opens the database (`apply_pending`):
//!   a. a `.ready` file that fails the check is deleted and the current database is not touched;
//!   b. the current database, then its `-wal`/`-shm`/`-journal`, are renamed to `*.replaced-<stamp>`
//!      (all of them or none: a failure puts back what was moved);
//!   c. the `.ready` file is renamed to `dealscout.db`; if that fails, step b is undone;
//!   d. the `*.replaced-*` files are deleted only on a LATER start that opens successfully.
//!
//! A cut before 3: no `.ready`, the database is as it was (a stale `.restoring` is deleted). Between
//! 3 and a: the `.ready` is applied on the next start. During b: the `.ready` is still there, the
//! next start redoes the swap (what is left of the old database is moved aside, a missing one is
//! simply not moved). Between b and c: no `dealscout.db` but a `.ready`: c runs. After c: the new
//! database is in place and the old one is kept aside until a later good start.

use crate::{
    backup::{
        self, BackupState, Health, Kind, Notice, entries, health, is_from_newer_version, set_aside,
        stamp,
    },
    db::Db,
    error::AppResult,
    mirror,
};
use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::Duration,
};

const STAGING: &str = "dealscout.db.restoring";
const READY_PREFIX: &str = "dealscout.db.restore-";
const READY_SUFFIX: &str = ".ready";
const REPLACED: &str = ".replaced-";
/// A backup older than this: the first check after restoring only records, it raises no alert.
const QUIET_AFTER_SECS: i64 = 86_400;
/// How long the listing waits for the second folder before showing only the local backups.
const LIST_WAIT: Duration = Duration::from_secs(20);
/// How long copying the chosen file to the local staging may take (a dead share can hang for minutes).
const COPY_WAIT: Duration = Duration::from_secs(90);
/// A prepared restore older than this is not applied any more (the owner moved on).
const READY_TTL: Duration = Duration::from_secs(3600);
/// Tries, and the pause between them, when the prepared file cannot be read at start.
const UNREADABLE_TRIES: u32 = 4;
const UNREADABLE_PAUSE: Duration = Duration::from_millis(250);

// ---------------------------------------------------------------------------------------------
// The list
// ---------------------------------------------------------------------------------------------

/// One backup the owner may restore. `id` is opaque; there is no path here.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RestoreItem {
    pub id: String,
    /// Unix seconds in the file name.
    pub at: i64,
    /// `auto`, `manual` or `update`.
    pub kind: &'static str,
    /// `here`, `mirror` (second folder of this PC) or `other` (another PC's subfolder).
    pub origin: &'static str,
    /// The subfolder name, for `other`.
    pub pc: Option<String>,
    pub bytes: u64,
    /// `ok`, `damaged` or `newer` (written by a newer DealScout).
    pub state: &'static str,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreList {
    pub items: Vec<RestoreItem>,
    /// The second folder did not answer in time or is not there; its backups are not listed.
    pub mirror_unavailable: bool,
}

/// What the listing remembers for each id it hands out.
#[derive(Debug, Clone)]
pub struct Listed {
    pub id: String,
    pub path: PathBuf,
    pub at: i64,
}

fn kind_text(k: Kind) -> &'static str {
    match k {
        Kind::Auto => "auto",
        Kind::Manual => "manual",
        Kind::Update => "update",
    }
}

struct Found {
    path: PathBuf,
    at: i64,
    kind: Kind,
    origin: &'static str,
    pc: Option<String>,
}

fn state_of(path: &Path) -> &'static str {
    if health(path) != Health::Ok {
        "damaged"
    } else if is_from_newer_version(path) {
        "newer"
    } else {
        "ok"
    }
}

fn found_in(dir: &Path, origin: &'static str, pc: Option<String>) -> Vec<Found> {
    entries(dir)
        .into_iter()
        .map(|e| Found {
            path: e.path,
            at: e.at,
            kind: e.kind,
            origin,
            pc: pc.clone(),
        })
        .collect()
}

/// The backups in the second folder: this PC's subfolder and every other `DealScout - *` one.
fn scan_mirror(root: &Path, own: &str) -> Vec<(Found, &'static str, u64)> {
    let mut out = Vec::new();
    for e in fs::read_dir(root).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if !name.starts_with(mirror::FOLDER_PREFIX) || !e.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let mine = name == own;
        let (origin, pc) = if mine {
            ("mirror", None)
        } else {
            ("other", Some(name.clone()))
        };
        for f in found_in(&e.path(), origin, pc) {
            let st = state_of(&f.path);
            let bytes = fs::metadata(&f.path).map(|m| m.len()).unwrap_or(0);
            out.push((f, st, bytes));
        }
    }
    out
}

/// Lists every backup found, newest first, and remembers the ids in `state`.
pub fn list(state: &BackupState, data_dir: &Path, mirror_root: Option<PathBuf>) -> RestoreList {
    list_with(
        state,
        data_dir,
        mirror_root,
        &mirror::own_folder(),
        LIST_WAIT,
    )
}

fn list_with(
    state: &BackupState,
    data_dir: &Path,
    mirror_root: Option<PathBuf>,
    own: &str,
    wait: Duration,
) -> RestoreList {
    let mut all: Vec<(Found, &'static str, u64)> =
        found_in(&data_dir.join(backup::DIR_NAME), "here", None)
            .into_iter()
            .map(|f| {
                let st = state_of(&f.path);
                let bytes = fs::metadata(&f.path).map(|m| m.len()).unwrap_or(0);
                (f, st, bytes)
            })
            .collect();
    let mut mirror_unavailable = false;
    if let Some(root) = mirror_root {
        let own = own.to_string();
        match mirror::with_timeout(wait, move || {
            fs::metadata(&root)
                .is_ok_and(|m| m.is_dir())
                .then(|| scan_mirror(&root, &own))
        }) {
            Some(Some(v)) => all.extend(v),
            _ => mirror_unavailable = true,
        }
    }
    all.sort_by_key(|(f, _, _)| std::cmp::Reverse((f.at, f.kind, f.origin)));
    let generation = state.next_generation();
    let mut listed = Vec::with_capacity(all.len());
    let items = all
        .into_iter()
        .enumerate()
        .map(|(i, (f, st, bytes))| {
            let id = format!("r{generation}-{i}");
            listed.push(Listed {
                id: id.clone(),
                path: f.path.clone(),
                at: f.at,
            });
            RestoreItem {
                id,
                at: f.at,
                kind: kind_text(f.kind),
                origin: f.origin,
                pc: f.pc,
                bytes,
                state: st,
            }
        })
        .collect();
    *crate::guard::lock(&state.listed) = listed;
    RestoreList {
        items,
        mirror_unavailable,
    }
}

/// True when `path` is a backup file of ours in a folder the list may have shown: the local
/// backups folder, or a `DealScout - *` subfolder directly inside the second folder.
pub fn allowed_source(path: &Path, data_dir: &Path, mirror_root: Option<&Path>) -> bool {
    let Some(name) = path.file_name().map(|n| n.to_string_lossy().to_string()) else {
        return false;
    };
    if backup::parse_name(&name).is_none() {
        return false;
    }
    let Some(parent) = path.parent() else {
        return false;
    };
    let same = |a: &Path, b: &Path| {
        fs::canonicalize(a)
            .ok()
            .zip(fs::canonicalize(b).ok())
            .is_some_and(|(x, y)| x == y)
    };
    if same(parent, &data_dir.join(backup::DIR_NAME)) {
        return true;
    }
    let Some(root) = mirror_root else {
        return false;
    };
    let sub_ok = parent
        .file_name()
        .is_some_and(|n| n.to_string_lossy().starts_with(mirror::FOLDER_PREFIX));
    sub_ok && parent.parent().is_some_and(|p| same(p, root))
}

/// The file behind an id handed out by the last listing, if it is still allowed.
pub fn resolve(
    state: &BackupState,
    id: &str,
    data_dir: &Path,
    mirror_root: Option<&Path>,
) -> Option<Listed> {
    let listed = crate::guard::lock(&state.listed)
        .iter()
        .find(|l| l.id == id)
        .cloned()?;
    allowed_source(&listed.path, data_dir, mirror_root).then_some(listed)
}

// ---------------------------------------------------------------------------------------------
// Staging (the app is running)
// ---------------------------------------------------------------------------------------------

/// How a restore request ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    /// Everything is ready; the app restarts in a moment.
    Started,
    /// A backup or a cache cleanup is running.
    Busy,
    /// A scan is running.
    ScanRunning,
    /// A price check is running.
    CheckRunning,
    /// The id is not one the list handed out.
    NotFound,
    /// The chosen backup is damaged (or cannot be read).
    Damaged,
    /// The chosen backup was written by a newer DealScout.
    Newer,
    /// The backup of the current state failed: nothing was changed.
    BackupFailed,
    /// Any other failure: nothing was changed.
    Failed,
}

fn ready_name(at: i64) -> String {
    format!("{READY_PREFIX}{at}{READY_SUFFIX}")
}

/// The `at` in a `dealscout.db.restore-<at>.ready` name.
fn parse_ready(name: &str) -> Option<i64> {
    let n = name
        .strip_prefix("dealscout.db.restore-")?
        .strip_suffix(READY_SUFFIX)?;
    if n.is_empty() || n.len() > 12 || !n.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    n.parse().ok()
}

fn ready_files(data_dir: &Path) -> Vec<(i64, PathBuf)> {
    let mut v: Vec<(i64, PathBuf)> = fs::read_dir(data_dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| Some((parse_ready(&e.file_name().to_string_lossy())?, e.path())))
        .collect();
    v.sort_by_key(|(at, p)| std::cmp::Reverse((*at, p.clone())));
    v
}

fn copy_synced(from: &Path, to: &Path) -> io::Result<()> {
    backup::copy_writable(from, to)?;
    let f = fs::OpenOptions::new().write(true).open(to)?;
    // Windows copies the date of the source too: without this an old backup would look like a
    // restore prepared long ago (`READY_TTL`) and would never be applied.
    f.set_modified(std::time::SystemTime::now())?;
    f.sync_all()
}

fn upsert(conn: &Connection, key: &str, value: &str) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [key, value],
    )
    .map(|_| ())
}

/// Adjusts the staging copy: one self-contained file; this PC's second folder kept (the backup may
/// come from another PC); the quiet marker when the backup is old.
fn adjust_staged(tmp: &Path, backup_at: i64, now: i64, mirror_dir: &str) -> Result<(), String> {
    {
        let conn = Connection::open_with_flags(tmp, OpenFlags::SQLITE_OPEN_READ_WRITE)
            .map_err(|e| e.to_string())?;
        conn.query_row("PRAGMA journal_mode=DELETE", [], |r| r.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        upsert(&conn, mirror::SETTING, mirror_dir).map_err(|e| e.to_string())?;
        if now - backup_at > QUIET_AFTER_SECS {
            upsert(&conn, crate::watch::QUIET_SETTING, "1").map_err(|e| e.to_string())?;
        }
    }
    if health(tmp) != Health::Ok {
        return Err("the staged copy failed its integrity check".into());
    }
    for ext in ["-wal", "-shm", "-journal"] {
        let side = PathBuf::from(format!("{}{ext}", tmp.display()));
        if side.exists() {
            return Err("the staged copy has a journal file".into());
        }
    }
    Ok(())
}

/// Steps 0 to 3 above. On success the busy flag is still held (the caller keeps it until the app
/// restarts). On any failure nothing outside the staging file has changed.
pub fn stage<'a>(
    db: &Db,
    state: &'a BackupState,
    data_dir: &Path,
    src: &Path,
    src_at: i64,
    now: i64,
) -> Result<backup::BusyGuard<'a>, Outcome> {
    stage_with(db, state, data_dir, src, src_at, now, COPY_WAIT)
}

/// Clears `STAGING_COPY` when the copy thread ends, however it ends.
struct StagingDone(std::sync::Arc<std::sync::atomic::AtomicBool>);
impl Drop for StagingDone {
    fn drop(&mut self) {
        self.0.store(false, std::sync::atomic::Ordering::Release);
    }
}

fn stage_with<'a>(
    db: &Db,
    state: &'a BackupState,
    data_dir: &Path,
    src: &Path,
    src_at: i64,
    now: i64,
    copy_wait: Duration,
) -> Result<backup::BusyGuard<'a>, Outcome> {
    use std::sync::atomic::Ordering;
    let tmp = data_dir.join(STAGING);
    // 1. The staging copy first (the safety backup below may rotate out the file chosen), and
    // BEFORE the busy flag: the source may sit on a dead share, and a copy that hangs must not
    // hold the flag that the update backup and the daily backup need.
    // One staging copy at a time, also while one abandoned by a timeout is still running.
    if state.staging_copy.swap(true, Ordering::AcqRel) {
        return Err(Outcome::Busy);
    }
    let done = StagingDone(state.staging_copy.clone());
    let _ = fs::remove_file(&tmp);
    let (from, to) = (src.to_path_buf(), tmp.clone());
    let copied = mirror::with_timeout(copy_wait, move || {
        let _done = done;
        copy_synced(&from, &to)
    });
    let fail = |outcome: Outcome, why: &str| {
        let _ = fs::remove_file(&tmp);
        log::warn!("restore stopped, nothing was changed: {why}");
        outcome
    };
    match copied {
        Some(Ok(())) => {}
        Some(Err(e)) => return Err(fail(Outcome::Failed, &format!("copy ({:?})", e.kind()))),
        None => {
            // The copy thread may still write the file; the next start or restore clears it.
            log::warn!("restore stopped, nothing was changed: the copy did not finish in time");
            return Err(Outcome::Failed);
        }
    }
    // 0. The checks run on the local copy.
    match health(&tmp) {
        Health::Ok => {}
        _ => return Err(fail(Outcome::Damaged, "chosen backup is damaged")),
    }
    if is_from_newer_version(&tmp) {
        return Err(fail(
            Outcome::Newer,
            "chosen backup is from a newer version",
        ));
    }
    let guard = match state.try_hold() {
        Some(g) => g,
        None => return Err(fail(Outcome::Busy, "busy")),
    };
    // 2. A backup of the current state. Failing here changes nothing.
    if let Err(e) = backup::create(db, &data_dir.join(backup::DIR_NAME), now, Kind::Update) {
        return Err(fail(
            Outcome::BackupFailed,
            &format!("backup of the current state: {e}"),
        ));
    }
    state.kick_mirror(db, data_dir);
    // 3. Adjust, check, commit.
    let mirror_dir = db
        .get_setting(mirror::SETTING)
        .ok()
        .flatten()
        .unwrap_or_default();
    if let Err(e) = adjust_staged(&tmp, src_at, now, &mirror_dir) {
        return Err(fail(Outcome::Failed, &e));
    }
    if is_from_newer_version(&tmp) {
        return Err(fail(Outcome::Newer, "staged copy is from a newer version"));
    }
    for (_, old) in ready_files(data_dir) {
        let _ = fs::remove_file(old);
    }
    if let Err(e) = fs::rename(&tmp, data_dir.join(ready_name(src_at))) {
        return Err(fail(Outcome::Failed, &format!("commit ({:?})", e.kind())));
    }
    log::info!(
        "restore ready for the backup of {}; restarting",
        crate::diag::utc_stamp(src_at)
    );
    Ok(guard)
}

// ---------------------------------------------------------------------------------------------
// The swap (at startup)
// ---------------------------------------------------------------------------------------------

/// What `apply_pending` did.
#[derive(Debug, PartialEq, Eq)]
pub struct Applied {
    pub notice: Option<Notice>,
    /// A swap happened in this run (the files set aside must stay for a later start).
    pub swapped: bool,
}

const NOTHING: Applied = Applied {
    notice: None,
    swapped: false,
};

/// Applies a restore that was committed (`.ready`) before the last exit. See the module notes.
pub fn apply_pending(data_dir: &Path, now: i64) -> Result<Applied, String> {
    apply_with(data_dir, now, &|a, b| fs::rename(a, b))
}

fn aside_name(ext: &str, tag: &str) -> String {
    format!("{}{ext}{REPLACED}{tag}", backup::DB_NAME)
}

/// The database first: a cut in the middle then never leaves it in place without its journal.
const EXTS: [&str; 4] = ["", "-wal", "-shm", "-journal"];
/// Tries to move the current database: right after the restart the old process may still hold it.
const ASIDE_TRIES: u32 = 8;
const ASIDE_PAUSE: Duration = Duration::from_millis(400);

fn set_aside_patiently(from: &Path, to: &Path) -> io::Result<()> {
    let mut last = set_aside(from, to);
    for _ in 1..ASIDE_TRIES {
        if last.is_ok() {
            break;
        }
        std::thread::sleep(ASIDE_PAUSE);
        last = set_aside(from, to);
    }
    last
}

fn apply_with(
    data_dir: &Path,
    now: i64,
    rename: &dyn Fn(&Path, &Path) -> io::Result<()>,
) -> Result<Applied, String> {
    // A staging copy left by a cut before the commit point is never used.
    let _ = fs::remove_file(data_dir.join(STAGING));
    let ready = ready_files(data_dir);
    let Some((at, path)) = ready.first().cloned() else {
        return Ok(NOTHING);
    };
    let db_path = data_dir.join(backup::DB_NAME);
    let discard = |why: &str| {
        log::error!("{why}; discarded, nothing changed");
        for (_, p) in &ready {
            let _ = fs::remove_file(p).or_else(|_| fs::remove_dir_all(p));
        }
        // A cut between the two renames of an earlier swap left no database: bring it back.
        recover_aside(data_dir);
        Ok(Applied {
            notice: Some(Notice::RestoreFailed),
            swapped: false,
        })
    };
    // Old and the current database is in place: the owner moved on, never apply it silently now.
    if db_path.exists() && ready_expired(&path) {
        return discard("a prepared restore is too old to apply");
    }
    let mut check = health(&path);
    for _ in 1..UNREADABLE_TRIES {
        if check != Health::Unreadable {
            break;
        }
        std::thread::sleep(UNREADABLE_PAUSE);
        check = health(&path);
    }
    match check {
        Health::Ok if !is_from_newer_version(&path) => {}
        // Locked for a long time: giving up beats applying it days later, over newer work.
        Health::Unreadable => return discard("the file prepared for a restore cannot be read"),
        _ => return discard("the file prepared for a restore failed its check"),
    }
    let tag = stamp(now);
    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
    let undo = |moved: &mut Vec<(PathBuf, PathBuf)>| -> bool {
        let mut all_back = true;
        while let Some((from, to)) = moved.pop() {
            if set_aside(&to, &from).is_err() {
                log::error!(
                    "could not put {} back",
                    to.display()
                        .to_string()
                        .rsplit(['\\', '/'])
                        .next()
                        .unwrap_or("")
                );
                all_back = false;
            }
        }
        all_back
    };
    for ext in EXTS {
        let from = data_dir.join(format!("{}{ext}", backup::DB_NAME));
        if !from.exists() {
            continue;
        }
        let to = data_dir.join(aside_name(ext, &tag));
        match set_aside_patiently(&from, &to) {
            Ok(()) => moved.push((from, to)),
            Err(e) => {
                log::error!("restore: could not set the current database aside ({e}); undoing");
                return finish_failed(&ready, undo(&mut moved));
            }
        }
    }
    if let Err(e) = rename(&path, &db_path) {
        log::error!("restore: could not put the restored database in place ({e}); undoing");
        return finish_failed(&ready, undo(&mut moved));
    }
    for (_, p) in ready.iter().skip(1) {
        let _ = fs::remove_file(p);
    }
    log::warn!(
        "database restored from the backup of {}",
        crate::diag::utc_stamp(at)
    );
    Ok(Applied {
        notice: Some(Notice::RestoredByUser { at }),
        swapped: true,
    })
}

/// True when a restore was committed and not applied yet.
pub fn has_pending(data_dir: &Path) -> bool {
    !ready_files(data_dir).is_empty()
}

fn ready_expired(path: &Path) -> bool {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|age| age > READY_TTL)
}

/// When there is no database but an earlier swap set one aside, puts the newest one back.
fn recover_aside(data_dir: &Path) {
    if data_dir.join(backup::DB_NAME).exists() {
        return;
    }
    let prefix = format!("{}{REPLACED}", backup::DB_NAME);
    let newest = fs::read_dir(data_dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            n.strip_prefix(&prefix)
                .filter(|t| is_stamp(t))
                .map(str::to_string)
        })
        .max();
    let Some(tag) = newest else { return };
    for ext in EXTS {
        let aside = data_dir.join(aside_name(ext, &tag));
        let back = data_dir.join(format!("{}{ext}", backup::DB_NAME));
        if aside.exists() && !back.exists() && set_aside(&aside, &back).is_err() {
            log::error!("could not put the previous database back");
        }
    }
}

fn is_stamp(tag: &str) -> bool {
    tag.len() == 15
        && tag.bytes().enumerate().all(|(i, b)| {
            if i == 8 {
                b == b'-'
            } else {
                b.is_ascii_digit()
            }
        })
}

fn finish_failed(ready: &[(i64, PathBuf)], undone: bool) -> Result<Applied, String> {
    for (_, p) in ready {
        let _ = fs::remove_file(p);
    }
    if undone {
        Ok(Applied {
            notice: Some(Notice::RestoreFailed),
            swapped: false,
        })
    } else {
        Err("Não foi possível restaurar o backup nem devolver o banco anterior. Seus arquivos antigos estão na pasta de dados do DealScout, com \".replaced-\" no nome. Feche outros programas que usem essa pasta e abra de novo.\n\nThe backup could not be restored and the previous database could not be put back. Your old files are in DealScout's data folder, with \".replaced-\" in their names. Close other programs using that folder and start again.".into())
    }
}

/// Deletes the files set aside by an earlier restore. Call it only after a start that opened the
/// database successfully and did not swap in this run.
pub fn purge_replaced(data_dir: &Path) {
    for e in fs::read_dir(data_dir).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let ours = EXTS.iter().any(|ext| {
            name.strip_prefix(&format!("{}{ext}{REPLACED}", backup::DB_NAME))
                .is_some_and(is_stamp)
        });
        if ours && e.file_type().is_ok_and(|t| t.is_file()) {
            let _ = fs::remove_file(e.path());
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------------------------

#[tauri::command]
pub async fn list_restore_points(app: tauri::AppHandle) -> AppResult<RestoreList> {
    use tauri::Manager;
    backup::blocking(move || {
        let state = app.state::<BackupState>();
        let dir = backup::data_dir(&app)?;
        let root = mirror::configured(&app.state::<Db>());
        Ok(list(&state, &dir, root))
    })
    .await
}

/// "Restore": stages the chosen backup and restarts the app. Refuses while a scan, a price check,
/// a cleanup or a backup runs.
#[tauri::command]
pub async fn restore_backup(app: tauri::AppHandle, id: String) -> AppResult<Outcome> {
    use tauri::Manager;
    backup::blocking(move || {
        if app.state::<crate::scan::ScanState>().is_running() {
            return Ok(Outcome::ScanRunning);
        }
        if app.state::<crate::watch::WatchState>().is_running() {
            return Ok(Outcome::CheckRunning);
        }
        let state = app.state::<BackupState>();
        let dir = backup::data_dir(&app)?;
        let db = app.state::<Db>();
        let root = mirror::configured(&db);
        // The check canonicalizes paths on the second folder: not without a time limit.
        let (app2, id2, dir2, root2) = (app.clone(), id.clone(), dir.clone(), root.clone());
        let resolved = mirror::with_timeout(LIST_WAIT, move || {
            let state = app2.state::<BackupState>();
            resolve(&state, &id2, &dir2, root2.as_deref())
        });
        let Some(found) = resolved else {
            return Ok(Outcome::Failed);
        };
        let Some(item) = found else {
            return Ok(Outcome::NotFound);
        };
        match stage(&db, &state, &dir, &item.path, item.at, backup::now_secs()) {
            Ok(guard) => {
                // The busy flag stays held until the process ends: nothing else may start now.
                std::mem::forget(guard);
                let handle = app.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(900));
                    handle.restart();
                });
                Ok(Outcome::Started)
            }
            Err(o) => Ok(o),
        }
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backup::{DB_NAME, DIR_NAME};
    use std::sync::atomic::{AtomicU32, Ordering};

    struct Tmp(PathBuf);
    impl Tmp {
        fn new() -> Tmp {
            static N: AtomicU32 = AtomicU32::new(0);
            let p = std::env::temp_dir().join(format!(
                "dealscout-restore-{}-{}",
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

    const T0: i64 = 1_797_775_503;
    const DAY: i64 = 86_400;
    const NOW: i64 = T0 + 100 * DAY;

    fn marker(path: &Path) -> Option<String> {
        let c = Connection::open(path).ok()?;
        c.query_row("SELECT value FROM settings WHERE key='marker'", [], |r| {
            r.get(0)
        })
        .ok()
    }
    fn setting(path: &Path, key: &str) -> Option<String> {
        let c = Connection::open(path).ok()?;
        c.query_row("SELECT value FROM settings WHERE key=?1", [key], |r| {
            r.get(0)
        })
        .ok()
    }
    fn garbage(path: &Path) {
        fs::write(path, vec![b'x'; 4096]).unwrap();
    }

    /// A data folder whose database says "now" and that holds one backup saying "old".
    fn setup(t: &Tmp, backup_at: i64) -> (Db, PathBuf) {
        let path = t.0.join(DB_NAME);
        let db = Db::open(&path).unwrap();
        db.set_setting("marker", "old").unwrap();
        let dir = t.0.join(DIR_NAME);
        let made = backup::create(&db, &dir, backup_at, Kind::Manual).unwrap();
        db.set_setting("marker", "now").unwrap();
        (db, made)
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        v.sort();
        v
    }

    #[test]
    fn a_complete_restore_swaps_the_data_and_keeps_the_old_state_aside() {
        let t = Tmp::new();
        let (db, made) = setup(&t, NOW - 3600);
        let st = BackupState::new(None);
        let guard = stage(&db, &st, &t.0, &made, NOW - 3600, NOW).ok().unwrap();
        drop(guard);
        // Committed: one ready file, no staging file, and the current state was backed up first.
        assert_eq!(ready_files(&t.0).len(), 1);
        assert!(!t.0.join(STAGING).exists());
        let saved = entries(&t.0.join(DIR_NAME));
        let update = saved.iter().find(|e| e.kind == Kind::Update).unwrap();
        assert_eq!(marker(&update.path).as_deref(), Some("now"));
        // The app has not restarted yet: the current database is as it was.
        assert_eq!(marker(&t.0.join(DB_NAME)).as_deref(), Some("now"));
        drop(db);
        fs::write(t.0.join("dealscout.db-wal"), "").unwrap();
        // Next start.
        let applied = apply_pending(&t.0, NOW + 60).unwrap();
        assert_eq!(
            applied,
            Applied {
                notice: Some(Notice::RestoredByUser { at: NOW - 3600 }),
                swapped: true
            }
        );
        assert_eq!(marker(&t.0.join(DB_NAME)).as_deref(), Some("old"));
        assert!(ready_files(&t.0).is_empty());
        let n = names(&t.0);
        assert!(
            n.iter().any(|x| x.starts_with("dealscout.db.replaced-")),
            "{n:?}"
        );
        assert!(
            n.iter()
                .any(|x| x.starts_with("dealscout.db-wal.replaced-")),
            "{n:?}"
        );
        assert!(!t.0.join("dealscout.db-wal").exists());
        // The restored database opens like any other, and the quiet marker is absent (fresh backup).
        let re = Db::open(&t.0.join(DB_NAME)).unwrap();
        assert_eq!(re.get_setting("marker").unwrap().as_deref(), Some("old"));
        assert_eq!(re.get_setting(crate::watch::QUIET_SETTING).unwrap(), None);
        drop(re);
        // The set-aside files go on a LATER good start, not on the one that swapped.
        assert!(apply_pending(&t.0, NOW + 120).unwrap().notice.is_none());
        purge_replaced(&t.0);
        assert!(!names(&t.0).iter().any(|x| x.contains(".replaced-")));
        // Backups are untouched.
        assert!(entries(&t.0.join(DIR_NAME)).len() >= 2);
    }

    #[test]
    fn a_backup_file_with_an_old_date_is_still_applied() {
        // Windows keeps the date of the source on the copy: it must not count as an expired restore.
        let t = Tmp::new();
        let (db, made) = setup(&t, NOW - 9 * DAY);
        let old = std::time::SystemTime::now() - Duration::from_secs(9 * 86_400);
        let f = fs::OpenOptions::new().write(true).open(&made).unwrap();
        f.set_modified(old).unwrap();
        drop(f);
        let copy = t.0.join("copy.db");
        copy_synced(&made, &copy).unwrap();
        assert!(!ready_expired(&copy));
        let st = BackupState::new(None);
        drop(
            stage(&db, &st, &t.0, &made, NOW - 9 * DAY, NOW)
                .ok()
                .unwrap(),
        );
        drop(db);
        assert!(apply_pending(&t.0, NOW).unwrap().swapped);
        assert_eq!(marker(&t.0.join(DB_NAME)).as_deref(), Some("old"));
    }

    #[test]
    fn the_database_is_moved_before_its_journal() {
        // A cut in the middle must never leave the database in place without its journal.
        assert_eq!(EXTS[0], "");
        let t = Tmp::new();
        let (db, made) = setup(&t, NOW - 3600);
        let st = BackupState::new(None);
        drop(stage(&db, &st, &t.0, &made, NOW - 3600, NOW).ok().unwrap());
        drop(db);
        // The cut: the database is already aside, its journal still beside the empty place.
        let tag = stamp(NOW);
        fs::rename(t.0.join(DB_NAME), t.0.join(aside_name("", &tag))).unwrap();
        fs::write(t.0.join("dealscout.db-journal"), "left behind").unwrap();
        assert!(apply_pending(&t.0, NOW + 5).unwrap().swapped);
        assert_eq!(marker(&t.0.join(DB_NAME)).as_deref(), Some("old"));
        assert!(!t.0.join("dealscout.db-journal").exists());
        assert_eq!(
            marker(&t.0.join(aside_name("", &tag))).as_deref(),
            Some("now")
        );
    }

    #[test]
    fn an_old_backup_makes_the_first_check_quiet() {
        let t = Tmp::new();
        let (db, made) = setup(&t, NOW - 3 * DAY);
        let st = BackupState::new(None);
        drop(
            stage(&db, &st, &t.0, &made, NOW - 3 * DAY, NOW)
                .ok()
                .unwrap(),
        );
        drop(db);
        apply_pending(&t.0, NOW + 5).unwrap();
        assert_eq!(
            setting(&t.0.join(DB_NAME), crate::watch::QUIET_SETTING).as_deref(),
            Some("1")
        );
        assert_eq!(marker(&t.0.join(DB_NAME)).as_deref(), Some("old"));
    }

    #[test]
    fn this_pcs_second_folder_survives_a_restore_from_another_pc() {
        let t = Tmp::new();
        let path = t.0.join(DB_NAME);
        let db = Db::open(&path).unwrap();
        db.set_setting(mirror::SETTING, "THEIR-FOLDER").unwrap();
        let made = backup::create(&db, &t.0.join(DIR_NAME), NOW - 60, Kind::Auto).unwrap();
        db.set_setting(mirror::SETTING, "OUR-FOLDER").unwrap();
        let st = BackupState::new(None);
        drop(stage(&db, &st, &t.0, &made, NOW - 60, NOW).ok().unwrap());
        drop(db);
        apply_pending(&t.0, NOW + 5).unwrap();
        assert_eq!(
            setting(&path, mirror::SETTING).as_deref(),
            Some("OUR-FOLDER")
        );
        // And when this PC had none, the other PC's folder is not adopted.
        let t2 = Tmp::new();
        let db = Db::open(&t2.0.join(DB_NAME)).unwrap();
        db.set_setting(mirror::SETTING, "THEIR-FOLDER").unwrap();
        let made = backup::create(&db, &t2.0.join(DIR_NAME), NOW - 60, Kind::Auto).unwrap();
        db.set_setting(mirror::SETTING, "").unwrap();
        drop(
            stage(&db, &st_new(), &t2.0, &made, NOW - 60, NOW)
                .ok()
                .unwrap(),
        );
        drop(db);
        apply_pending(&t2.0, NOW + 5).unwrap();
        assert_eq!(
            setting(&t2.0.join(DB_NAME), mirror::SETTING).as_deref(),
            Some("")
        );
    }
    fn st_new() -> BackupState {
        BackupState::new(None)
    }

    #[test]
    fn a_cut_before_the_commit_leaves_the_database_alone() {
        let t = Tmp::new();
        let (db, _made) = setup(&t, NOW - 60);
        drop(db);
        // Power went while the staging copy was being written.
        fs::write(t.0.join(STAGING), "half a database").unwrap();
        let applied = apply_pending(&t.0, NOW).unwrap();
        assert_eq!(applied, NOTHING);
        assert!(
            !t.0.join(STAGING).exists(),
            "a stale staging file is removed"
        );
        assert_eq!(marker(&t.0.join(DB_NAME)).as_deref(), Some("now"));
    }

    #[test]
    fn a_failed_safety_backup_stops_everything_and_changes_nothing() {
        let t = Tmp::new();
        let (db, made) = setup(&t, NOW - 60);
        // The backups folder cannot take a new file (a file stands where its temp name goes).
        let st = BackupState::new(None);
        let victim = t.0.join(DIR_NAME).join(format!(
            "{}.tmp",
            backup::backup_name_for(NOW, Kind::Update)
        ));
        fs::create_dir_all(&victim).unwrap(); // a directory with that name: the backup cannot be written
        let r = stage(&db, &st, &t.0, &made, NOW - 60, NOW);
        assert_eq!(r.err(), Some(Outcome::BackupFailed));
        assert!(!t.0.join(STAGING).exists());
        assert!(ready_files(&t.0).is_empty());
        assert_eq!(marker(&t.0.join(DB_NAME)).as_deref(), Some("now"));
    }

    #[test]
    fn a_cut_in_the_middle_of_the_swap_is_finished_by_the_next_start() {
        let t = Tmp::new();
        let (db, made) = setup(&t, NOW - 60);
        let st = BackupState::new(None);
        drop(stage(&db, &st, &t.0, &made, NOW - 60, NOW).ok().unwrap());
        drop(db);
        // Cut after the old files were set aside but before the new one was moved in.
        let aside = t.0.join(aside_name("", "20200101-000000"));
        fs::rename(t.0.join(DB_NAME), &aside).unwrap();
        assert!(!t.0.join(DB_NAME).exists());
        let applied = apply_pending(&t.0, NOW + 10).unwrap();
        assert!(applied.swapped);
        assert_eq!(marker(&t.0.join(DB_NAME)).as_deref(), Some("old"));
        assert!(aside.exists(), "the first set-aside copy is still there");
        // Cut after the first file moved but before the main one (a sidecar is already gone).
        let t = Tmp::new();
        let (db, made) = setup(&t, NOW - 60);
        let st = BackupState::new(None);
        drop(stage(&db, &st, &t.0, &made, NOW - 60, NOW).ok().unwrap());
        drop(db);
        fs::write(t.0.join("dealscout.db-wal.replaced-20200101-000000"), "w").unwrap();
        let applied = apply_pending(&t.0, NOW + 10).unwrap();
        assert!(applied.swapped);
        assert_eq!(marker(&t.0.join(DB_NAME)).as_deref(), Some("old"));
    }

    #[test]
    fn a_cut_after_the_swap_opens_the_new_database_and_keeps_the_old_one_aside() {
        let t = Tmp::new();
        let (db, made) = setup(&t, NOW - 60);
        let st = BackupState::new(None);
        drop(stage(&db, &st, &t.0, &made, NOW - 60, NOW).ok().unwrap());
        drop(db);
        assert!(apply_pending(&t.0, NOW + 10).unwrap().swapped);
        // The app is killed right here; the next start finds nothing to apply, and the files set
        // aside are deleted only now that a start has gone through.
        let again = apply_pending(&t.0, NOW + 20).unwrap();
        assert_eq!(again, NOTHING);
        assert_eq!(marker(&t.0.join(DB_NAME)).as_deref(), Some("old"));
        assert!(names(&t.0).iter().any(|x| x.contains(".replaced-")));
        purge_replaced(&t.0);
        assert!(!names(&t.0).iter().any(|x| x.contains(".replaced-")));
        assert!(Db::open(&t.0.join(DB_NAME)).is_ok());
    }

    #[test]
    fn an_unreadable_ready_file_is_discarded_not_kept_armed() {
        let t = Tmp::new();
        let (db, _made) = setup(&t, NOW - 60);
        drop(db);
        // A directory with the ready name cannot be opened as a database: "unreadable".
        fs::create_dir(t.0.join(ready_name(NOW - 60))).unwrap();
        let applied = apply_pending(&t.0, NOW).unwrap();
        assert_eq!(applied.notice, Some(Notice::RestoreFailed));
        assert!(!applied.swapped);
        assert!(
            !has_pending(&t.0),
            "it must not stay armed for a later start"
        );
        assert_eq!(marker(&t.0.join(DB_NAME)).as_deref(), Some("now"));
    }

    #[test]
    fn an_unreadable_ready_file_after_a_cut_brings_the_old_database_back() {
        let t = Tmp::new();
        let (db, _made) = setup(&t, NOW - 60);
        drop(db);
        // Cut between the two renames: the database is only the file set aside.
        fs::rename(
            t.0.join(DB_NAME),
            t.0.join(aside_name("", "20200101-000000")),
        )
        .unwrap();
        fs::create_dir(t.0.join(ready_name(NOW - 60))).unwrap();
        let applied = apply_pending(&t.0, NOW).unwrap();
        assert_eq!(applied.notice, Some(Notice::RestoreFailed));
        assert_eq!(marker(&t.0.join(DB_NAME)).as_deref(), Some("now"));
    }

    #[test]
    fn an_old_ready_file_is_not_applied_over_a_database_in_use() {
        let t = Tmp::new();
        let (db, made) = setup(&t, NOW - 60);
        let st = BackupState::new(None);
        drop(stage(&db, &st, &t.0, &made, NOW - 60, NOW).ok().unwrap());
        drop(db);
        let (_, ready) = ready_files(&t.0).remove(0);
        let old = std::time::SystemTime::now() - Duration::from_secs(3 * 3600);
        fs::File::options()
            .write(true)
            .open(&ready)
            .unwrap()
            .set_modified(old)
            .unwrap();
        let applied = apply_pending(&t.0, NOW + 10).unwrap();
        assert_eq!(applied.notice, Some(Notice::RestoreFailed));
        assert!(!applied.swapped && !has_pending(&t.0));
        assert_eq!(marker(&t.0.join(DB_NAME)).as_deref(), Some("now"));
    }

    #[test]
    fn a_read_only_backup_can_still_be_restored() {
        let t = Tmp::new();
        let (db, made) = setup(&t, NOW - 60);
        let mut perm = fs::metadata(&made).unwrap().permissions();
        perm.set_readonly(true);
        fs::set_permissions(&made, perm).unwrap();
        let st = BackupState::new(None);
        let r = stage(&db, &st, &t.0, &made, NOW - 60, NOW);
        assert!(r.is_ok());
        drop(r);
        assert_eq!(ready_files(&t.0).len(), 1);
        // The old read-only file is also removable by the rotation helper.
        backup::remove_even_readonly(&made).unwrap();
        assert!(!made.exists());
    }

    #[test]
    fn a_hung_source_does_not_hold_the_busy_flag() {
        let t = Tmp::new();
        let (db, _made) = setup(&t, NOW - 60);
        let st = BackupState::new(None);
        // A source that does not exist stands for a share that fails: nothing is held afterwards.
        let r = stage_with(
            &db,
            &st,
            &t.0,
            &t.0.join("missing.db"),
            NOW,
            NOW,
            Duration::from_secs(5),
        );
        assert!(matches!(r, Err(Outcome::Failed)));
        assert!(st.try_hold().is_some(), "the busy flag is free");
    }

    #[test]
    fn a_torn_ready_file_is_discarded_and_the_current_database_stays() {
        let t = Tmp::new();
        let (db, _made) = setup(&t, NOW - 60);
        drop(db);
        garbage(&t.0.join(ready_name(NOW - 60)));
        let applied = apply_pending(&t.0, NOW).unwrap();
        assert_eq!(applied.notice, Some(Notice::RestoreFailed));
        assert!(!applied.swapped);
        assert!(ready_files(&t.0).is_empty());
        assert_eq!(marker(&t.0.join(DB_NAME)).as_deref(), Some("now"));
        assert!(!names(&t.0).iter().any(|x| x.contains(".replaced-")));
    }

    #[test]
    fn a_swap_that_fails_puts_the_previous_database_back() {
        let t = Tmp::new();
        let (db, made) = setup(&t, NOW - 60);
        let st = BackupState::new(None);
        drop(stage(&db, &st, &t.0, &made, NOW - 60, NOW).ok().unwrap());
        drop(db);
        fs::write(t.0.join("dealscout.db-wal"), "").unwrap();
        // The move of the ready file onto dealscout.db fails.
        let fail = |_: &Path, _: &Path| Err(io::Error::other("locked"));
        let applied = apply_with(&t.0, NOW + 10, &fail).unwrap();
        assert_eq!(applied.notice, Some(Notice::RestoreFailed));
        assert!(!applied.swapped);
        assert_eq!(marker(&t.0.join(DB_NAME)).as_deref(), Some("now"));
        assert!(
            t.0.join("dealscout.db-wal").exists(),
            "the sidecar came back too"
        );
        assert!(!names(&t.0).iter().any(|x| x.contains(".replaced-")));
        assert!(ready_files(&t.0).is_empty(), "no endless retry");
    }

    #[test]
    fn a_damaged_or_newer_backup_is_refused() {
        let t = Tmp::new();
        let (db, made) = setup(&t, NOW - 60);
        let st = BackupState::new(None);
        let bad =
            t.0.join(DIR_NAME)
                .join(backup::backup_name_for(NOW - 30, Kind::Auto));
        garbage(&bad);
        assert_eq!(
            stage(&db, &st, &t.0, &bad, NOW - 30, NOW).err(),
            Some(Outcome::Damaged)
        );
        let newer =
            t.0.join(DIR_NAME)
                .join(backup::backup_name_for(NOW - 20, Kind::Auto));
        fs::copy(&made, &newer).unwrap();
        Connection::open(&newer)
            .unwrap()
            .pragma_update(None, "user_version", crate::db::SCHEMA_VERSION + 1)
            .unwrap();
        assert_eq!(
            stage(&db, &st, &t.0, &newer, NOW - 20, NOW).err(),
            Some(Outcome::Newer)
        );
        assert!(ready_files(&t.0).is_empty());
        assert!(!t.0.join(STAGING).exists());
        assert_eq!(marker(&t.0.join(DB_NAME)).as_deref(), Some("now"));
    }

    #[test]
    fn restoring_waits_while_a_backup_or_cleanup_holds_the_flag() {
        let t = Tmp::new();
        let (db, made) = setup(&t, NOW - 60);
        let st = BackupState::new(None);
        let held = st.try_hold().unwrap();
        assert_eq!(
            stage(&db, &st, &t.0, &made, NOW - 60, NOW).err(),
            Some(Outcome::Busy)
        );
        drop(held);
        assert!(stage(&db, &st, &t.0, &made, NOW - 60, NOW).is_ok());
    }

    #[test]
    fn the_source_may_be_the_oldest_of_its_group_and_still_be_restored() {
        let t = Tmp::new();
        let path = t.0.join(DB_NAME);
        let db = Db::open(&path).unwrap();
        db.set_setting("marker", "oldest").unwrap();
        let dir = t.0.join(DIR_NAME);
        let oldest = backup::create(&db, &dir, NOW - 3 * DAY, Kind::Update).unwrap();
        for i in 0..2 {
            backup::create(&db, &dir, NOW - 2 * DAY + i, Kind::Update).unwrap();
        }
        db.set_setting("marker", "now").unwrap();
        let st = BackupState::new(None);
        // The safety backup is the fourth "update" copy: the oldest is rotated out, but was already staged.
        drop(
            stage(&db, &st, &t.0, &oldest, NOW - 3 * DAY, NOW)
                .ok()
                .unwrap(),
        );
        assert!(!oldest.exists());
        drop(db);
        apply_pending(&t.0, NOW + 1).unwrap();
        assert_eq!(marker(&path).as_deref(), Some("oldest"));
    }

    #[test]
    fn the_list_has_ids_not_paths_and_marks_the_unusable() {
        let t = Tmp::new();
        let (_db, _made) = setup(&t, NOW - 3 * DAY);
        let dir = t.0.join(DIR_NAME);
        garbage(&dir.join(backup::backup_name_for(NOW - 2 * DAY, Kind::Auto)));
        let (newer_src, _) = (
            dir.join(backup::backup_name_for(NOW - DAY, Kind::Update)),
            (),
        );
        fs::copy(
            entries(&dir)
                .iter()
                .find(|e| e.kind == Kind::Manual)
                .unwrap()
                .path
                .clone(),
            &newer_src,
        )
        .unwrap();
        Connection::open(&newer_src)
            .unwrap()
            .pragma_update(None, "user_version", crate::db::SCHEMA_VERSION + 1)
            .unwrap();
        let st = BackupState::new(None);
        let l = list_with(&st, &t.0, None, "DealScout - ME", Duration::from_secs(5));
        assert_eq!(l.items.len(), 3);
        assert!(!l.mirror_unavailable);
        assert_eq!(
            l.items.iter().map(|i| i.at).collect::<Vec<_>>(),
            vec![NOW - DAY, NOW - 2 * DAY, NOW - 3 * DAY]
        );
        let states: Vec<_> = l.items.iter().map(|i| i.state).collect();
        assert_eq!(states, vec!["newer", "damaged", "ok"]);
        assert!(l.items.iter().all(|i| i.origin == "here" && i.bytes > 0));
        let json = serde_json::to_string(&l).unwrap();
        assert!(
            !json.contains(&t.0.to_string_lossy().replace('\\', "\\\\")),
            "no path in the answer"
        );
        assert!(!json.contains("dealscout-2"), "no file name either");
    }

    #[test]
    fn the_list_finds_the_second_folder_and_the_other_pcs() {
        let t = Tmp::new();
        let (db, made) = setup(&t, NOW - 3 * DAY);
        let root = t.0.join("share");
        let me = "DealScout - ME";
        mirror::sync(&t.0.join(DIR_NAME), &root, me, NOW).unwrap_err(); // the root is not there yet
        fs::create_dir_all(&root).unwrap();
        mirror::sync(&t.0.join(DIR_NAME), &root, me, NOW).unwrap();
        // Another PC wrote a backup of its own, and there is an unrelated folder.
        let other = root.join("DealScout - OTHER");
        fs::create_dir_all(&other).unwrap();
        fs::copy(
            &made,
            other.join(backup::backup_name_for(NOW - DAY, Kind::Auto)),
        )
        .unwrap();
        fs::create_dir_all(root.join("Photos")).unwrap();
        fs::copy(
            &made,
            root.join("Photos")
                .join(backup::backup_name_for(NOW - 5, Kind::Auto)),
        )
        .unwrap();
        let st = BackupState::new(None);
        let l = list_with(&st, &t.0, Some(root.clone()), me, Duration::from_secs(5));
        let got: Vec<(&str, Option<&str>)> = l
            .items
            .iter()
            .map(|i| (i.origin, i.pc.as_deref()))
            .collect();
        assert_eq!(
            got,
            vec![
                ("other", Some("DealScout - OTHER")),
                ("mirror", None),
                ("here", None)
            ]
        );
        // A missing second folder: the local ones are listed and the card is told.
        let l = list_with(
            &st,
            &t.0,
            Some(t.0.join("gone")),
            me,
            Duration::from_secs(5),
        );
        assert!(l.mirror_unavailable);
        assert_eq!(l.items.len(), 1);
        // A restore from another PC's subfolder is allowed, from "Photos" it is not.
        let l = list_with(&st, &t.0, Some(root.clone()), me, Duration::from_secs(5));
        let other_id = l
            .items
            .iter()
            .find(|i| i.origin == "other")
            .unwrap()
            .id
            .clone();
        assert!(resolve(&st, &other_id, &t.0, Some(&root)).is_some());
        drop(db);
    }

    #[test]
    fn an_unknown_id_or_a_forged_path_is_refused() {
        let t = Tmp::new();
        let (_db, made) = setup(&t, NOW - 60);
        let st = BackupState::new(None);
        let l = list_with(&st, &t.0, None, "DealScout - ME", Duration::from_secs(5));
        let good = l.items[0].id.clone();
        assert!(resolve(&st, &good, &t.0, None).is_some());
        for bad in [
            "".to_string(),
            "r0-99".to_string(),
            "r99-0".to_string(),
            made.to_string_lossy().to_string(),
            t.0.join(DB_NAME).to_string_lossy().to_string(),
            "../dealscout.db".to_string(),
        ] {
            assert!(resolve(&st, &bad, &t.0, None).is_none(), "{bad}");
        }
        // Even a path that got into the list is refused outside the allowed folders.
        assert!(!allowed_source(&t.0.join(DB_NAME), &t.0, None));
        assert!(!allowed_source(
            &t.0.join("dealscout-20261220-140503.db"),
            &t.0,
            None
        ));
        let elsewhere = t.0.join("elsewhere");
        fs::create_dir_all(&elsewhere).unwrap();
        assert!(!allowed_source(
            &elsewhere.join("dealscout-20261220-140503.db"),
            &t.0,
            Some(&t.0.join("share"))
        ));
        assert!(allowed_source(&made, &t.0, None));
        // A new listing invalidates the old ids.
        let _ = list_with(&st, &t.0, None, "DealScout - ME", Duration::from_secs(5));
        assert!(resolve(&st, &good, &t.0, None).is_none());
    }

    #[test]
    fn ready_names_round_trip_and_only_ours_parse() {
        assert_eq!(parse_ready(&ready_name(T0)), Some(T0));
        for bad in [
            "dealscout.db.restore-.ready",
            "dealscout.db.restore-1a.ready",
            "dealscout.db.restore-1",
            "dealscout.db.restoring",
            "x.ready",
        ] {
            assert_eq!(parse_ready(bad), None, "{bad}");
        }
    }
}
