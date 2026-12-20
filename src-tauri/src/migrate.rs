//! One-time move from the first identifier (`com.dealscout.app`, which Tauri advises against:
//! `.app` clashes with macOS bundles) to the current one. Copies, never moves: the old folders
//! stay as a backup. Runs before Tauri starts, so the database and the WebView storage (language
//! and list filters) are not open yet.

use std::fs;
use std::io;
use std::path::Path;

pub const OLD_ID: &str = "com.dealscout.app";
const DB_FILES: [&str; 3] = ["dealscout.db", "dealscout.db-wal", "dealscout.db-shm"];
/// Where WebView2 keeps localStorage, under the app's local data folder.
const WEB_STORAGE: [&str; 3] = ["EBWebView", "Default", "Local Storage"];

/// Copies the database from `old` to `new` (roaming data folders) unless `new` already has one.
pub fn copy_db(old: &Path, new: &Path) -> io::Result<bool> {
    if new.join(DB_FILES[0]).exists() || !old.join(DB_FILES[0]).is_file() {
        return Ok(false);
    }
    fs::create_dir_all(new)?;
    // The journal files first and the database last, under a temporary name: the database is the
    // "done" marker, so a failure anywhere leaves no marker and the next start tries again.
    for f in DB_FILES.iter().skip(1) {
        let src = old.join(f);
        if src.is_file() {
            fs::copy(&src, new.join(f))?;
        }
    }
    let tmp = new.join("dealscout.db.migrating");
    fs::copy(old.join(DB_FILES[0]), &tmp)?;
    fs::rename(&tmp, new.join(DB_FILES[0]))?;
    Ok(true)
}

/// Copies the WebView localStorage from `old` to `new` (local data folders) unless `new` has it.
pub fn copy_web_storage(old: &Path, new: &Path) -> io::Result<bool> {
    let rel: std::path::PathBuf = WEB_STORAGE.iter().collect();
    let (src, dst) = (old.join(&rel), new.join(&rel));
    if dst.exists() || !src.is_dir() {
        return Ok(false);
    }
    // Built beside the destination and renamed when complete, so a failed copy is retried.
    let tmp = dst.with_file_name("Local Storage.migrating");
    let _ = fs::remove_dir_all(&tmp);
    let done = copy_dir(&src, &tmp).and_then(|()| fs::rename(&tmp, &dst));
    if done.is_err() {
        let _ = fs::remove_dir_all(&tmp);
    }
    done.map(|()| true)
}

fn copy_dir(src: &Path, dst: &Path) -> io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        // LevelDB's lock file belongs to whoever has the storage open; the copy needs its own.
        if entry.file_name() == "LOCK" {
            continue;
        }
        let to = dst.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &to)?;
        } else {
            fs::copy(entry.path(), to)?;
        }
    }
    Ok(())
}

/// Runs both copies for `new_id` on Windows (%APPDATA% and %LOCALAPPDATA%). Failures are only
/// logged: the app then starts empty, as on a first install.
pub fn from_old_identifier(new_id: &str) {
    if !cfg!(windows) || new_id == OLD_ID {
        return;
    }
    for (var, copy) in [
        ("APPDATA", copy_db as fn(&Path, &Path) -> io::Result<bool>),
        ("LOCALAPPDATA", copy_web_storage),
    ] {
        if let Some(base) = std::env::var_os(var) {
            let base = Path::new(&base);
            // Runs before the logger exists (it needs the app identifier), so this one stays on stderr.
            if let Err(e) = copy(&base.join(OLD_ID), &base.join(new_id)) {
                eprintln!("migration from {OLD_ID} skipped ({var}): {e}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let d =
            std::env::temp_dir().join(format!("dealscout-migrate-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn copies_the_database_once_and_keeps_the_old_one() {
        let root = scratch("db");
        let (old, new) = (root.join("old"), root.join("new"));
        fs::create_dir_all(&old).unwrap();
        fs::write(old.join("dealscout.db"), "db").unwrap();
        fs::write(old.join("dealscout.db-wal"), "wal").unwrap();
        assert!(copy_db(&old, &new).unwrap());
        assert_eq!(fs::read_to_string(new.join("dealscout.db")).unwrap(), "db");
        assert_eq!(
            fs::read_to_string(new.join("dealscout.db-wal")).unwrap(),
            "wal"
        );
        assert!(old.join("dealscout.db").exists());
        // A database already in the new place is never overwritten.
        fs::write(old.join("dealscout.db"), "newer old").unwrap();
        assert!(!copy_db(&old, &new).unwrap());
        assert_eq!(fs::read_to_string(new.join("dealscout.db")).unwrap(), "db");
        // Nothing to copy from: nothing happens.
        assert!(!copy_db(&root.join("missing"), &root.join("other")).unwrap());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn copies_web_storage_tree_once() {
        let root = scratch("web");
        let (old, new) = (root.join("old"), root.join("new"));
        let src = old.join("EBWebView/Default/Local Storage/leveldb");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("000003.log"), "prefs").unwrap();
        fs::write(src.join("LOCK"), "").unwrap();
        // A leftover from a failed earlier try is replaced.
        fs::create_dir_all(new.join("EBWebView/Default/Local Storage.migrating")).unwrap();
        assert!(copy_web_storage(&old, &new).unwrap());
        assert!(
            !new.join("EBWebView/Default/Local Storage.migrating")
                .exists()
        );
        assert!(
            !new.join("EBWebView/Default/Local Storage/leveldb/LOCK")
                .exists()
        );
        let got = new.join("EBWebView/Default/Local Storage/leveldb/000003.log");
        assert_eq!(fs::read_to_string(got).unwrap(), "prefs");
        assert!(!copy_web_storage(&old, &new).unwrap());
        fs::remove_dir_all(&root).unwrap();
    }
}
