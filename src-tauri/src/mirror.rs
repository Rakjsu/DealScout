//! A second folder for the backups (item 96).
//!
//! The owner can point DealScout at a folder outside the app data (a synced one, a USB drive, a
//! network share) and every good local backup is copied there too. Rules:
//!
//! * Several PCs may share the same folder: each one writes in its own subfolder
//!   `DealScout - <computer name>`, and the cleanup only ever touches that subfolder and only files
//!   with our exact name (`backup::parse_name`).
//! * The copy never disturbs the local backup or the app: it runs on its own thread, after the
//!   local backup is done and outside the `busy` flag, one at a time. A share that hangs can only
//!   hang that thread (never the daily loop, the update backup or the shutdown).
//! * A copy is built as `<name>.tmp`, checked with `quick_check`, and renamed.
//! * The folder is a personal detail: it is kept in a setting, shown on the Backup card, and never
//!   written to the log, the diagnostics or an error message. Errors carry a short reason only.

use crate::{
    backup::{self, Kind, by_trust, entries, health, now_secs},
    db::Db,
};
use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicI64, Ordering},
    },
    time::Duration,
};

/// Setting that holds the chosen folder (empty or absent: off).
pub const SETTING: &str = "backup_mirror_dir";
/// Start of the per-PC subfolder name.
pub const FOLDER_PREFIX: &str = "DealScout - ";
/// How long a check of a chosen folder may take before it counts as unreachable.
const VALIDATE_WAIT: Duration = Duration::from_secs(10);

// ---------------------------------------------------------------------------------------------
// Names
// ---------------------------------------------------------------------------------------------

/// A computer name made safe to use inside a folder name.
pub fn sanitize_pc(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .take(48)
        .collect();
    let cleaned = cleaned.trim().trim_end_matches('.').trim().to_string();
    if cleaned.is_empty() {
        "PC".into()
    } else {
        cleaned
    }
}

/// `DealScout - <computer name>` for the given name.
pub fn folder_for(pc: &str) -> String {
    format!("{FOLDER_PREFIX}{}", sanitize_pc(pc))
}

/// The subfolder of this PC (the computer name from the environment).
pub fn own_folder() -> String {
    let pc = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_default();
    folder_for(&pc)
}

/// The folder chosen by the user, if any.
pub fn configured(db: &Db) -> Option<PathBuf> {
    db.get_setting(SETTING)
        .ok()
        .flatten()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
}

// ---------------------------------------------------------------------------------------------
// Choosing the folder
// ---------------------------------------------------------------------------------------------

/// Why a folder cannot be used (the UI turns each into a sentence).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Reject {
    /// It does not exist (or cannot be reached in time).
    Missing,
    /// It is a file.
    NotFolder,
    /// It is the folder of the local backups.
    SameAsBackups,
    /// It is inside the app data folder.
    InsideData,
    /// A test file could not be written there.
    NotWritable,
}

fn canon(p: &Path) -> PathBuf {
    fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

/// Checks a folder chosen for the copies: it exists, we can write to it (a test file is written and
/// removed), and it is not the backups folder nor inside the app data folder.
pub fn validate(root: &Path, data_dir: &Path) -> Result<(), Reject> {
    let meta = fs::metadata(root).map_err(|_| Reject::Missing)?;
    if !meta.is_dir() {
        return Err(Reject::NotFolder);
    }
    let (r, d) = (canon(root), canon(data_dir));
    if r == canon(&data_dir.join(backup::DIR_NAME)) {
        return Err(Reject::SameAsBackups);
    }
    if r.starts_with(&d) {
        return Err(Reject::InsideData);
    }
    let probe = root.join(format!(".dealscout-write-test-{}", std::process::id()));
    let wrote = fs::write(&probe, b"ok").is_ok();
    let _ = fs::remove_file(&probe);
    if wrote {
        Ok(())
    } else {
        Err(Reject::NotWritable)
    }
}

/// Runs `f` on its own thread and gives up after `wait` (a dead network share can block a call for
/// minutes). The thread is left behind; it only touches its own copies of the arguments.
pub fn with_timeout<T: Send + 'static>(
    wait: Duration,
    f: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("backup-mirror-probe".into())
        .spawn(move || {
            let _ = tx.send(f());
        })
        .ok()?;
    rx.recv_timeout(wait).ok()
}

