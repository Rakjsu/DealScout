use crate::{
    coverage::{self, Sibling},
    db::Db,
    error::{AppError, AppResult},
    ownership,
    sources::steam::{
        AppDetails, OwnedGame, Steam, SteamBundle, page_extras, validate_extras, wants_dlc_page,
    },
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
    /// For a pass/bundle/upgrade that is not covered: appids of the DLCs of the same game it
    /// names (conservatively) that are also missing, so the screen can compare prices.
    #[serde(default)]
    pub includes: Vec<u32>,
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
    /// Steam bundles that hold several of a game's missing DLCs (empty in scans saved before).
    #[serde(default)]
    pub bundles: Vec<GameBundle>,
}

/// An official Steam bundle that contains at least two DLCs a game is missing.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GameBundle {
    pub game_appid: u32,
    pub bundleid: u32,
    pub name: String,
    /// Bundle apps that are missing scan items of this game.
    pub missing: Vec<u32>,
    /// Bundle apps you do not own that are not this game's missing items nor in the scan at all
    /// (e.g. other games): the bundle price covers them, so a comparison is incomplete.
    pub other_unowned: u32,
    pub final_price: i64,
    pub bundle_discount_pct: u32,
    pub must_purchase_as_set: bool,
}

/// Bundles worth showing: those with at least two of a game's missing items. `ids_by_game` lists
/// the bundles that contain each game; `owned` must cover the apps of those bundles.
pub fn build_game_bundles(
    items: &[MissingDlc],
    owned: &HashSet<u32>,
    ids_by_game: &HashMap<u32, Vec<u32>>,
    bundles: &HashMap<u32, SteamBundle>,
) -> Vec<GameBundle> {
    let mut by_game: HashMap<u32, HashSet<u32>> = HashMap::new();
    for m in items {
        by_game.entry(m.game_appid).or_default().insert(m.dlc.appid);
    }
    let mut games: Vec<u32> = by_game.keys().copied().collect();
    games.sort_unstable();
    let mut out = Vec::new();
    for game in games {
        let mine = &by_game[&game];
        let mut ids = ids_by_game.get(&game).cloned().unwrap_or_default();
        ids.sort_unstable();
        ids.dedup();
        for id in ids {
            let Some(b) = bundles.get(&id) else { continue };
            let mut seen = HashSet::new();
            let missing: Vec<u32> = b
                .included_appids
                .iter()
                .copied()
                .filter(|a| mine.contains(a) && seen.insert(*a))
                .collect();
            if missing.len() < 2 {
                continue;
            }
            let others: HashSet<u32> = b
                .included_appids
                .iter()
                .copied()
                .filter(|a| !owned.contains(a) && !mine.contains(a))
                .collect();
            out.push(GameBundle {
                game_appid: game,
                bundleid: b.bundleid,
                name: b.name.clone(),
                missing,
                other_unowned: others.len() as u32,
                final_price: b.final_price,
                bundle_discount_pct: b.bundle_discount_pct,
                must_purchase_as_set: b.must_purchase_as_set,
            });
        }
    }
    out
}

