//! "Check purchases" (item 121): asks Steam again only which DLCs of the saved lists the user now
//! owns, and takes those out of the saved copies, with no full scan. Unlike the "I already have it"
//! marks (`owned_marks`), Steam itself confirmed these, so the copies are rewritten. Their age
//! stays: the prices in them are not newer than before.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};

use serde::{Serialize, de::DeserializeOwned};

use crate::commands::{LAST_WISHLIST_KEY, WishlistResult};
use crate::db::Db;
use crate::error::{AppError, AppResult};
use crate::scan::{LAST_SCAN_KEY, ScanResult, ScanState};
use crate::sources::steam::{self, AppDetails};
use crate::{owned_marks, watch, wishbundle};

/// How often a save is tried again when a list changed between reading and writing it.
const TRIES: usize = 3;

/// A DLC Steam confirmed as owned, for the message on the screen.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OwnedDlc {
    pub appid: u32,
    pub name: String,
    /// None for a DLC known only from the wishlist.
    pub game_name: Option<String>,
}

#[derive(Serialize, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RecheckResult {
    /// DLCs Steam was asked about; 0 = no saved list to check.
    pub asked: u32,
    /// The confirmed ones the user could see (not those already hidden by a mark).
    pub owned: Vec<OwnedDlc>,
}

#[derive(Default)]
pub struct RecheckState {
    /// True while a check runs. Not the scan's own flag: the pages would show a full scan.
    running: AtomicBool,
    /// Ids taken out of the lists in this session, in order. Work that read the lists before
    /// (a price check, a wishlist refresh) must not bring them back.
    confirmed: Mutex<Vec<u32>>,
}

pub struct RecheckGuard<'a>(&'a AtomicBool);

impl RecheckState {
    /// Claims the slot; the guard frees it on drop (every exit path).
    pub fn try_start(&self) -> Option<RecheckGuard<'_>> {
        self.running
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| RecheckGuard(&self.running))
    }

    /// The confirmed ids. Hold the lock while writing a list read earlier, so that no confirmation
    /// falls between the filter and the write.
    pub fn confirmed(&self) -> MutexGuard<'_, Vec<u32>> {
        self.confirmed.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Where the confirmed ids are now; take it before reading the lists (see `confirmed_since`).
    pub fn mark(&self) -> usize {
        self.confirmed().len()
    }

    /// `apply`, remembering the ids. The lock makes both one step for whoever calls `mark`.
    pub fn apply(
        &self,
        db: &Db,
        scans: &ScanState,
        before: &Account,
        confirmed: &[u32],
    ) -> AppResult<Applied> {
        let mut log = self.confirmed();
        let applied = apply(db, scans, before, confirmed)?;
        if matches!(applied, Applied::Done { .. }) {
            log.extend(confirmed);
        }
        Ok(applied)
    }
}

impl Drop for RecheckGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// The ids confirmed after `mark`, never a game (`found` holds the details the caller read).
pub fn confirmed_since(
    confirmed: &[u32],
    mark: usize,
    found: &HashMap<u32, AppDetails>,
) -> HashSet<u32> {
    confirmed
        .iter()
        .skip(mark)
        .copied()
        .filter(|id| found.get(id).is_none_or(|d| d.kind != "game"))
        .collect()
}

/// Whose lists these are; the answer of one account must not touch the lists of another.
#[derive(PartialEq)]
pub struct Account {
    steam_id: Option<String>,
    region: Option<String>,
}

pub fn account(db: &Db) -> AppResult<Account> {
    Ok(Account {
        steam_id: db.get_setting("steam_id")?,
        region: db.get_setting("region")?,
    })
}

/// A saved copy with its raw text; one that no longer parses counts as none.
fn read<T: DeserializeOwned>(db: &Db, key: &str) -> AppResult<Option<(String, T)>> {
    Ok(db
        .cache_get_aged(key)?
        .and_then(|(raw, _)| serde_json::from_str(&raw).ok().map(|v| (raw, v))))
}

fn session_scan(state: &ScanState) -> Option<ScanResult> {
    state.last().and_then(Result::ok)
}