/// `validate`, but a folder that does not answer in time counts as missing.
pub fn validate_in_time(root: &Path, data_dir: &Path) -> Result<(), Reject> {
    let (r, d) = (root.to_path_buf(), data_dir.to_path_buf());
    with_timeout(VALIDATE_WAIT, move || validate(&r, &d)).unwrap_or(Err(Reject::Missing))
}

// ---------------------------------------------------------------------------------------------
// Copying
// ---------------------------------------------------------------------------------------------

/// What can go wrong with a copy. The text is a short reason with no path in it, safe for the log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MirrorError(pub String);

impl std::fmt::Display for MirrorError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

fn io_reason(e: &std::io::Error) -> MirrorError {
    MirrorError(format!("i/o error ({:?})", e.kind()))
}

/// Copies `src` into `sub` as `name`: temporary name, `quick_check`, rename.
fn copy_checked(src: &Path, sub: &Path, name: &str) -> Result<(), MirrorError> {
    let target = sub.join(name);
    let tmp = sub.join(format!("{name}.tmp"));
    let _ = fs::remove_file(&tmp);
    let copied = backup::copy_writable(src, &tmp)
        .and_then(|_| fs::OpenOptions::new().write(true).open(&tmp)?.sync_all());
    if let Err(e) = copied {
        let _ = fs::remove_file(&tmp);
        return Err(io_reason(&e));
    }
    if health(&tmp) != backup::Health::Ok {
        let _ = fs::remove_file(&tmp);
        return Err(MirrorError("the copy failed its integrity check".into()));
    }
    fs::rename(&tmp, &target).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        io_reason(&e)
    })
}

/// Brings the subfolder `sub_name` of `root` up to date with the local backups in `local`: for each
/// group, the newest local backup that is not there yet is copied; then the same limits as the local
/// folder are applied to this subfolder (and only to it). The root itself must already exist (a
/// drive that is unplugged is not recreated). Returns the number of files copied.
pub fn sync(local: &Path, root: &Path, sub_name: &str, now: i64) -> Result<usize, MirrorError> {
    if !fs::metadata(root).is_ok_and(|m| m.is_dir()) {
        return Err(MirrorError("the folder is not available".into()));
    }
    let sub = root.join(sub_name);
    fs::create_dir_all(&sub).map_err(|e| io_reason(&e))?;
    let theirs = entries(&sub);
    let mine = entries(local);
    let mut copied = 0;
    // Each group on its own: a file that cannot be copied (locked, read-only) must not keep the
    // "before update" backup from reaching the folder. The first error is reported at the end.
    let mut first_err: Option<MirrorError> = None;
    for kind in [Kind::Auto, Kind::Manual, Kind::Update] {
        let group: Vec<_> = mine.iter().filter(|e| e.kind == kind).cloned().collect();
        let Some(newest) = by_trust(group, now).into_iter().next() else {
            continue;
        };
        let have = theirs.iter().filter(|e| e.kind == kind).map(|e| e.at).max();
        if have.is_some_and(|h| h >= newest.at) {
            continue;
        }
        let Some(name) = newest
            .path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
        else {
            continue;
        };
        match copy_checked(&newest.path, &sub, &name) {
            Ok(()) => copied += 1,
            Err(e) => {
                first_err.get_or_insert(e);
            }
        }
    }
    backup::rotate(&sub, now);
    match first_err {
        Some(e) => Err(e),
        None => Ok(copied),
    }
}

// ---------------------------------------------------------------------------------------------
// State
// ---------------------------------------------------------------------------------------------

#[derive(Clone)]
struct Job {
    root: PathBuf,
    local: PathBuf,
    sub: String,
}

/// What the Backup card shows about the second folder.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MirrorStatus {
    /// The folder the user chose (shown only on the card).
    pub dir: Option<String>,
    /// This PC's subfolder inside it.
    pub folder: String,
    /// When the last copy failed (Unix seconds), `None` when the last one worked or none ran.
    pub failed_at: Option<i64>,
    /// When the last copy worked.
    pub last_ok: Option<i64>,
}

/// Shared by the threads that copy; lives inside `BackupState`.
#[derive(Default)]
pub struct MirrorState {
    busy: AtomicBool,
    again: AtomicBool,
    failed_at: AtomicI64,
    ok_at: AtomicI64,
    job: Mutex<Option<Job>>,
}