/// Best effort: bundles for the games that have missing items. Reports `bundles` progress.
async fn game_bundles(
    steam: &Steam,
    db: &Db,
    cc: &str,
    items: &[MissingDlc],
    owned: &HashSet<u32>,
    on_progress: &impl Fn(Progress),
) -> AppResult<Vec<GameBundle>> {
    let mut games: Vec<u32> = items.iter().map(|m| m.game_appid).collect();
    games.sort_unstable();
    games.dedup();
    // Apps of the wishlist bundles already known (item 95): asked in the same ownership call.
    let wish_apps = crate::wishbundle::saved_apps(db);
    if games.is_empty() {
        if !wish_apps.is_empty() {
            match ownership::owned_subset(&wish_apps).await {
                Ok(o) => {
                    let o: HashSet<u32> = o.into_iter().collect();
                    crate::wishbundle::store_known_owned(db, &wish_apps, &o);
                }
                Err(e) => log::warn!("wishlist bundle ownership check skipped: {e}"),
            }
        }
        return Ok(Vec::new());
    }
    let n = games.len() as u32;
    let report = |done: u32, total: u32| {
        on_progress(Progress {
            phase: "bundles",
            done,
            total,
        })
    };
    report(0, n);
    let ids_by_game = steam
        .bundle_ids_for(db, &games, cc, |d, t| report(d.min(n), t.max(n)))
        .await?;
    let mut ids: Vec<u32> = ids_by_game.values().flatten().copied().collect();
    ids.sort_unstable();
    ids.dedup();
    let total = n + ids.len() as u32;
    report(n, total);
    let details = steam
        .bundle_details(db, &ids, cc, |d, _| report(n + d, total))
        .await?;
    // Ownership of everything the bundles hold that the scan has not already settled.
    let mut apps: Vec<u32> = details
        .values()
        .flat_map(|b| b.included_appids.iter().copied())
        .chain(wish_apps.iter().copied())
        .filter(|a| !owned.contains(a))
        .collect();
    apps.sort_unstable();
    apps.dedup();
    let mut known = owned.clone();
    match ownership::owned_subset(&apps).await {
        Ok(o) => {
            known.extend(o);
            crate::wishbundle::store_known_owned(db, &wish_apps, &known);
        }
        Err(e) => log::warn!("bundle ownership check skipped: {e}"),
    }
    Ok(build_game_bundles(items, &known, &ids_by_game, &details))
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
        let (siblings, expected) = siblings_of(ids, owned, en);
        // Siblings the store no longer lists are unknown: without all of them, no verdict.
        if siblings.len() != expected {
            continue;
        }
        let pass_price = pass_price_of(m, en);
        if let Some(by) = coverage::covered_by(m.dlc.appid, pass_price, desc, &game.name, &siblings)
        {
            out.insert((m.game_appid, m.dlc.appid), by);
        }
    }
    out
}

/// Siblings of a game's DLC list that the English details know, and how many distinct ids the
/// list has (fewer siblings than that means some are unknown).
fn siblings_of(
    ids: &[u32],
    owned: &HashSet<u32>,
    en: &HashMap<u32, AppDetails>,
) -> (Vec<Sibling>, usize) {
    let mut seen = HashSet::new();
    let siblings = ids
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
    (siblings, seen.len())
}

/// Full price of a pass, in the same currency as the siblings' prices (both fetched with the
/// user's region).
fn pass_price_of(m: &MissingDlc, en: &HashMap<u32, AppDetails>) -> Option<i64> {
    en.get(&m.dlc.appid)
        .and_then(|d| d.price.as_ref())
        .or(m.dlc.price.as_ref())
        .map(|p| p.initial)
}

/// Writes the verdicts into the items: a covered pass lists its owners; only a pass that is not
/// covered gets the DLCs it includes.
pub fn apply_verdicts(
    items: &mut [MissingDlc],
    cov: &HashMap<(u32, u32), Vec<String>>,
    inc: &HashMap<(u32, u32), Vec<u32>>,
) {
    for m in items {
        let key = (m.game_appid, m.dlc.appid);
        if let Some(by) = cov.get(&key) {
            m.covered_by = by.clone();
        } else if let Some(ids) = inc.get(&key) {
            m.includes = ids.clone();
        }
    }
}