/// The DLCs of the last scan (saved and of this session) and of the saved wishlist. Never the
/// wishlist's games: Steam also says yes for a game that is only shared by the family.
pub fn ids_to_ask(db: &Db, state: &ScanState) -> AppResult<Vec<u32>> {
    let saved = read::<ScanResult>(db, LAST_SCAN_KEY)?.map(|(_, s)| s);
    let wishlist = read::<WishlistResult>(db, LAST_WISHLIST_KEY)?.map(|(_, w)| w);
    let mut ids: Vec<u32> = saved
        .iter()
        .chain(&session_scan(state))
        .flat_map(|s| s.items.iter().map(|m| m.dlc.appid))
        .collect();
    ids.extend(
        wishlist
            .iter()
            .flat_map(|w| &w.items)
            .filter(|d| d.kind == "dlc")
            .map(|d| d.appid),
    );
    ids.sort_unstable();
    ids.dedup();
    Ok(ids)
}

/// Removes what `gone` says; whether anything left.
fn strip<T>(list: &mut Vec<T>, gone: impl Fn(&T) -> bool) -> bool {
    let before = list.len();
    list.retain(|x| !gone(x));
    list.len() != before
}

/// Takes the owned ids out of a scan. In a bundle they are owned now, so they do not count as
/// "others not owned" (a mark does, see `owned_marks::without_marked`). `covered_by` waits for the
/// next full scan. Returns whether anything changed.
fn drop_from_scan(scan: &mut ScanResult, owned: &HashSet<u32>) -> bool {
    let mut changed = strip(&mut scan.items, |m| owned.contains(&m.dlc.appid));
    for m in &mut scan.items {
        changed |= strip(&mut m.includes, |id| owned.contains(id));
    }
    for b in &mut scan.bundles {
        changed |= strip(&mut b.missing, |id| owned.contains(id));
    }
    changed | strip(&mut scan.bundles, |b| b.missing.len() < 2)
}

/// Takes the `gone` ids out of the wishlist, items and order alike. `failed` is about the fetch the
/// list came from, so it stays. Returns whether anything changed.
fn drop_from_wishlist(w: &mut WishlistResult, gone: &HashSet<u32>) -> bool {
    let items = strip(&mut w.items, |d| gone.contains(&d.appid));
    strip(&mut w.entries, |e| gone.contains(&e.appid)) | items
}

/// The owned DLCs the lists showed, once each, without the ones a mark already hid.
fn visible(
    scans: &[Option<&ScanResult>],
    wishlist: Option<&WishlistResult>,
    owned: &HashSet<u32>,
    marks: &HashSet<u32>,
) -> Vec<OwnedDlc> {
    let from_scans = scans
        .iter()
        .flatten()
        .flat_map(|s| &s.items)
        .map(|m| (&m.dlc, Some(m.game_name.clone())));
    let from_wishlist = wishlist
        .into_iter()
        .flat_map(|w| &w.items)
        .filter(|d| d.kind == "dlc")
        .map(|d| (d, None));
    let mut seen = HashSet::new();
    from_scans
        .chain(from_wishlist)
        .filter(|(d, _)| owned.contains(&d.appid) && !marks.contains(&d.appid))
        .filter(|(d, _)| seen.insert(d.appid))
        .map(|(d, game_name)| OwnedDlc {
            appid: d.appid,
            name: d.name.clone(),
            game_name,
        })
        .collect()
}

/// What `apply` did.
#[derive(Debug, PartialEq)]
pub enum Applied {
    /// Another account or region was set while Steam answered: nothing was touched.
    OtherAccount,
    Done {
        changed: bool,
        owned: Vec<OwnedDlc>,
    },
}

