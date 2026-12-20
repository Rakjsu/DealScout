use crate::{
    coverage::{self, Sibling},
    db::Db,
    error::AppResult,
    ownership,
    sources::steam::{AppDetails, OwnedGame, Steam},
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct MissingDlc {
    pub game_appid: u32,
    pub game_name: String,
    pub dlc: AppDetails,
    /// Owned DLCs that make this season pass/upgrade redundant; empty when it is not covered.
    pub covered_by: Vec<String>,
}

/// What a scan found, plus how much it could not check (network errors, Steam rate limit), so the
/// screen can say so and offer a retry instead of silently showing a shorter list.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ScanResult {
    pub items: Vec<MissingDlc>,
    /// Games whose DLC list could not be read (no older copy either).
    pub failed_games: u32,
    /// DLCs whose name or price could not be fetched.
    pub failed_items: u32,
    /// Unix seconds when the scan finished (0 if unknown).
    #[serde(default)]
    pub scanned_at: i64,
}

/// The last successful scan, kept on disk so the list is there again after a restart.
pub const LAST_SCAN_KEY: &str = "last:scan";

/// DLCs the regional store does not sell (it returned nothing for them) but the US store lists:
/// shown with their US name and type, without a price, marked region-locked.
pub fn region_locked(us: HashMap<u32, AppDetails>) -> HashMap<u32, AppDetails> {
    us.into_iter()
        .map(|(id, mut d)| {
            d.price = None;
            // "Free in the US" says nothing about this region: keep it with the no-price items.
            d.is_free = false;
            d.region_locked = true;
            (id, d)
        })
        .collect()
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Progress {
    pub phase: &'static str,
    pub done: u32,
    pub total: u32,
}

/// Unowned DLCs per game, each (game, dlc) pair once even when a game lists a DLC twice.
pub fn missing(dlc_by_game: &[(OwnedGame, Vec<u32>)], owned: &[u32]) -> Vec<(OwnedGame, u32)> {
    let owned: HashSet<u32> = owned.iter().copied().collect();
    dlc_by_game
        .iter()
        .flat_map(|(g, ids)| {
            let mut seen = HashSet::new();
            ids.iter()
                .filter(|id| !owned.contains(id) && seen.insert(**id))
                .map(move |&id| (g.clone(), id))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// A DLC listed by several owned games (e.g. a remaster and the original) is kept once: under
/// its base game (`parent`) when that game is among them, otherwise under the first one.
pub fn dedupe_across_games(
    todo: Vec<(OwnedGame, u32)>,
    parent: impl Fn(u32) -> Option<u32>,
) -> Vec<(OwnedGame, u32)> {
    let mut games_of: HashMap<u32, Vec<u32>> = HashMap::new();
    for (g, id) in &todo {
        games_of.entry(*id).or_default().push(g.appid);
    }
    let keeper = |id: u32| -> u32 {
        let games = &games_of[&id];
        parent(id).filter(|p| games.contains(p)).unwrap_or(games[0])
    };
    todo.into_iter()
        .filter(|(g, id)| keeper(*id) == g.appid)
        .collect()
}

/// For each missing pass-like DLC, the owned DLCs that cover it (see `coverage::covered_by`).
/// `en` holds English names/kinds of the game's DLCs and `descs` English descriptions.
pub fn pass_coverage(
    items: &[MissingDlc],
    dlc_by_game: &[(OwnedGame, Vec<u32>)],
    owned: &HashSet<u32>,
    en: &HashMap<u32, AppDetails>,
    descs: &HashMap<u32, String>,
) -> HashMap<(u32, u32), Vec<String>> {
    let lists: HashMap<u32, (&OwnedGame, &Vec<u32>)> = dlc_by_game
        .iter()
        .map(|(g, ids)| (g.appid, (g, ids)))
        .collect();
    let mut out = HashMap::new();
    for m in items {
        let Some(desc) = descs.get(&m.dlc.appid) else {
            continue;
        };
        let Some((game, ids)) = lists.get(&m.game_appid) else {
            continue;
        };
        let en_name = en
            .get(&m.dlc.appid)
            .map_or(m.dlc.name.as_str(), |d| d.name.as_str());
        if !coverage::is_pass_like(en_name) && !coverage::is_pass_like(&m.dlc.name) {
            continue;
        }
        let mut seen = HashSet::new();
        let siblings: Vec<Sibling> = ids
            .iter()
            .filter(|id| seen.insert(**id))
            .filter_map(|id| {
                let d = en.get(id)?;
                Some(Sibling {
                    appid: *id,
                    name: d.name.clone(),
                    kind: d.kind.clone(),
                    owned: owned.contains(id),
                    price: d.price.as_ref().map(|p| p.initial),
                })
            })
            .collect();
        // Siblings the store no longer lists are unknown: without all of them, no verdict.
        if siblings.len() != seen.len() {
            continue;
        }
        // Same currency as the siblings' prices (both fetched with the user's region).
        let pass_price = en
            .get(&m.dlc.appid)
            .and_then(|d| d.price.as_ref())
            .or(m.dlc.price.as_ref())
            .map(|p| p.initial);
        if let Some(by) = coverage::covered_by(m.dlc.appid, pass_price, desc, &game.name, &siblings)
        {
            out.insert((m.game_appid, m.dlc.appid), by);
        }
    }
    out
}

/// Shared flag: true while a scan runs. Managed as Tauri state.
#[derive(Default)]
pub struct ScanState {
    running: AtomicBool,
    last: Mutex<Option<AppResult<ScanResult>>>,
    progress: Mutex<Option<Progress>>,
}

pub struct ScanGuard<'a>(&'a ScanState);

impl ScanState {
    /// Claims the scan slot; the returned guard releases it on drop (every exit path).
    pub fn try_start(&self) -> Option<ScanGuard<'_>> {
        self.running
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| {
                // Progress is also cleared when a scan ends (guard drop); this covers a panic path.
                *self.progress.lock().unwrap_or_else(|e| e.into_inner()) = None;
                ScanGuard(self)
            })
    }
    pub fn set_progress(&self, p: Progress) {
        *self.progress.lock().unwrap_or_else(|e| e.into_inner()) = Some(p);
    }
    /// Last progress of the running scan; None when no scan runs.
    pub fn progress(&self) -> Option<Progress> {
        if !self.is_running() {
            return None;
        }
        self.progress
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Acquire)
    }
    /// Stores the outcome of the latest scan so remounted pages can fetch it.
    pub fn store(&self, outcome: AppResult<ScanResult>) {
        *self.last.lock().unwrap_or_else(|e| e.into_inner()) = Some(outcome);
    }
    /// Forgets the latest outcome (the account or region changed).
    pub fn clear_last(&self) {
        *self.last.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
    pub fn last(&self) -> Option<AppResult<ScanResult>> {
        self.last.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

impl Drop for ScanGuard<'_> {
    fn drop(&mut self) {
        // Clear first: the next scan must never report this scan's last progress, even in the
        // instant between its start and its first progress event.
        *self.0.progress.lock().unwrap_or_else(|e| e.into_inner()) = None;
        self.0.running.store(false, Ordering::Release);
    }
}

const WEEK: i64 = 7 * 24 * 3600;
const DAY: i64 = 24 * 3600;

pub async fn run(
    steam: &Steam,
    db: &Db,
    key: &str,
    steamid: &str,
    cc: &str,
    lang: &str,
    on_progress: impl Fn(Progress),
) -> AppResult<ScanResult> {
    // Fail fast (seconds) if Steam isn't running, before the long games phase.
    ownership::owned_subset(&[]).await?;
    let games = steam.owned_games(db, key, steamid).await?;
    steam.reset_failures();
    let total = games.len() as u32;
    // A few calls for the whole library: shows which games got a DLC their cached list lacks.
    let appids: Vec<u32> = games.iter().map(|g| g.appid).collect();
    let index = steam.dlc_index(&appids, cc).await;
    let mut failed_games = 0;
    let mut dlc_by_game = Vec::new();
    for (i, g) in games.into_iter().enumerate() {
        let known = index.get(&g.appid).map(Vec::as_slice).unwrap_or(&[]);
        match steam.game_dlcs(db, g.appid, cc, lang, known).await {
            Ok(Some(dlc)) if !dlc.is_empty() => dlc_by_game.push((g, dlc)),
            Ok(_) => {}
            Err(e) => {
                failed_games += 1;
                eprintln!("game {} skipped: {e}", g.appid);
            }
        }
        on_progress(Progress {
            phase: "games",
            done: i as u32 + 1,
            total,
        });
    }
    let all: Vec<u32> = dlc_by_game
        .iter()
        .flat_map(|(_, ids)| ids.clone())
        .collect();
    let owned = ownership::owned_subset(&all).await?;
    let todo = missing(&dlc_by_game, &owned);
    let ids: Vec<u32> = todo.iter().map(|(_, id)| *id).collect();
    let fetched = steam
        .items_details(db, &ids, cc, lang, DAY, |done, total| {
            on_progress(Progress {
                phase: "dlcs",
                done,
                total,
            })
        })
        .await?;
    let mut details = fetched.items;
    let mut failed: HashSet<u32> = fetched.failed.into_iter().collect();
    // Not returned by the regional store and not a failed call: try the US store for its name.
    let locked: Vec<u32> = ids
        .iter()
        .copied()
        .filter(|id| !details.contains_key(id) && !failed.contains(id))
        .collect();
    if !locked.is_empty() && cc != "us" {
        let us = steam
            .items_details(db, &locked, "us", lang, WEEK, |_, _| {})
            .await?;
        failed.extend(us.failed);
        details.extend(region_locked(us.items));
    }
    let todo = dedupe_across_games(todo, |id| details.get(&id).and_then(|d| d.parent));
    let mut out = todo
        .into_iter()
        .filter_map(|(g, dlc_id)| {
            Some(MissingDlc {
                game_appid: g.appid,
                game_name: g.name,
                dlc: details.get(&dlc_id)?.clone(),
                covered_by: Vec::new(),
            })
        })
        .collect::<Vec<_>>();
    // Best effort: a failure here only means no pass is marked as covered.
    let owned: HashSet<u32> = owned.into_iter().collect();
    match covered_passes(steam, db, cc, &out, &dlc_by_game, &owned, &on_progress).await {
        Ok(cov) => {
            for m in &mut out {
                if let Some(by) = cov.get(&(m.game_appid, m.dlc.appid)) {
                    m.covered_by = by.clone();
                }
            }
        }
        // Safe direction: nothing is hidden. Logged so a missing verdict is diagnosable.
        Err(e) => eprintln!("pass coverage skipped: {e}"),
    }
    Ok(ScanResult {
        items: out,
        failed_games,
        failed_items: failed.len() as u32,
        scanned_at: 0,
    })
}

/// Games with more DLCs than this are skipped for pass coverage: no verdict is the safe default,
/// and such games (song or route packs) rarely have a pass whose description lists its content.
const MAX_SIBLINGS: usize = 150;

/// Fetches what `pass_coverage` needs, only for games that have a missing pass-like DLC.
/// Reports `passes` progress over the English sibling lookup and then the descriptions.
async fn covered_passes(
    steam: &Steam,
    db: &Db,
    cc: &str,
    items: &[MissingDlc],
    dlc_by_game: &[(OwnedGame, Vec<u32>)],
    owned: &HashSet<u32>,
    on_progress: &impl Fn(Progress),
) -> AppResult<HashMap<(u32, u32), Vec<String>>> {
    let small: HashSet<u32> = dlc_by_game
        .iter()
        .filter(|(_, ids)| ids.len() <= MAX_SIBLINGS)
        .map(|(g, _)| g.appid)
        .collect();
    let candidates: Vec<&MissingDlc> = items
        .iter()
        .filter(|m| small.contains(&m.game_appid) && coverage::is_pass_like(&m.dlc.name))
        .collect();
    if candidates.is_empty() {
        return Ok(HashMap::new());
    }
    let games: HashSet<u32> = candidates.iter().map(|m| m.game_appid).collect();
    let mut siblings: Vec<u32> = dlc_by_game
        .iter()
        .filter(|(g, _)| games.contains(&g.appid))
        .flat_map(|(_, ids)| ids.iter().copied())
        .collect();
    siblings.sort_unstable();
    siblings.dedup();
    let mut ids: Vec<u32> = candidates.iter().map(|m| m.dlc.appid).collect();
    ids.sort_unstable();
    ids.dedup();
    let total = (siblings.len() + ids.len()) as u32;
    let report = |done: u32| {
        on_progress(Progress {
            phase: "passes",
            done,
            total,
        })
    };
    report(0);
    let en = steam
        .items_details(db, &siblings, cc, "english", WEEK, |d, _| report(d))
        .await?;
    // A sibling that could not be checked is unknown: pass_coverage gives no verdict then.
    let en: HashMap<u32, AppDetails> = en
        .items
        .into_iter()
        .filter(|(id, _)| !en.failed.contains(id))
        .collect();
    let base = siblings.len() as u32;
    let descs = steam
        .descriptions(db, &ids, |d, _| report(base + d))
        .await?;
    Ok(pass_coverage(items, dlc_by_game, owned, &en, &descs))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sources::steam::OwnedGame;
    #[test]
    fn scan_guard_blocks_second_and_releases_on_drop() {
        let st = ScanState::default();
        {
            let _g = st.try_start().expect("first start");
            assert!(st.is_running());
            assert!(st.try_start().is_none());
        }
        assert!(!st.is_running());
        assert!(st.try_start().is_some());
    }
    #[test]
    fn stores_and_returns_last_outcome() {
        let st = ScanState::default();
        assert!(st.last().is_none());
        st.store(Err(crate::error::AppError::MissingKey));
        assert!(matches!(
            st.last(),
            Some(Err(crate::error::AppError::MissingKey))
        ));
        st.store(Ok(ScanResult {
            failed_items: 2,
            ..Default::default()
        }));
        assert!(matches!(st.last(), Some(Ok(r)) if r.items.is_empty() && r.failed_items == 2));
    }
    #[test]
    fn progress_survives_for_remount_and_resets_between_scans() {
        let st = ScanState::default();
        let p = |done| Progress {
            phase: "games",
            done,
            total: 10,
        };
        {
            let _g = st.try_start().unwrap();
            assert_eq!(st.progress(), None);
            st.set_progress(p(3));
            assert_eq!(st.progress(), Some(p(3)));
        }
        // Not running: no stale progress is reported, and the slot itself was cleared.
        assert_eq!(st.progress(), None);
        assert_eq!(*st.progress.lock().unwrap(), None);
        let _g = st.try_start().unwrap();
        assert_eq!(st.progress(), None);
    }
    #[test]
    fn keeps_only_unowned_in_game_order() {
        let g = |id, n: &str| OwnedGame {
            appid: id,
            name: n.into(),
        };
        let input = vec![(g(1, "A"), vec![10, 11]), (g(2, "B"), vec![20])];
        let r = missing(&input, &[11]);
        assert_eq!(
            r.iter().map(|(g, d)| (g.appid, *d)).collect::<Vec<_>>(),
            vec![(1, 10), (2, 20)]
        );
    }

    fn og(id: u32, n: &str) -> OwnedGame {
        OwnedGame {
            appid: id,
            name: n.into(),
        }
    }
    fn det(id: u32, name: &str, kind: &str) -> AppDetails {
        AppDetails {
            appid: id,
            name: name.into(),
            kind: kind.into(),
            is_free: false,
            dlc: vec![],
            price: None,
            header_image: None,
            parent: None,
            region_locked: false,
        }
    }

    #[test]
    fn region_locked_items_lose_the_foreign_price() {
        let mut free_in_us = det(6, "Free pack", "dlc");
        free_in_us.is_free = true;
        let us = HashMap::from([(5, priced(det(5, "Pack", "dlc"), 999)), (6, free_in_us)]);
        let r = region_locked(us);
        assert!(r[&5].region_locked);
        assert!(
            !r[&6].is_free,
            "stays with the no-price items, hidden by default"
        );
        assert_eq!(r[&5].price, None);
    }

    #[test]
    fn scan_result_serializes_camel_case() {
        let v = serde_json::to_value(ScanResult {
            failed_games: 1,
            ..Default::default()
        })
        .unwrap();
        assert_eq!(v["failedGames"], 1);
        assert_eq!(v["failedItems"], 0);
    }

    fn priced(mut d: AppDetails, initial: i64) -> AppDetails {
        d.price = Some(crate::sources::steam::Price {
            currency: "BRL".into(),
            initial,
            final_: initial,
            discount_percent: 0,
        });
        d
    }

    #[test]
    fn missing_lists_a_repeated_dlc_once_per_game() {
        let r = missing(&[(og(1, "A"), vec![10, 10, 11])], &[]);
        assert_eq!(r.iter().map(|(_, d)| *d).collect::<Vec<_>>(), vec![10, 11]);
    }

    #[test]
    fn shared_dlc_stays_under_its_parent_game_or_the_first() {
        let todo = vec![
            (og(1, "Original"), 50),
            (og(2, "Remaster"), 50),
            (og(1, "Original"), 60),
            (og(2, "Remaster"), 70),
            (og(3, "C"), 70),
        ];
        let r = dedupe_across_games(todo, |id| (id == 50).then_some(2));
        assert_eq!(
            r.iter().map(|(g, d)| (g.appid, *d)).collect::<Vec<_>>(),
            vec![(2, 50), (1, 60), (2, 70)]
        );
    }

    #[test]
    fn shared_dlc_with_parent_outside_the_list_keeps_the_first_game() {
        let todo = vec![(og(1, "A"), 50), (og(2, "B"), 50)];
        let r = dedupe_across_games(todo, |_| Some(99));
        assert_eq!(
            r.iter().map(|(g, d)| (g.appid, *d)).collect::<Vec<_>>(),
            vec![(1, 50)]
        );
    }

    type Fixture = (
        Vec<MissingDlc>,
        Vec<(OwnedGame, Vec<u32>)>,
        HashMap<u32, AppDetails>,
        HashMap<u32, String>,
    );
    fn pass_fixture() -> Fixture {
        let game = og(1, "Far Cry 4");
        let items = vec![MissingDlc {
            game_appid: 1,
            game_name: "Far Cry 4".into(),
            dlc: priced(det(10, "Far Cry 4 Season Pass", "dlc"), 8999),
            covered_by: vec![],
        }];
        let lists = vec![(game, vec![10, 11, 12, 13])];
        let en: HashMap<u32, AppDetails> = [
            priced(det(10, "Far Cry 4 Season Pass", "dlc"), 8999),
            priced(det(11, "Far Cry 4 - Valley of the Yetis", "dlc"), 4499),
            det(12, "Far Cry 4 - Overrun", "dlc"),
            det(13, "Far Cry 4 Soundtrack", "music"),
        ]
        .into_iter()
        .map(|d| (d.appid, d))
        .collect();
        let descs = HashMap::from([(10, "Includes Valley of the Yetis and Overrun.".to_string())]);
        (items, lists, en, descs)
    }

    #[test]
    fn pass_is_covered_when_its_named_dlcs_are_owned() {
        let (items, lists, en, descs) = pass_fixture();
        let owned = HashSet::from([11, 12]);
        let cov = pass_coverage(&items, &lists, &owned, &en, &descs);
        assert_eq!(cov[&(1, 10)].len(), 2);
    }

    #[test]
    fn pass_is_not_covered_when_a_named_dlc_is_missing_or_a_sibling_is_unknown() {
        let (items, lists, mut en, descs) = pass_fixture();
        assert!(pass_coverage(&items, &lists, &HashSet::from([11]), &en, &descs).is_empty());
        en.remove(&13); // store no longer lists the soundtrack: no verdict
        assert!(pass_coverage(&items, &lists, &HashSet::from([11, 12]), &en, &descs).is_empty());
    }

    #[test]
    fn non_pass_items_are_never_marked_covered() {
        let (mut items, lists, en, descs) = pass_fixture();
        items[0].dlc.name = "Far Cry 4 - Hurk".into();
        let mut en = en;
        en.get_mut(&10).unwrap().name = "Far Cry 4 - Hurk".into();
        assert!(pass_coverage(&items, &lists, &HashSet::from([11, 12]), &en, &descs).is_empty());
    }
}