/// For each missing pass-like DLC, the other missing DLCs of the same game that its description
/// names (see `coverage::named_contents`). Unlike `pass_coverage`, siblings the store no longer
/// lists are fine: only what is named and known is listed.
pub fn pass_includes(
    items: &[MissingDlc],
    dlc_by_game: &[(OwnedGame, Vec<u32>)],
    owned: &HashSet<u32>,
    en: &HashMap<u32, AppDetails>,
    descs: &HashMap<u32, String>,
) -> HashMap<(u32, u32), Vec<u32>> {
    let lists: HashMap<u32, (&OwnedGame, &Vec<u32>)> = dlc_by_game
        .iter()
        .map(|(g, ids)| (g.appid, (g, ids)))
        .collect();
    let mut out = HashMap::new();
    for m in items {
        let (Some(desc), Some((game, ids))) = (descs.get(&m.dlc.appid), lists.get(&m.game_appid))
        else {
            continue;
        };
        let en_name = en
            .get(&m.dlc.appid)
            .map_or(m.dlc.name.as_str(), |d| d.name.as_str());
        if !coverage::is_pass_like(en_name) && !coverage::is_pass_like(&m.dlc.name) {
            continue;
        }
        let (siblings, _) = siblings_of(ids, owned, en);
        let pass_price = pass_price_of(m, en);
        let Some(named) =
            coverage::named_contents(m.dlc.appid, pass_price, desc, &game.name, &siblings)
        else {
            continue;
        };
        let missing: HashSet<u32> = items
            .iter()
            .filter(|i| i.game_appid == m.game_appid)
            .map(|i| i.dlc.appid)
            .collect();
        let inc: Vec<u32> = named
            .into_iter()
            .filter(|id| !owned.contains(id) && missing.contains(id))
            .collect();
        if !inc.is_empty() {
            out.insert((m.game_appid, m.dlc.appid), inc);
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
    /// Set by `cancel` while a scan runs; cleared when the next scan starts.
    cancelled: AtomicBool,
    wake: tokio::sync::Notify,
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
                // A cancel meant for an older scan must not hit this one.
                self.cancelled.store(false, Ordering::Release);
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
    /// Asks the running scan to stop; false (and nothing happens) when none runs.
    pub fn cancel(&self) -> bool {
        if !self.is_running() {
            return false;
        }
        self.cancelled.store(true, Ordering::Release);
        // A stored permit also reaches a scan that is not waiting yet.
        self.wake.notify_one();
        true
    }
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }
    /// Resolves once the current scan is cancelled (a stale wake-up just re-checks the flag).
    pub async fn cancelled(&self) {
        while !self.is_cancelled() {
            self.wake.notified().await;
        }
    }
    /// Stores the outcome of the latest scan so remounted pages can fetch it.
    pub fn store(&self, outcome: AppResult<ScanResult>) {
        *self.last.lock().unwrap_or_else(|e| e.into_inner()) = Some(outcome);
    }
    /// Changes the latest outcome in place when it is a result (an error or nothing stays).
    pub fn update_last(&self, change: impl FnOnce(&mut ScanResult)) {
        if let Some(Ok(r)) = &mut *self.last.lock().unwrap_or_else(|e| e.into_inner()) {
            change(r);
        }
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

#[allow(clippy::too_many_arguments)]
pub async fn run(
    steam: &Steam,
    db: &Db,
    key: &str,
    steamid: &str,
    cc: &str,
    lang: &str,
    fresh: bool,
    on_progress: impl Fn(Progress),
) -> AppResult<ScanResult> {
    // Fail fast (seconds) if Steam isn't running, before the long games phase.
    ownership::owned_subset(&[]).await?;
    let games = steam.owned_games(db, key, steamid, fresh).await?;
    steam.reset_failures();
    let total = games.len() as u32;
    // A few calls for the whole library: shows which games got a DLC their cached list lacks.
    let appids: Vec<u32> = games.iter().map(|g| g.appid).collect();
    let index = steam.dlc_index(&appids, cc).await;
    // Steam asked to stop (429): the scan ends with that error, and what was read is cached, so
    // the next one resumes from it. A paused Steam still answers from the cache.
    let hits0 = steam.pause_hits();
    let mut failed_games = 0;
    let mut dlc_by_game = Vec::new();
    for (i, g) in games.into_iter().enumerate() {
        let known = index.get(&g.appid).map(Vec::as_slice).unwrap_or(&[]);
        match steam.game_dlcs(db, g.appid, cc, lang, known).await {
            Ok(Some(dlc)) if !dlc.is_empty() => dlc_by_game.push((g, dlc)),
            Ok(_) => {}
            Err(e @ AppError::SteamRateLimited { .. }) => return Err(e),
            Err(e) => {
                failed_games += 1;
                log::warn!("game {} skipped: {e}", g.appid);
            }
        }
        on_progress(Progress {
            phase: "games",
            done: i as u32 + 1,
            total,
        });
    }
    add_page_dlcs(steam, db, cc, lang, &mut dlc_by_game, &on_progress).await?;
    stop_if_throttled(steam, hits0)?;
    let all: Vec<u32> = dlc_by_game
        .iter()
        .flat_map(|(_, ids)| ids.clone())
        .collect();
    let owned = ownership::owned_subset(&all).await?;
    let todo = missing(&dlc_by_game, &owned);
    let ids: Vec<u32> = todo.iter().map(|(_, id)| *id).collect();
    let fetched = steam
        .items_details(
            db,
            &ids,
            cc,
            lang,
            if fresh { 0 } else { DAY },
            |done, total| {
                on_progress(Progress {
                    phase: "dlcs",
                    done,
                    total,
                })
            },
        )
        .await?;
    // Batches lost to the pause: stop (the rest is cached) instead of showing a shorter list.
    if !fetched.failed.is_empty() {
        steam.ensure_not_paused()?;
    }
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
        if !us.failed.is_empty() {
            steam.ensure_not_paused()?;
        }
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
                includes: Vec::new(),
            })
        })
        .collect::<Vec<_>>();
    // Best effort: a failure here only means no pass is marked as covered.
    let owned: HashSet<u32> = owned.into_iter().collect();
    match covered_passes(steam, db, cc, &out, &dlc_by_game, &owned, &on_progress).await {
        Ok((cov, inc)) => {
            apply_verdicts(&mut out, &cov, &inc);
        }
        // Safe direction: nothing is hidden. Logged so a missing verdict is diagnosable.
        Err(e) => log::warn!("pass coverage skipped: {e}"),
    }
    // A 429 in the best-effort phases must not end as a clean scan with silently fewer verdicts.
    stop_if_throttled(steam, hits0)?;
    // Best effort too: without it the screen just shows no bundles.
    let bundles = match game_bundles(steam, db, cc, &out, &owned, &on_progress).await {
        Ok(b) => b,
        Err(e) => {
            log::warn!("bundles skipped: {e}");
            Vec::new()
        }
    };
    stop_if_throttled(steam, hits0)?;
    Ok(ScanResult {
        items: out,
        failed_games,
        failed_items: failed.len() as u32,
        scanned_at: 0,
        bundles,
    })
}