/// Takes the ids Steam `confirmed` out of the saved lists, this session's scan and the list the
/// price check follows. Everything is read again here: asking takes seconds, and a scan, a refresh
/// or the settings may have changed the lists meanwhile. A copy that changes even between this
/// reading and the writing makes the whole write start over.
pub fn apply(
    db: &Db,
    state: &ScanState,
    before: &Account,
    confirmed: &[u32],
) -> AppResult<Applied> {
    let ids: HashSet<u32> = confirmed.iter().copied().collect();
    for _ in 0..TRIES {
        if account(db)? != *before {
            return Ok(Applied::OtherAccount);
        }
        if ids.is_empty() {
            return Ok(Applied::Done {
                changed: false,
                owned: Vec::new(),
            });
        }
        let mut scan = read::<ScanResult>(db, LAST_SCAN_KEY)?;
        let mut wishlist = read::<WishlistResult>(db, LAST_WISHLIST_KEY)?;
        let mut session = session_scan(state);
        let owned = visible(
            &[session.as_ref(), scan.as_ref().map(|(_, s)| s)],
            wishlist.as_ref().map(|(_, w)| w),
            &ids,
            &owned_marks::ids(db)?,
        );
        // What leaves the wishlist: never one of its games.
        let mut unlisted = ids.clone();
        for d in wishlist.iter().flat_map(|(_, w)| &w.items) {
            if d.kind == "game" {
                unlisted.remove(&d.appid);
            }
        }
        let raw_key = before.steam_id.as_deref().map(steam::wishlist_key);
        let mut writes: Vec<(&str, String, String)> = Vec::new();
        if let Some((raw, s)) = &mut scan
            && drop_from_scan(s, &ids)
        {
            writes.push((LAST_SCAN_KEY, raw.clone(), serde_json::to_string(s)?));
        }
        if let Some((raw, w)) = &mut wishlist
            && drop_from_wishlist(w, &unlisted)
        {
            writes.push((LAST_WISHLIST_KEY, raw.clone(), serde_json::to_string(w)?));
        }
        // Steam's raw answer is reused for an hour: it would bring them back.
        if let Some(key) = &raw_key
            && let Some((raw, _)) = db.cache_get_aged(key)?
            && let Some(new) = steam::wishlist_without(&raw, |id| unlisted.contains(&id))
        {
            writes.push((key, raw, new));
        }
        if let Some((raw, mut list)) = read::<Vec<u32>>(db, watch::DLC_KEY)?
            && strip(&mut list, |id| ids.contains(id))
        {
            writes.push((watch::DLC_KEY, raw, serde_json::to_string(&list)?));
        }
        // The wishlist bundles would count them as extra items that are not owned.
        if let Some((raw, mut known)) = read::<Vec<u32>>(db, wishbundle::OWNED_KEY)? {
            let new: Vec<u32> = wishbundle::saved_apps(db)
                .into_iter()
                .filter(|id| ids.contains(id) && !known.contains(id))
                .collect();
            if !new.is_empty() {
                known.extend(new);
                known.sort_unstable();
                writes.push((wishbundle::OWNED_KEY, raw, serde_json::to_string(&known)?));
            }
        }
        if !db.cache_swap(&writes)? {
            continue;
        }
        let in_session = session.as_mut().is_some_and(|s| drop_from_scan(s, &ids));
        if in_session {
            state.update_last(|s| {
                drop_from_scan(s, &ids);
            });
        }
        return Ok(Applied::Done {
            changed: in_session || !writes.is_empty(),
            owned,
        });
    }
    Err(AppError::Db("the saved lists kept changing".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::{GameBundle, MissingDlc};
    use crate::sources::steam::{Steam, SteamBundle, WishlistEntry};

    const AGE: i64 = 5000;

    fn details(appid: u32, kind: &str) -> AppDetails {
        AppDetails {
            appid,
            name: format!("Item {appid}"),
            kind: kind.into(),
            is_free: false,
            dlc: vec![],
            price: None,
            header_image: None,
            parent: None,
            region_locked: false,
            coming_soon: false,
            release: None,
        }
    }

    fn missing(appid: u32, includes: &[u32]) -> MissingDlc {
        MissingDlc {
            game_appid: 100,
            game_name: "Game".into(),
            dlc: details(appid, "dlc"),
            covered_by: vec![],
            includes: includes.to_vec(),
        }
    }

    fn bundle(bundleid: u32, missing: &[u32], other_unowned: u32) -> GameBundle {
        GameBundle {
            game_appid: 100,
            bundleid,
            name: format!("Bundle {bundleid}"),
            missing: missing.to_vec(),
            other_unowned,
            final_price: 1000,
            bundle_discount_pct: 20,
            must_purchase_as_set: false,
        }
    }

    fn scan() -> ScanResult {
        ScanResult {
            items: vec![
                missing(1, &[2, 3]),
                missing(2, &[]),
                missing(3, &[]),
                missing(4, &[]),
            ],
            bundles: vec![
                bundle(10, &[2, 3, 4], 1),
                bundle(11, &[2, 4], 0),
                bundle(12, &[3, 4], 0),
            ],
            failed_games: 1,
            failed_items: 2,
            scanned_at: 1_700_000_000,
        }
    }

    /// Wishlist: game 50, DLC 2 (also in the scan), DLC 60; 61 has no details (its fetch failed).
    fn wishlist() -> WishlistResult {
        let entry = |appid, priority| WishlistEntry {
            appid,
            priority,
            date_added: 0,
        };
        WishlistResult {
            items: vec![details(50, "game"), details(2, "dlc"), details(60, "dlc")],
            entries: vec![entry(50, 1), entry(2, 2), entry(60, 3), entry(61, 4)],
            failed: 1,
            saved_at: 1_700_000_100,
        }
    }

    fn put<T: Serialize>(db: &Db, key: &str, v: &T) {
        db.cache_put(key, &serde_json::to_string(v).unwrap())
            .unwrap();
    }

    fn get<T: DeserializeOwned>(db: &Db, key: &str) -> T {
        read(db, key).unwrap().unwrap().1
    }

    fn saved_db() -> Db {
        let db = Db::open_in_memory().unwrap();
        db.set_setting("steam_id", "1").unwrap();
        db.set_setting("region", "br").unwrap();
        put(&db, LAST_SCAN_KEY, &scan());
        put(&db, LAST_WISHLIST_KEY, &wishlist());
        put(&db, watch::DLC_KEY, &vec![4, 3, 2, 1]);
        db.lock_conn()
            .execute("UPDATE cache SET stored_at = stored_at - ?1", [AGE])
            .unwrap();
        db
    }

    /// Every cache row, times included.
    fn rows(db: &Db) -> Vec<(String, String, i64)> {
        let c = db.lock_conn();
        let mut st = c
            .prepare("SELECT key, value, stored_at FROM cache ORDER BY key")
            .unwrap();
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }

    fn run(db: &Db, state: &ScanState, confirmed: &[u32]) -> (bool, Vec<u32>) {
        match apply(db, state, &account(db).unwrap(), confirmed).unwrap() {
            Applied::Done { changed, owned } => (changed, owned.iter().map(|d| d.appid).collect()),
            Applied::OtherAccount => panic!("same account"),
        }
    }

    fn scan_ids(s: &ScanResult) -> Vec<u32> {
        s.items.iter().map(|m| m.dlc.appid).collect()
    }

    #[test]
    fn one_check_at_a_time_and_the_guard_frees_the_slot() {
        let s = RecheckState::default();
        let g = s.try_start().unwrap();
        assert!(s.try_start().is_none());
        drop(g);
        assert!(s.try_start().is_some());
    }

    #[test]
    fn asks_about_the_scans_and_wishlist_dlcs_never_its_games() {
        let db = Db::open_in_memory().unwrap();
        let state = ScanState::default();
        assert!(ids_to_ask(&db, &state).unwrap().is_empty());
        let db = saved_db();
        assert_eq!(ids_to_ask(&db, &state).unwrap(), vec![1, 2, 3, 4, 60]);
        // A scan of this session that could not be saved counts too; a failed one adds nothing.
        state.store(Ok(ScanResult {
            items: vec![missing(9, &[])],
            ..Default::default()
        }));
        assert_eq!(ids_to_ask(&db, &state).unwrap(), vec![1, 2, 3, 4, 9, 60]);
        state.store(Err(AppError::SteamNotRunning));
        assert_eq!(ids_to_ask(&db, &state).unwrap(), vec![1, 2, 3, 4, 60]);
    }

    #[test]
    fn owned_dlcs_leave_the_scan_the_includes_and_the_bundles() {
        let mut s = scan();
        assert!(drop_from_scan(&mut s, &[2].into()));
        assert_eq!(scan_ids(&s), vec![1, 3, 4]);
        assert_eq!(s.items[0].includes, vec![3]);
        // Owned now: not one more "other"; the bundle with a single missing DLC is gone.
        assert_eq!(
            s.bundles,
            vec![bundle(10, &[3, 4], 1), bundle(12, &[3, 4], 0)]
        );
        assert_eq!(
            (s.failed_games, s.failed_items, s.scanned_at),
            (1, 2, 1_700_000_000)
        );
        assert!(!drop_from_scan(&mut s, &[2, 99].into()));
    }

    #[test]
    fn every_saved_list_loses_them_and_keeps_its_age() {
        let db = saved_db();
        let state = ScanState::default();
        state.store(Ok(scan()));
        let times: Vec<i64> = rows(&db).iter().map(|r| r.2).collect();
        let r = apply(&db, &state, &account(&db).unwrap(), &[2, 60]).unwrap();
        let dlc = |appid, game: Option<&str>| OwnedDlc {
            appid,
            name: format!("Item {appid}"),
            game_name: game.map(Into::into),
        };
        assert_eq!(
            r,
            Applied::Done {
                changed: true,
                owned: vec![dlc(2, Some("Game")), dlc(60, None)],
            }
        );
        assert_eq!(scan_ids(&get(&db, LAST_SCAN_KEY)), vec![1, 3, 4]);
        assert_eq!(scan_ids(&state.last().unwrap().unwrap()), vec![1, 3, 4]);
        assert_eq!(get::<Vec<u32>>(&db, watch::DLC_KEY), vec![4, 3, 1]);
        let w: WishlistResult = get(&db, LAST_WISHLIST_KEY);
        let items: Vec<u32> = w.items.iter().map(|d| d.appid).collect();
        let entries: Vec<u32> = w.entries.iter().map(|e| e.appid).collect();
        assert_eq!((items, entries), (vec![50], vec![50, 61]));
        assert_eq!((w.failed, w.saved_at), (1, 1_700_000_100));
        let after: Vec<i64> = rows(&db).iter().map(|r| r.2).collect();
        assert_eq!(after, times);
        // Asked again: nothing is left to change.
        assert_eq!(run(&db, &state, &[2, 60]), (false, vec![]));
    }

    #[test]
    fn a_wishlist_game_never_leaves_even_when_the_scan_lists_its_id() {
        let db = saved_db();
        let mut s = scan();
        s.items.push(missing(50, &[]));
        put(&db, LAST_SCAN_KEY, &s);
        assert_eq!(run(&db, &ScanState::default(), &[50]), (true, vec![50]));
        assert_eq!(scan_ids(&get(&db, LAST_SCAN_KEY)), vec![1, 2, 3, 4]);
        let w: WishlistResult = get(&db, LAST_WISHLIST_KEY);
        assert_eq!((w.items.len(), w.entries.len()), (3, 4));
    }

    #[test]
    fn nothing_confirmed_writes_nothing() {
        let db = saved_db();
        let before = rows(&db);
        let state = ScanState::default();
        assert_eq!(run(&db, &state, &[]), (false, vec![]));
        assert_eq!(run(&db, &state, &[999]), (false, vec![]));
        assert_eq!(rows(&db), before);
        assert!(state.last().is_none());
    }

    #[test]
    fn another_account_or_region_changes_nothing() {
        for (key, value) in [("steam_id", "2"), ("region", "us")] {
            let db = saved_db();
            let state = ScanState::default();
            state.store(Ok(scan()));
            let old = account(&db).unwrap();
            db.set_setting(key, value).unwrap();
            let before = rows(&db);
            assert_eq!(
                apply(&db, &state, &old, &[2]).unwrap(),
                Applied::OtherAccount
            );
            assert_eq!(rows(&db), before, "{key}");
            assert_eq!(scan_ids(&state.last().unwrap().unwrap()), vec![1, 2, 3, 4]);
        }
    }

    #[test]
    fn marked_dlcs_leave_the_copies_but_are_not_announced() {
        let db = saved_db();
        let mark = owned_marks::OwnedMark {
            appid: 2,
            name: "Item 2".into(),
            game: None,
        };
        owned_marks::set(&db, mark, true).unwrap();
        assert_eq!(run(&db, &ScanState::default(), &[2, 3]), (true, vec![3]));
        assert_eq!(scan_ids(&get(&db, LAST_SCAN_KEY)), vec![1, 4]);
        // The user's own list is not touched.
        assert_eq!(owned_marks::ids(&db).unwrap(), [2].into());
    }

    #[test]
    fn a_failed_session_scan_stays_and_missing_copies_are_not_created() {
        let db = saved_db();
        let state = ScanState::default();
        state.store(Err(AppError::SteamNotRunning));
        assert_eq!(run(&db, &state, &[1]), (true, vec![1]));
        assert!(matches!(state.last(), Some(Err(AppError::SteamNotRunning))));
        // Only this session knows the scan (saving it failed): it is still filtered.
        let db = Db::open_in_memory().unwrap();
        state.store(Ok(scan()));
        assert_eq!(run(&db, &state, &[1]), (true, vec![1]));
        assert_eq!(scan_ids(&state.last().unwrap().unwrap()), vec![2, 3, 4]);
        assert!(rows(&db).is_empty());
    }

    #[tokio::test]
    async fn the_raw_wishlist_answer_does_not_bring_them_back() {
        let db = saved_db();
        // 50 is a game, also confirmed; 2 and 60 are DLCs. Within the hour the answer is reused.
        let raw = r#"{"response":{"items":[{"appid":50,"priority":1,"date_added":9},
            {"appid":2,"priority":2},{"appid":60,"priority":3},{"appid":70}]}}"#;
        db.cache_put("wishlist:1", raw).unwrap();
        db.cache_put("wishlist:2", raw).unwrap();
        db.lock_conn()
            .execute(
                "UPDATE cache SET stored_at = stored_at - 600 WHERE key = 'wishlist:1'",
                [],
            )
            .unwrap();
        run(&db, &ScanState::default(), &[2, 50, 60]);
        let e = Steam::new()
            .wishlist_entries(&db, "1", false)
            .await
            .unwrap();
        let got: Vec<_> = e.iter().map(|e| (e.appid, e.priority)).collect();
        assert_eq!(got, vec![(50, 1), (70, 0)]);
        assert_eq!(steam::cached_wishlist_ids(&db, "1").unwrap(), vec![50, 70]);
        let (_, age) = db.cache_get_aged("wishlist:1").unwrap().unwrap();
        assert!((600..610).contains(&age));
        // Another account's answer is not touched.
        assert_eq!(db.cache_get_aged("wishlist:2").unwrap().unwrap().0, raw);
    }

    #[test]
    fn only_work_started_before_learns_what_was_confirmed_and_never_a_game() {
        let db = saved_db();
        let (state, scans) = (RecheckState::default(), ScanState::default());
        let who = account(&db).unwrap();
        let found: HashMap<u32, AppDetails> =
            [(2, details(2, "dlc")), (50, details(50, "game"))].into();
        let early = state.mark();
        state.apply(&db, &scans, &who, &[2, 50, 60]).unwrap();
        let late = state.mark();
        let since = |mark| confirmed_since(&state.confirmed(), mark, &found);
        assert_eq!(since(early), [2, 60].into());
        assert!(since(late).is_empty());
        state.apply(&db, &scans, &who, &[3]).unwrap();
        assert_eq!(since(late), [3].into());
        // An answer that was dropped teaches nothing.
        db.set_setting("region", "us").unwrap();
        let end = state.mark();
        state.apply(&db, &scans, &who, &[4]).unwrap();
        assert!(since(end).is_empty());
    }

    #[test]
    fn wishlist_bundles_learn_that_the_dlc_is_owned() {
        let db = saved_db();
        let saved = wishbundle::SavedBundles {
            bundles: vec![SteamBundle {
                bundleid: 9,
                name: "Pack".into(),
                included_appids: vec![50, 60, 70],
                final_price: 6000,
                bundle_discount_pct: 25,
                must_purchase_as_set: false,
            }],
            at: 1,
        };
        put(&db, wishbundle::SAVED_KEY, &saved);
        put(&db, wishbundle::OWNED_KEY, &vec![70]);
        run(&db, &ScanState::default(), &[1, 60]);
        assert_eq!(wishbundle::known_owned(&db), [60, 70].into());
    }
}