impl MirrorState {
    pub fn status(&self, dir: Option<String>) -> MirrorStatus {
        let nz = |v: i64| (v != 0).then_some(v);
        MirrorStatus {
            dir,
            folder: own_folder(),
            failed_at: nz(self.failed_at.load(Ordering::Acquire)),
            last_ok: nz(self.ok_at.load(Ordering::Acquire)),
        }
    }

    /// Whether the last copy failed (for the diagnostics).
    pub fn failed(&self) -> bool {
        self.failed_at.load(Ordering::Acquire) != 0
    }

    /// Forgets the failure and the last success (a new folder was chosen, or copying was stopped).
    pub fn reset(&self) {
        self.failed_at.store(0, Ordering::Release);
        self.ok_at.store(0, Ordering::Release);
    }

    /// Stops copying: an attempt in progress ends with its current file and does not start again.
    pub fn stop(&self) {
        *crate::guard::lock(&self.job) = None;
        self.reset();
    }

    /// Starts a copy on its own thread unless one is running; in that case the running one goes
    /// around once more when it ends. Never blocks.
    pub fn kick(self: &Arc<Self>, root: PathBuf, local: PathBuf) {
        self.kick_as(root, local, own_folder());
    }

    fn kick_as(self: &Arc<Self>, root: PathBuf, local: PathBuf, sub: String) {
        *crate::guard::lock(&self.job) = Some(Job { root, local, sub });
        // Set before trying to take the flag: a worker that is just finishing then sees it.
        self.again.store(true, Ordering::Release);
        if self
            .busy
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return;
        }
        let me = Arc::clone(self);
        if std::thread::Builder::new()
            .name("backup-mirror".into())
            .spawn(move || me.worker())
            .is_err()
        {
            self.busy.store(false, Ordering::Release);
            log::warn!("second backup folder: could not start the copy thread");
        }
    }

    fn worker(&self) {
        loop {
            self.again.store(false, Ordering::Release);
            let job = crate::guard::lock(&self.job).clone();
            if let Some(job) = job {
                self.run_job(&job);
            }
            self.busy.store(false, Ordering::Release);
            if !self.again.load(Ordering::Acquire) {
                return;
            }
            if self
                .busy
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                .is_err()
            {
                return;
            }
        }
    }

    fn run_job(&self, job: &Job) {
        let at = now_secs();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            sync(&job.local, &job.root, &job.sub, at)
        }))
        .unwrap_or_else(|_| Err(MirrorError("the copy stopped unexpectedly".into())));
        // The folder may have been changed or stopped while this ran: that result is not news.
        let still_current = crate::guard::lock(&self.job)
            .as_ref()
            .is_some_and(|j| j.root == job.root);
        if !still_current {
            return;
        }
        match result {
            Ok(n) => {
                self.failed_at.store(0, Ordering::Release);
                self.ok_at.store(at, Ordering::Release);
                if n > 0 {
                    log::info!("second backup folder: {n} copied");
                }
            }
            Err(e) => {
                self.failed_at.store(at, Ordering::Release);
                log::warn!("second backup folder: the last copy failed: {e}");
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------------------------

/// Answer of "Choose folder...".
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MirrorPick {
    /// `chosen`, `cancelled` or `rejected`.
    pub result: &'static str,
    pub reason: Option<Reject>,
    pub status: backup::BackupStatus,
}

/// "Choose folder...": the native folder picker (opened from this side, so the front end needs no
/// package and no extra permission), then the checks, then the newest backup is copied right away.
#[tauri::command]
pub async fn choose_backup_mirror(app: tauri::AppHandle) -> crate::error::AppResult<MirrorPick> {
    use tauri::Manager;
    use tauri_plugin_dialog::DialogExt;
    backup::blocking(move || {
        let state = app.state::<backup::BackupState>();
        let dir = backup::data_dir(&app)?;
        let status = |app: &tauri::AppHandle| backup::full_status(app, &state, &dir);
        let picked = app
            .dialog()
            .file()
            .set_title("DealScout")
            .blocking_pick_folder()
            .and_then(|p| p.into_path().ok());
        let Some(path) = picked else {
            return Ok(MirrorPick {
                result: "cancelled",
                reason: None,
                status: status(&app),
            });
        };
        if let Err(reason) = validate_in_time(&path, &dir) {
            return Ok(MirrorPick {
                result: "rejected",
                reason: Some(reason),
                status: status(&app),
            });
        }
        let db = app.state::<Db>();
        db.set_setting(SETTING, &path.to_string_lossy())?;
        state.mirror.reset();
        state.mirror.kick(path, dir.join(backup::DIR_NAME));
        Ok(MirrorPick {
            result: "chosen",
            reason: None,
            status: status(&app),
        })
    })
    .await
}

/// "Stop copying": forgets the folder; nothing is deleted there.
#[tauri::command]
pub async fn stop_backup_mirror(
    app: tauri::AppHandle,
) -> crate::error::AppResult<backup::BackupStatus> {
    use tauri::Manager;
    backup::blocking(move || {
        let state = app.state::<backup::BackupState>();
        app.state::<Db>().set_setting(SETTING, "")?;
        state.mirror.stop();
        Ok(backup::full_status(&app, &state, &backup::data_dir(&app)?))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU32;

    pub(crate) struct Tmp(pub PathBuf);
    impl Tmp {
        pub fn new() -> Tmp {
            static N: AtomicU32 = AtomicU32::new(0);
            let p = std::env::temp_dir().join(format!(
                "dealscout-mirror-{}-{}",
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

    fn db_with(path: &Path, marker: &str) -> Db {
        let db = Db::open(path).unwrap();
        db.set_setting("marker", marker).unwrap();
        db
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
    fn pc_names_become_safe_folder_names() {
        assert_eq!(folder_for("DESKTOP-1"), "DealScout - DESKTOP-1");
        assert_eq!(sanitize_pc("a/b\\c:d*e?f\"g<h>i|j"), "a_b_c_d_e_f_g_h_i_j");
        assert_eq!(sanitize_pc("  name. "), "name");
        assert_eq!(sanitize_pc(""), "PC");
        assert_eq!(sanitize_pc("..."), "PC");
        assert_eq!(sanitize_pc(&"x".repeat(200)).len(), 48);
        assert!(own_folder().starts_with(FOLDER_PREFIX));
    }

    #[test]
    fn a_good_backup_is_copied_into_the_pc_subfolder_and_checked() {
        let t = Tmp::new();
        let db = db_with(&t.0.join(backup::DB_NAME), "v1");
        let local = t.0.join(backup::DIR_NAME);
        backup::create(&db, &local, T0, Kind::Auto).unwrap();
        let root = t.0.join("share");
        fs::create_dir_all(&root).unwrap();
        assert_eq!(sync(&local, &root, "DealScout - A", T0).unwrap(), 1);
        let sub = root.join("DealScout - A");
        let got = entries(&sub);
        assert_eq!(got.len(), 1);
        assert_eq!(health(&got[0].path), backup::Health::Ok);
        // Nothing left over, and a second pass has nothing to do.
        assert_eq!(names(&sub).len(), 1);
        assert_eq!(sync(&local, &root, "DealScout - A", T0).unwrap(), 0);
    }

    #[test]
    fn one_group_failing_does_not_stop_the_others_from_being_copied() {
        let t = Tmp::new();
        let db = db_with(&t.0.join(backup::DB_NAME), "v1");
        let local = t.0.join(backup::DIR_NAME);
        let auto = backup::create(&db, &local, T0, Kind::Auto).unwrap();
        backup::create(&db, &local, T0, Kind::Update).unwrap();
        let root = t.0.join("share");
        let sub = root.join("DealScout - A");
        fs::create_dir_all(&sub).unwrap();
        // A directory where the temporary file must go makes the daily copy fail.
        let name = auto.file_name().unwrap().to_string_lossy().to_string();
        fs::create_dir(sub.join(format!("{name}.tmp"))).unwrap();
        assert!(sync(&local, &root, "DealScout - A", T0).is_err());
        let got = entries(&sub);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].kind, Kind::Update, "the update backup still arrived");
    }

    #[test]
    fn a_read_only_backup_is_copied_and_the_copy_is_writable() {
        let t = Tmp::new();
        let db = db_with(&t.0.join(backup::DB_NAME), "v1");
        let local = t.0.join(backup::DIR_NAME);
        let made = backup::create(&db, &local, T0, Kind::Auto).unwrap();
        let mut perm = fs::metadata(&made).unwrap().permissions();
        perm.set_readonly(true);
        fs::set_permissions(&made, perm).unwrap();
        let root = t.0.join("share");
        fs::create_dir_all(&root).unwrap();
        assert_eq!(sync(&local, &root, "DealScout - A", T0).unwrap(), 1);
        let copy = &entries(&root.join("DealScout - A"))[0].path;
        assert!(!fs::metadata(copy).unwrap().permissions().readonly());
        backup::remove_even_readonly(&made).unwrap();
    }

    #[test]
    fn two_pcs_in_one_folder_keep_to_their_own_subfolder() {
        let t = Tmp::new();
        let db = db_with(&t.0.join(backup::DB_NAME), "v1");
        let local_a = t.0.join("a");
        let local_b = t.0.join("b");
        let root = t.0.join("share");
        fs::create_dir_all(&root).unwrap();
        // PC B has files of its own in the shared folder, more than the limit.
        let sub_b = root.join("DealScout - B");
        fs::create_dir_all(&sub_b).unwrap();
        for i in 0..4 {
            backup::create(&db, &local_b, T0 + i * DAY, Kind::Manual).unwrap();
        }
        // (the limit of the group is 3, so B's local folder holds 3)
        sync(&local_b, &root, "DealScout - B", T0 + 10 * DAY).unwrap();
        let before = names(&sub_b);
        assert_eq!(before.len(), 1, "one copy of the newest manual so far");
        for i in 0..8 {
            backup::create(&db, &local_a, T0 + i * DAY, Kind::Auto).unwrap();
            sync(&local_a, &root, "DealScout - A", T0 + i * DAY).unwrap();
        }
        assert_eq!(entries(&root.join("DealScout - A")).len(), backup::KEEP);
        assert_eq!(names(&sub_b), before, "the other PC's folder is untouched");
    }

    #[test]
    fn the_cleanup_only_touches_our_exact_names_in_our_subfolder() {
        let t = Tmp::new();
        let db = db_with(&t.0.join(backup::DB_NAME), "v1");
        let local = t.0.join("local");
        let root = t.0.join("share");
        let sub = root.join("DealScout - A");
        fs::create_dir_all(&sub).unwrap();
        fs::write(sub.join("notes.txt"), "mine").unwrap();
        fs::write(sub.join("dealscout-20200101-000000.db.bak"), "mine too").unwrap();
        fs::write(sub.join("dealscout-latest.db"), "mine three").unwrap();
        // Our own stale temp file goes; a stranger's temp file stays.
        fs::write(sub.join("dealscout-20200101-000001.db.tmp"), "half").unwrap();
        fs::write(sub.join("other.tmp"), "x").unwrap();
        // A file of the same family outside the subfolder.
        fs::write(root.join("dealscout-20200101-000000.db"), "root file").unwrap();
        for i in 0..7 {
            backup::create(&db, &local, T0 + i * DAY, Kind::Auto).unwrap();
            sync(&local, &root, "DealScout - A", T0 + i * DAY).unwrap();
        }
        let left = names(&sub);
        for keep in [
            "notes.txt",
            "dealscout-20200101-000000.db.bak",
            "dealscout-latest.db",
            "other.tmp",
        ] {
            assert!(
                left.contains(&keep.to_string()),
                "{keep} must stay: {left:?}"
            );
        }
        assert!(!left.contains(&"dealscout-20200101-000001.db.tmp".to_string()));
        assert_eq!(entries(&sub).len(), backup::KEEP);
        assert!(root.join("dealscout-20200101-000000.db").exists());
    }

    #[test]
    fn what_was_missed_while_the_folder_was_away_is_copied_later() {
        let t = Tmp::new();
        let db = db_with(&t.0.join(backup::DB_NAME), "v1");
        let local = t.0.join("local");
        let root = t.0.join("share");
        backup::create(&db, &local, T0, Kind::Auto).unwrap();
        backup::create(&db, &local, T0 + DAY, Kind::Auto).unwrap();
        backup::create(&db, &local, T0 + DAY, Kind::Update).unwrap();
        // The folder is away.
        let err = sync(&local, &root, "DealScout - A", T0 + DAY).unwrap_err();
        assert!(!err.0.contains(&root.to_string_lossy().to_string()));
        assert!(!root.exists(), "an absent folder is not created");
        // It is back: the newest of each group is copied, not the older daily one.
        fs::create_dir_all(&root).unwrap();
        assert_eq!(sync(&local, &root, "DealScout - A", T0 + DAY).unwrap(), 2);
        let got = entries(&root.join("DealScout - A"));
        assert_eq!(got.len(), 2);
        assert!(got.iter().all(|e| e.at == T0 + DAY));
    }

    #[test]
    fn a_folder_is_validated_before_it_is_used() {
        let t = Tmp::new();
        let data = t.0.join("data");
        let backups = data.join(backup::DIR_NAME);
        fs::create_dir_all(&backups).unwrap();
        let file = t.0.join("a-file");
        fs::write(&file, "x").unwrap();
        let ok = t.0.join("share");
        fs::create_dir_all(&ok).unwrap();
        assert_eq!(validate(&t.0.join("nope"), &data), Err(Reject::Missing));
        assert_eq!(validate(&file, &data), Err(Reject::NotFolder));
        assert_eq!(validate(&backups, &data), Err(Reject::SameAsBackups));
        assert_eq!(validate(&data, &data), Err(Reject::InsideData));
        let inside = data.join("sub");
        fs::create_dir_all(&inside).unwrap();
        assert_eq!(validate(&inside, &data), Err(Reject::InsideData));
        assert_eq!(validate(&ok, &data), Ok(()));
        assert!(names(&ok).is_empty(), "the test file is removed");
    }

    #[test]
    fn a_failing_second_folder_does_not_affect_the_local_backup() {
        let t = Tmp::new();
        let db = db_with(&t.0.join(backup::DB_NAME), "v1");
        // The "folder" is a file: it cannot be used.
        let bad = t.0.join("not-a-folder");
        fs::write(&bad, "x").unwrap();
        db.set_setting(SETTING, &bad.to_string_lossy()).unwrap();
        let st = backup::BackupState::new(None);
        assert!(st.run(&db, &t.0, T0, Kind::Manual).unwrap());
        assert_eq!(backup::entries(&t.0.join(backup::DIR_NAME)).len(), 1);
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while !st.mirror.failed() && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(st.mirror.failed());
        let s = st.mirror.status(None);
        assert!(s.failed_at.is_some());
        assert!(
            !st.status(&t.0, T0 + 5).failed,
            "the local flag is separate"
        );
    }

    #[test]
    fn a_working_second_folder_gets_the_copy_from_the_state() {
        let t = Tmp::new();
        let db = db_with(&t.0.join(backup::DB_NAME), "v1");
        let root = t.0.join("share");
        fs::create_dir_all(&root).unwrap();
        db.set_setting(SETTING, &root.to_string_lossy()).unwrap();
        let st = backup::BackupState::new(None);
        assert!(st.run(&db, &t.0, T0, Kind::Manual).unwrap());
        let sub = root.join(own_folder());
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while entries(&sub).is_empty() && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(entries(&sub).len(), 1);
        std::thread::sleep(Duration::from_millis(100));
        assert!(st.mirror.status(None).last_ok.is_some());
        // Stopping forgets the state and deletes nothing.
        st.mirror.stop();
        assert_eq!(entries(&sub).len(), 1);
        assert_eq!(st.mirror.status(None).last_ok, None);
    }

    #[test]
    fn errors_carry_a_reason_and_never_the_folder() {
        let t = Tmp::new();
        let secret = t.0.join("MySecretFolderName");
        let e = sync(&t.0.join("local"), &secret, "DealScout - A", T0).unwrap_err();
        assert!(!e.to_string().contains("MySecretFolderName"));
        // A copy that fails its check leaves no file under the final name.
        let local = t.0.join("local");
        fs::create_dir_all(&local).unwrap();
        fs::write(local.join(backup::backup_name(T0)), vec![b'x'; 4096]).unwrap();
        let root = t.0.join("share");
        fs::create_dir_all(&root).unwrap();
        let e = sync(&local, &root, "DealScout - A", T0).unwrap_err();
        assert!(!e.to_string().contains(&root.to_string_lossy().to_string()));
        assert!(entries(&root.join("DealScout - A")).is_empty());
        assert!(names(&root.join("DealScout - A")).is_empty());
    }
}