/// Ends the scan with the typed error when Steam answered a 429 since `hits0` (the scan's start).
fn stop_if_throttled(steam: &Steam, hits0: u32) -> AppResult<()> {
    if steam.pause_hits() > hits0 {
        steam.ensure_not_paused()?;
    }
    Ok(())
}

/// Consecutive DLC page failures after which the phase gives up.
const DLC_PAGE_MAX_FAILS: u32 = 3;

/// Third DLC source: for games with a long known list (`wants_dlc_page`) reads the store DLC page
/// and adds ids the other two sources missed, but only those the store confirms as DLC of that
/// very game (others are dropped, counted in a debug log). Best effort: a failure keeps the lists
/// as they were. Runs as the `dlcpage` progress phase; a scan cancel drops the whole future.
async fn add_page_dlcs(
    steam: &Steam,
    db: &Db,
    cc: &str,
    lang: &str,
    dlc_by_game: &mut [(OwnedGame, Vec<u32>)],
    on_progress: &impl Fn(Progress),
) -> AppResult<()> {
    let picked: Vec<usize> = (0..dlc_by_game.len())
        .filter(|&i| wants_dlc_page(dlc_by_game[i].1.len()))
        .collect();
    let total = picked.len() as u32;
    let mut extras: Vec<(usize, Vec<u32>)> = Vec::new();
    let mut fails = 0u32;
    for (n, &i) in picked.iter().enumerate() {
        let (g, base) = &dlc_by_game[i];
        match steam.store_dlc_page(db, g.appid, cc).await {
            Ok(page) => {
                fails = 0;
                let e = page_extras(base, &page);
                if !e.is_empty() {
                    extras.push((i, e));
                }
            }
            Err(e @ AppError::SteamRateLimited { .. }) => return Err(e),
            Err(e) => {
                log::warn!("dlc page of {} skipped: {e}", g.appid);
                fails += 1;
            }
        }
        on_progress(Progress {
            phase: "dlcpage",
            done: n as u32 + 1,
            total,
        });
        // The store is rejecting requests: stop hammering it (best effort phase, the lists from
        // the other two sources stay as they are).
        if fails >= DLC_PAGE_MAX_FAILS {
            log::warn!("dlc page: {fails} failures in a row, phase stopped");
            break;
        }
    }
    if extras.is_empty() {
        return Ok(());
    }
    let ids: Vec<u32> = extras.iter().flat_map(|(_, e)| e.clone()).collect();
    let details = match steam
        .items_details(db, &ids, cc, lang, DAY, |_, _| {})
        .await
    {
        Ok(f) => f.items,
        Err(e) => {
            log::warn!("dlc page validation skipped: {e}");
            return Ok(());
        }
    };
    let mut dropped_total = 0;
    for (i, e) in extras {
        let (kept, dropped) = validate_extras(dlc_by_game[i].0.appid, &e, &details);
        dropped_total += dropped;
        dlc_by_game[i].1.extend(kept);
    }
    log::info!("dlc page: {dropped_total} ids dropped (not DLC of that game or not listed)");
    Ok(())
}

/// Coverage verdicts and pass contents, both keyed by (game, pass).
type CoveredPasses = (
    HashMap<(u32, u32), Vec<String>>,
    HashMap<(u32, u32), Vec<u32>>,
);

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
) -> AppResult<CoveredPasses> {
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
        return Ok((HashMap::new(), HashMap::new()));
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
    Ok((
        pass_coverage(items, dlc_by_game, owned, &en, &descs),
        pass_includes(items, dlc_by_game, owned, &en, &descs),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sources::steam::OwnedGame;
    fn bundle(id: u32, apps: &[u32]) -> SteamBundle {
        SteamBundle {
            bundleid: id,
            name: format!("B{id}"),
            included_appids: apps.to_vec(),
            final_price: 1000,
            bundle_discount_pct: 20,
            must_purchase_as_set: false,
        }
    }
    fn item(game: u32, dlc: u32) -> MissingDlc {
        MissingDlc {
            game_appid: game,
            game_name: format!("G{game}"),
            dlc: AppDetails {
                appid: dlc,
                name: format!("D{dlc}"),
                kind: "dlc".into(),
                is_free: false,
                dlc: vec![],
                price: None,
                header_image: None,
                parent: None,
                region_locked: false,
                coming_soon: false,
                release: None,
            },
            covered_by: vec![],
            includes: vec![],
        }
    }
    #[test]
    fn bundles_keep_two_or_more_missing_and_count_other_unowned() {
        let items = vec![item(1, 11), item(1, 12), item(1, 13), item(2, 21)];
        let owned: HashSet<u32> = [1, 14].into_iter().collect();
        let ids = HashMap::from([(1, vec![100, 101]), (2, vec![100, 101])]);
        let bundles = HashMap::from([
            // base game owned, DLC 14 owned, 99 is a game nobody scanned
            (100, bundle(100, &[1, 11, 12, 14, 99, 21])),
            (101, bundle(101, &[11, 15])),
        ]);
        let out = build_game_bundles(&items, &owned, &ids, &bundles);
        // Bundle 101 has a single missing DLC for game 1; game 2 has one in bundle 100.
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].game_appid, 1);
        assert_eq!(out[0].missing, vec![11, 12]);
        // 99 is unowned and not in the scan; 21 is another game's unowned DLC: both cost extra.
        assert_eq!(out[0].other_unowned, 2);
    }
    #[test]
    fn a_multi_game_bundle_is_attached_to_each_game_with_its_own_missing() {
        let items = vec![item(1, 11), item(1, 12), item(2, 21), item(2, 22)];
        let owned: HashSet<u32> = [1, 2].into_iter().collect();
        let ids = HashMap::from([(1, vec![100]), (2, vec![100])]);
        let bundles = HashMap::from([(100, bundle(100, &[1, 2, 11, 12, 21, 22]))]);
        let out = build_game_bundles(&items, &owned, &ids, &bundles);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].missing, vec![11, 12]);
        assert_eq!(out[1].game_appid, 2);
        assert_eq!(out[1].missing, vec![21, 22]);
        // Each game also pays for the other game's unowned DLCs when buying the bundle.
        assert_eq!(out[0].other_unowned, 2);
        assert_eq!(out[1].other_unowned, 2);
    }
    #[test]
    fn old_saved_scans_without_bundles_still_load() {
        let r: ScanResult =
            serde_json::from_str(r#"{"items":[],"failedGames":0,"failedItems":0}"#).unwrap();
        assert!(r.bundles.is_empty());
    }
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
    fn cancel_is_a_noop_when_idle_and_flips_while_running() {
        let st = ScanState::default();
        assert!(!st.cancel());
        assert!(!st.is_cancelled());
        {
            let _g = st.try_start().unwrap();
            assert!(st.cancel());
            assert!(st.is_cancelled());
        }
        // A cancel for the finished scan does not leak into the next one.
        let _g = st.try_start().unwrap();
        assert!(!st.is_cancelled());
    }
    #[tokio::test]
    async fn cancelled_future_resolves_after_cancel() {
        let st = ScanState::default();
        let _g = st.try_start().unwrap();
        st.cancel();
        // Cancel came before anyone waited: still resolves at once.
        tokio::time::timeout(std::time::Duration::from_secs(1), st.cancelled())
            .await
            .expect("resolves");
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
            coming_soon: false,
            release: None,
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
            includes: vec![],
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

    #[test]
    fn pass_includes_lists_named_missing_dlcs_and_tolerates_unknown_siblings() {
        let (mut items, lists, mut en, descs) = pass_fixture();
        for id in [11, 12] {
            items.push(MissingDlc {
                game_appid: 1,
                game_name: "Far Cry 4".into(),
                dlc: en[&id].clone(),
                covered_by: vec![],
                includes: vec![],
            });
        }
        en.remove(&13); // unknown sibling: still fine for includes
        let inc = pass_includes(&items, &lists, &HashSet::new(), &en, &descs);
        assert_eq!(inc[&(1, 10)], vec![11, 12]);
        // An owned named DLC is not listed.
        let inc = pass_includes(&items, &lists, &HashSet::from([11]), &en, &descs);
        assert_eq!(inc[&(1, 10)], vec![12]);
    }

    #[test]
    fn pass_includes_skips_non_passes_and_items_not_in_the_scan() {
        let (items, lists, en, descs) = pass_fixture();
        // 11 and 12 are not scan items (e.g. unlisted): nothing to compare.
        assert!(pass_includes(&items, &lists, &HashSet::new(), &en, &descs).is_empty());
        let (mut items, lists, mut en, descs) = pass_fixture();
        items[0].dlc.name = "Far Cry 4 - Hurk".into();
        en.get_mut(&10).unwrap().name = "Far Cry 4 - Hurk".into();
        assert!(pass_includes(&items, &lists, &HashSet::new(), &en, &descs).is_empty());
    }

    #[test]
    fn includes_only_fill_for_passes_that_are_not_covered() {
        let (mut items, ..) = pass_fixture();
        let key = (1, 10);
        let cov = HashMap::from([(key, vec!["A".to_string()])]);
        let inc = HashMap::from([(key, vec![11, 12])]);
        apply_verdicts(&mut items, &cov, &inc);
        assert_eq!(items[0].covered_by, vec!["A".to_string()]);
        assert!(items[0].includes.is_empty());
        let (mut items, ..) = pass_fixture();
        apply_verdicts(&mut items, &HashMap::new(), &inc);
        assert_eq!(items[0].includes, vec![11, 12]);
        assert!(items[0].covered_by.is_empty());
    }

    #[test]
    fn old_scans_without_includes_still_load() {
        let (items, ..) = pass_fixture();
        let mut v = serde_json::to_value(&items[0]).unwrap();
        v.as_object_mut().unwrap().remove("includes");
        let m: MissingDlc = serde_json::from_value(v).expect("loads without includes");
        assert!(m.includes.is_empty());
    }
}
