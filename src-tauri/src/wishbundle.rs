//! Official Steam bundles for the wishlist (item 95).
//!
//! The periodic check finds the bundles that hold wishlist items (`bundle_ids_for` is cached a
//! week per app, `bundle_details` a day per bundle), keeps the raw bundles on disk and judges them
//! with `bundle_value`, the single source for both the alert and the Wishlist screen. Ownership is
//! never asked here (that would make Steam show the user "in game"): the scan the user starts
//! stores the apps it knows are owned, and an app not known counts as NOT owned (worst case).

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::db::Db;
use crate::error::AppResult;
use crate::sources::steam::{AppDetails, Steam, SteamBundle};
use crate::watch::{
    Alert, AlertKind, BundleKey, bundle_url, is_muted, judge_bundle, load_bundle_state,
    saving_percent, store_bundle_state,
};

/// `game_appid` of the wishlist bundles in `bundle_state` (the scan's bundles always have a game).
pub const WISH_GAME: u32 = 0;
/// The raw bundles found for the wishlist (JSON `SavedBundles`).
pub const SAVED_KEY: &str = "last:wishbundles";
/// Apps of those bundles the scan knew to be owned (JSON `Vec<u32>`).
pub const OWNED_KEY: &str = "owned:wishbundles";

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SavedBundles {
    pub bundles: Vec<SteamBundle>,
    /// Unix seconds of the last complete refresh.
    #[serde(default)]
    pub at: i64,
}

/// What a bundle is worth for the wishlist items it holds (cents of `currency`).
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BundleValue {
    pub bundleid: u32,
    pub name: String,
    /// The wishlist items it holds that count (not muted, not free, priced), dearest first.
    pub wanted: Vec<u32>,
    /// The dearest of `wanted`: its cover and click stand for the bundle.
    pub top_appid: u32,
    /// Sum of the current prices of `wanted`.
    pub separate: i64,
    /// What Steam charges for the bundle in the user's situation.
    pub paid: i64,
    /// `separate - paid`; the screen and the alerts only use it when positive.
    pub saving: i64,
    pub saving_pct: u32,
    /// Items that come along and are neither wanted nor known to be owned.
    pub extra: u32,
    /// Steam sells it only whole.
    pub whole_only: bool,
    pub currency: String,
    pub discount_pct: u32,
}

fn price_of(d: &AppDetails) -> Option<(i64, &str)> {
    d.price.as_ref().map(|p| (p.final_, p.currency.as_str()))
}

/// The value of one bundle for the wishlist, None when it holds no wanted item.
/// `wishlist` maps ids to the current details (the newest price known); `owned` is what the last
/// scan knew to be owned (an unknown app counts as not owned).
pub fn bundle_value(
    b: &SteamBundle,
    wishlist: &HashMap<u32, &AppDetails>,
    muted: &dyn Fn(&AppDetails) -> bool,
    owned: &HashSet<u32>,
) -> Option<BundleValue> {
    let mut seen = HashSet::new();
    let ids: Vec<u32> = b
        .included_appids
        .iter()
        .copied()
        .filter(|a| seen.insert(*a))
        .collect();
    let candidates = |ids: &[u32]| -> Vec<(u32, i64, String)> {
        ids.iter()
            .filter_map(|id| {
                let d = wishlist.get(id)?;
                if muted(d) || d.is_free {
                    return None;
                }
                let (p, c) = price_of(d)?;
                Some((*id, p, c.to_string()))
            })
            .collect()
    };
    let cands = candidates(&ids);
    // Same currency only: the first candidate (in bundle order) sets it.
    let currency = cands.first()?.2.clone();
    let mut wanted: Vec<(u32, i64)> = cands
        .into_iter()
        .filter(|c| c.2 == currency)
        .map(|c| (c.0, c.1))
        .collect();
    wanted.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let want_ids: HashSet<u32> = wanted.iter().map(|w| w.0).collect();
    // Wishlist items that do not count (no price, coming soon, muted, free, other currency) are
    // "others not owned" like any unknown app.
    let others = ids
        .iter()
        .filter(|id| !want_ids.contains(id))
        .filter(|id| wishlist.contains_key(id) || !owned.contains(id))
        .count() as u32;
    let owned_here = ids
        .iter()
        .filter(|id| !want_ids.contains(id) && !wishlist.contains_key(id) && owned.contains(id))
        .count();
    let separate: i64 = wanted.iter().map(|w| w.1).sum();
    let paid = if b.must_purchase_as_set || others > 0 || owned_here == 0 {
        b.final_price
    } else {
        // Completing a collection: Steam gives the bundle discount on what is still missing.
        (separate * i64::from(100 - b.bundle_discount_pct.min(100)) + 50) / 100
    };
    Some(BundleValue {
        bundleid: b.bundleid,
        name: b.name.clone(),
        top_appid: wanted[0].0,
        wanted: wanted.iter().map(|w| w.0).collect(),
        separate,
        paid,
        saving: separate - paid,
        saving_pct: saving_percent(separate, paid),
        extra: others,
        whole_only: b.must_purchase_as_set,
        currency,
        discount_pct: b.bundle_discount_pct,
    })
}

/// Bundles holding the same wanted items are one choice: keeps the cheapest of each group.
pub fn dedupe_equivalent(values: Vec<BundleValue>) -> Vec<BundleValue> {
    let mut best: HashMap<Vec<u32>, BundleValue> = HashMap::new();
    for v in values {
        let mut key = v.wanted.clone();
        key.sort_unstable();
        match best.get(&key) {
            Some(cur) if (cur.paid, cur.bundleid) <= (v.paid, v.bundleid) => {}
            _ => {
                best.insert(key, v);
            }
        }
    }
    let mut out: Vec<BundleValue> = best.into_values().collect();
    out.sort_by(|a, b| b.saving.cmp(&a.saving).then(a.bundleid.cmp(&b.bundleid)));
    out
}

/// What the screen shows: bundles that really save, equivalents collapsed, biggest saving first.
pub fn screen_values(
    saved: &[SteamBundle],
    wishlist: &HashMap<u32, &AppDetails>,
    muted: &dyn Fn(&AppDetails) -> bool,
    owned: &HashSet<u32>,
) -> Vec<BundleValue> {
    let all = saved
        .iter()
        .filter_map(|b| bundle_value(b, wishlist, muted, owned))
        .collect();
    dedupe_equivalent(all)
        .into_iter()
        .filter(|v| v.saving > 0)
        .collect()
}

/// The new saved list: what Steam returned now, plus the saved bundles `keep` says to hold on to
/// (a call failed or Steam asked to stop, so they could not be read again).
pub fn merge_saved(
    fresh: Vec<SteamBundle>,
    saved: &[SteamBundle],
    keep: impl Fn(&SteamBundle) -> bool,
) -> Vec<SteamBundle> {
    let mut out = fresh;
    let have: HashSet<u32> = out.iter().map(|b| b.bundleid).collect();
    out.extend(
        saved
            .iter()
            .filter(|b| !have.contains(&b.bundleid) && keep(b))
            .cloned(),
    );
    out.sort_by_key(|b| b.bundleid);
    out
}

/// How long a bundle Steam did not answer for may stay in the saved result (seconds).
const RETAIN_SECS: i64 = 7 * 24 * 3600;
/// Most bundle alerts one check raises (overlapping bundles of a franchise would flood).
const MAX_WISH_ALERTS: usize = 5;

/// The alerts of a check and the state changes (None = forget). The first time a bundle is seen
/// only records; one alert per bundle; bundles of `skip` (an item failed to be priced) keep their
/// state; bundles that no longer count are forgotten.
pub fn wish_alerts(
    values: &[BundleValue],
    names: &HashMap<u32, String>,
    prev: &HashMap<BundleKey, u32>,
    skip: &HashSet<u32>,
    threshold: u32,
) -> (Vec<Alert>, Vec<(BundleKey, Option<u32>)>) {
    let mut alerts = Vec::new();
    let mut states = Vec::new();
    let live: HashSet<u32> = values.iter().map(|v| v.bundleid).collect();
    let mut gone: Vec<BundleKey> = prev
        .keys()
        .filter(|k| k.1 == WISH_GAME && !live.contains(&k.0) && !skip.contains(&k.0))
        .copied()
        .collect();
    gone.sort_unstable();
    states.extend(gone.into_iter().map(|k| (k, None)));
    // One alert per top item (overlapping bundles of a franchise): `values` come biggest saving
    // first, so the best one speaks and the others only record their state.
    let mut spoke: HashSet<u32> = HashSet::new();
    for v in values.iter().filter(|v| !skip.contains(&v.bundleid)) {
        let key = (v.bundleid, WISH_GAME);
        let (alert, state) = judge_bundle(prev.get(&key).copied(), v.saving_pct, threshold);
        states.push((key, state));
        if let Some(pct) = alert {
            if alerts.len() >= MAX_WISH_ALERTS || !spoke.insert(v.top_appid) {
                continue;
            }
            alerts.push(Alert {
                appid: v.top_appid,
                name: names.get(&v.top_appid).cloned().unwrap_or_default(),
                kind: AlertKind::Bundle,
                discount: pct,
                price: v.paid,
                currency: v.currency.clone(),
                steam_price: Some(v.separate),
                url: Some(bundle_url(v.bundleid)),
                bundle_name: Some(v.name.clone()),
                low_price: None,
                bundle_items: Some(v.wanted.len() as u32),
                outside_at: None,
            });
        }
    }
    (alerts, states)
}

pub fn load_saved(db: &Db) -> SavedBundles {
    db.cache_get_aged(SAVED_KEY)
        .ok()
        .flatten()
        .and_then(|(v, _)| serde_json::from_str(&v).ok())
        .unwrap_or_default()
}

pub fn known_owned(db: &Db) -> HashSet<u32> {
    db.cache_get_aged(OWNED_KEY)
        .ok()
        .flatten()
        .and_then(|(v, _)| serde_json::from_str::<Vec<u32>>(&v).ok())
        .unwrap_or_default()
        .into_iter()
        .collect()
}

/// Every app the saved bundles hold: what the scan asks Steam about in its own ownership call.
pub fn saved_apps(db: &Db) -> Vec<u32> {
    let mut v: Vec<u32> = load_saved(db)
        .bundles
        .iter()
        .flat_map(|b| b.included_appids.iter().copied())
        .collect();
    v.sort_unstable();
    v.dedup();
    v
}

/// Keeps, of the apps asked about, the ones known to be owned (replaces the stored set).
pub fn store_known_owned(db: &Db, asked: &[u32], owned: &HashSet<u32>) {
    let mut v: Vec<u32> = asked
        .iter()
        .copied()
        .filter(|a| owned.contains(a))
        .collect();
    v.sort_unstable();
    v.dedup();
    if let Err(e) = serde_json::to_string(&v)
        .map_err(crate::error::AppError::from)
        .and_then(|j| db.cache_put(OWNED_KEY, &j))
    {
        log::warn!("could not keep the owned bundle apps: {e}");
    }
}

/// The result of `refresh`: the saved bundles and the ids Steam answered for in this check
/// (None: nothing was asked or the call failed, so nothing may be judged).
pub struct Refreshed {
    pub saved: SavedBundles,
    pub fetched: Option<HashSet<u32>>,
}

/// Finds the bundles of the wishlist `ids` and saves them. Never fails the check: on a Steam
/// failure or pause the last saved result stays. Calls Steam only through its cached, paced
/// methods (about a dozen calls a day, fewer than 20 a week with the caches warm).
pub async fn refresh(steam: &Steam, db: &Db, cc: &str, ids: &[u32]) -> Refreshed {
    let saved = load_saved(db);
    let idle = |saved: SavedBundles| Refreshed {
        saved,
        fetched: None,
    };
    if ids.is_empty() || steam.paused_until().is_some() {
        return idle(saved);
    }
    let by_app = match steam.bundle_ids_for(db, ids, cc, |_, _| {}).await {
        Ok(m) => m,
        Err(e) => {
            log::warn!("wishlist bundles skipped: {e}");
            return idle(saved);
        }
    };
    let missing_apps: HashSet<u32> = ids
        .iter()
        .copied()
        .filter(|id| !by_app.contains_key(id))
        .collect();
    let mut bundle_ids: Vec<u32> = by_app.values().flatten().copied().collect();
    bundle_ids.sort_unstable();
    bundle_ids.dedup();
    let mut missing_bundles: HashSet<u32> = HashSet::new();
    let fresh: Vec<SteamBundle> = if bundle_ids.is_empty() {
        Vec::new()
    } else {
        match steam.bundle_details(db, &bundle_ids, cc, |_, _| {}).await {
            Ok(d) => {
                missing_bundles = bundle_ids
                    .iter()
                    .copied()
                    .filter(|b| !d.contains_key(b))
                    .collect();
                d.into_values().collect()
            }
            Err(e) => {
                log::warn!("wishlist bundle details skipped: {e}");
                return idle(saved);
            }
        }
    };
    let fetched: HashSet<u32> = fresh.iter().map(|b| b.bundleid).collect();
    let now = crate::watch::now();
    let complete = missing_apps.is_empty() && missing_bundles.is_empty();
    // A bundle Steam did not answer for stays only for a while: it may be a gap, or it may be gone.
    let recent = now - saved.at < RETAIN_SECS;
    let keep = |b: &SteamBundle| {
        recent
            && (missing_bundles.contains(&b.bundleid)
                || b.included_appids.iter().any(|a| missing_apps.contains(a)))
    };
    let bundles = merge_saved(fresh, &saved.bundles, keep);
    if bundles == saved.bundles && (!complete || saved.at > 0) {
        return Refreshed {
            saved,
            fetched: Some(fetched),
        };
    }
    let next = SavedBundles {
        bundles,
        // The time of the last complete refresh; an incomplete one does not renew the retention.
        at: if complete { now } else { saved.at },
    };
    match serde_json::to_string(&next) {
        Ok(j) => {
            if let Err(e) = db.cache_put(SAVED_KEY, &j) {
                log::warn!("could not keep the wishlist bundles: {e}");
            }
        }
        Err(e) => log::warn!("could not keep the wishlist bundles: {e}"),
    }
    Refreshed {
        saved: next,
        fetched: Some(fetched),
    }
}

/// The wishlist bundle step of a check: refreshes the bundles, judges them and stores the states.
/// `wishlist` holds the items priced in this check; `listed` is the whole wishlist that was read
/// (an empty one, which Steam returns for a moment sometimes, judges nothing); `failed` the ids
/// whose price batch failed.
#[allow(clippy::too_many_arguments)]
pub async fn step(
    steam: &Steam,
    db: &Db,
    cc: &str,
    wishlist: &HashMap<u32, &AppDetails>,
    listed: &HashSet<u32>,
    muted: &HashSet<u32>,
    failed: &HashSet<u32>,
    threshold: u32,
) -> Vec<Alert> {
    if listed.is_empty() {
        return Vec::new();
    }
    let is_mut = |d: &AppDetails| is_muted(muted, d);
    // The whole list, not only what was priced now: a failed batch, a muted item or a gap must not
    // make a bundle vanish. Priced items that are free or have no price have no bundle to save on.
    let mut ids: Vec<u32> = listed
        .iter()
        .copied()
        .filter(|id| {
            wishlist
                .get(id)
                .is_none_or(|d| !d.is_free && d.price.is_some())
        })
        .collect();
    ids.sort_unstable();
    let r = refresh(steam, db, cc, &ids).await;
    let Some(fetched) = r.fetched else {
        return Vec::new();
    };
    judge(db, &r.saved, &fetched, wishlist, &is_mut, failed, threshold)
}

/// The judging half of `step`, without the network. Only the bundles Steam answered for in this
/// check (`fetched`) are judged: the others keep their state, their price may be old.
pub fn judge(
    db: &Db,
    saved: &SavedBundles,
    fetched: &HashSet<u32>,
    wishlist: &HashMap<u32, &AppDetails>,
    muted: &dyn Fn(&AppDetails) -> bool,
    failed: &HashSet<u32>,
    threshold: u32,
) -> Vec<Alert> {
    let owned = known_owned(db);
    let all = saved
        .bundles
        .iter()
        .filter(|b| fetched.contains(&b.bundleid))
        .filter_map(|b| bundle_value(b, wishlist, muted, &owned))
        .collect();
    let values = dedupe_equivalent(all);
    let skip: HashSet<u32> = saved
        .bundles
        .iter()
        .filter(|b| {
            !fetched.contains(&b.bundleid) || b.included_appids.iter().any(|a| failed.contains(a))
        })
        .map(|b| b.bundleid)
        .collect();
    let prev = match load_bundle_state(db) {
        Ok(p) => p,
        Err(e) => {
            log::warn!("wishlist bundle state unreadable: {e}");
            return Vec::new();
        }
    };
    let names: HashMap<u32, String> = wishlist
        .values()
        .map(|d| (d.appid, d.name.clone()))
        .collect();
    let (alerts, states) = wish_alerts(&values, &names, &prev, &skip, threshold);
    if let Err(e) = store_bundle_state(db, &states) {
        log::warn!("could not store the wishlist bundle state: {e}");
    }
    alerts
}

/// Forgets the saved bundles and the owned apps (another account or region).
pub fn clear(db: &Db) -> AppResult<()> {
    db.cache_delete(SAVED_KEY)?;
    db.cache_delete(OWNED_KEY)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sources::steam::Price;

    fn item(appid: u32, final_: Option<i64>) -> AppDetails {
        AppDetails {
            appid,
            name: format!("Item {appid}"),
            kind: "game".into(),
            is_free: false,
            dlc: vec![],
            price: final_.map(|f| Price {
                currency: "BRL".into(),
                initial: f,
                final_: f,
                discount_percent: 0,
            }),
            header_image: None,
            parent: None,
            region_locked: false,
            coming_soon: false,
            release: None,
        }
    }

    fn bundle(id: u32, apps: &[u32], price: i64, disc: u32, whole: bool) -> SteamBundle {
        SteamBundle {
            bundleid: id,
            name: format!("Bundle {id}"),
            included_appids: apps.to_vec(),
            final_price: price,
            bundle_discount_pct: disc,
            must_purchase_as_set: whole,
        }
    }

    struct World(Vec<AppDetails>);
    impl World {
        fn map(&self) -> HashMap<u32, &AppDetails> {
            self.0.iter().map(|d| (d.appid, d)).collect()
        }
    }
    fn none(_: &AppDetails) -> bool {
        false
    }
    fn set(v: &[u32]) -> HashSet<u32> {
        v.iter().copied().collect()
    }

    #[test]
    fn nothing_owned_pays_the_bundle_price() {
        let w = World(vec![item(1, Some(5000)), item(2, Some(3000))]);
        let b = bundle(9, &[1, 2], 6000, 25, false);
        let v = bundle_value(&b, &w.map(), &none, &set(&[])).unwrap();
        assert_eq!(
            (v.separate, v.paid, v.saving, v.saving_pct),
            (8000, 6000, 2000, 25)
        );
        assert_eq!((v.extra, v.top_appid, v.wanted.clone()), (0, 1, vec![1, 2]));
    }

    #[test]
    fn some_owned_and_no_others_gets_the_collection_discount() {
        // 3 apps: two wished (80,00), one owned. Complete the collection: 20% off the missing.
        let w = World(vec![item(1, Some(5000)), item(2, Some(3000))]);
        let b = bundle(9, &[1, 2, 3], 9000, 20, false);
        let v = bundle_value(&b, &w.map(), &none, &set(&[3])).unwrap();
        assert_eq!((v.paid, v.saving, v.extra), (6400, 1600, 0));
    }

    #[test]
    fn whole_only_always_pays_the_bundle_price() {
        let w = World(vec![item(1, Some(5000)), item(2, Some(3000))]);
        let b = bundle(9, &[1, 2, 3], 9000, 20, true);
        let v = bundle_value(&b, &w.map(), &none, &set(&[3])).unwrap();
        assert_eq!((v.paid, v.saving, v.whole_only), (9000, -1000, true));
        assert!(screen_values(&[b], &w.map(), &none, &set(&[3])).is_empty());
    }

    #[test]
    fn unknown_other_items_count_as_not_owned() {
        let w = World(vec![item(1, Some(5000)), item(2, Some(3000))]);
        // App 3 is not on the list and not known as owned: it comes along, the bundle price applies.
        let b = bundle(9, &[1, 2, 3], 7000, 20, false);
        let v = bundle_value(&b, &w.map(), &none, &set(&[])).unwrap();
        assert_eq!((v.paid, v.extra, v.saving), (7000, 1, 1000));
        // Owned app 4 plus unknown 3: others > 0 still pays the bundle price.
        let b = bundle(9, &[1, 2, 3, 4], 7000, 20, false);
        let v = bundle_value(&b, &w.map(), &none, &set(&[4])).unwrap();
        assert_eq!((v.paid, v.extra), (7000, 1));
    }

    #[test]
    fn extras_with_a_positive_saving_are_still_shown() {
        let w = World(vec![item(1, Some(5000))]);
        let b = bundle(9, &[1, 2, 3], 4000, 40, false);
        let v = screen_values(&[b], &w.map(), &none, &set(&[]));
        assert_eq!(v.len(), 1);
        assert_eq!((v[0].extra, v[0].saving), (2, 1000));
    }

    #[test]
    fn unpriced_coming_soon_or_muted_wishlist_items_are_others() {
        let mut soon = item(3, None);
        soon.coming_soon = true;
        let w = World(vec![item(1, Some(5000)), item(2, Some(3000)), soon]);
        let b = bundle(9, &[1, 2, 3], 6000, 20, false);
        let v = bundle_value(&b, &w.map(), &none, &set(&[])).unwrap();
        assert_eq!((v.wanted.clone(), v.extra, v.paid), (vec![1, 2], 1, 6000));
        // Muted: item 2 leaves the wanted ones and becomes an "other".
        let muted = |d: &AppDetails| d.appid == 2;
        let v = bundle_value(&b, &w.map(), &muted, &set(&[])).unwrap();
        assert_eq!((v.wanted.clone(), v.extra, v.separate), (vec![1], 2, 5000));
        // Everything muted: no value at all.
        let all = |_: &AppDetails| true;
        assert!(bundle_value(&b, &w.map(), &all, &set(&[])).is_none());
    }

    #[test]
    fn free_and_other_currency_items_are_not_wanted() {
        let mut free = item(3, Some(0));
        free.is_free = true;
        let mut usd = item(4, Some(1000));
        usd.price.as_mut().unwrap().currency = "USD".into();
        let w = World(vec![item(1, Some(5000)), free, usd]);
        let b = bundle(9, &[1, 3, 4], 5500, 10, false);
        let v = bundle_value(&b, &w.map(), &none, &set(&[])).unwrap();
        assert_eq!(
            (v.wanted.clone(), v.extra, v.currency.as_str()),
            (vec![1], 2, "BRL")
        );
    }

    #[test]
    fn a_single_wanted_item_counts_and_zero_or_negative_saving_is_hidden() {
        let w = World(vec![item(1, Some(5000))]);
        let good = bundle(1, &[1, 2], 3000, 30, false);
        let same = bundle(2, &[1, 2], 5000, 0, false);
        let worse = bundle(3, &[1, 2], 6000, 0, false);
        assert_eq!(
            screen_values(std::slice::from_ref(&good), &w.map(), &none, &set(&[])).len(),
            1
        );
        assert!(screen_values(std::slice::from_ref(&same), &w.map(), &none, &set(&[])).is_empty());
        assert!(screen_values(std::slice::from_ref(&worse), &w.map(), &none, &set(&[])).is_empty());
        // The value is still computed (state keeps the zero).
        assert_eq!(
            bundle_value(&same, &w.map(), &none, &set(&[]))
                .unwrap()
                .saving_pct,
            0
        );
    }

    #[test]
    fn equivalent_bundles_show_the_cheapest_and_the_list_is_sorted() {
        let w = World(vec![
            item(1, Some(5000)),
            item(2, Some(3000)),
            item(5, Some(9000)),
            item(6, Some(1000)),
        ]);
        let a = bundle(1, &[1, 2], 7000, 0, false);
        let b = bundle(2, &[1, 2, 7], 6000, 0, false);
        let c = bundle(3, &[5, 6], 8000, 0, false);
        let out = screen_values(&[a, b, c], &w.map(), &none, &set(&[]));
        let got: Vec<(u32, i64)> = out.iter().map(|v| (v.bundleid, v.saving)).collect();
        assert_eq!(got, vec![(2, 2000), (3, 2000)]);
    }

    #[test]
    fn a_bundle_price_is_never_used_as_an_item_price() {
        // The item has no price of its own: the bundle price must not stand in for it.
        let w = World(vec![item(1, None)]);
        let b = bundle(9, &[1, 2], 1000, 50, false);
        assert!(bundle_value(&b, &w.map(), &none, &set(&[])).is_none());
    }

    fn value(id: u32, pct_sep: i64, paid: i64) -> BundleValue {
        BundleValue {
            bundleid: id,
            name: format!("Bundle {id}"),
            wanted: vec![10 + id, 20 + id],
            top_appid: 10 + id,
            separate: pct_sep,
            paid,
            saving: pct_sep - paid,
            saving_pct: saving_percent(pct_sep, paid),
            extra: 0,
            whole_only: false,
            currency: "BRL".into(),
            discount_pct: 0,
        }
    }

    #[test]
    fn first_sight_only_records_then_alerts_on_reaching_the_limit() {
        let names: HashMap<u32, String> = [(11, "Top".to_string())].into();
        let v = [value(1, 10000, 7000)]; // 30 %
        let (a, s) = wish_alerts(&v, &names, &HashMap::new(), &HashSet::new(), 20);
        assert!(a.is_empty());
        assert_eq!(s, vec![((1, WISH_GAME), Some(30))]);
        // Was 10 %, now 30 % with the limit at 20 %: alert, one per bundle.
        let prev: HashMap<BundleKey, u32> = [((1, WISH_GAME), 10)].into();
        let (a, s) = wish_alerts(&v, &names, &prev, &HashSet::new(), 20);
        assert_eq!(s, vec![((1, WISH_GAME), Some(30))]);
        assert_eq!(a.len(), 1);
        let al = &a[0];
        assert_eq!(
            (al.appid, al.kind, al.discount, al.price),
            (11, AlertKind::Bundle, 30, 7000)
        );
        assert_eq!((al.steam_price, al.bundle_items), (Some(10000), Some(2)));
        assert_eq!(al.name, "Top");
        assert_eq!(
            al.url.as_deref(),
            Some("https://store.steampowered.com/bundle/1/")
        );
        // Off: nothing, the state is kept.
        let (a, s) = wish_alerts(&v, &names, &prev, &HashSet::new(), 0);
        assert!(a.is_empty());
        assert_eq!(s, vec![((1, WISH_GAME), Some(10))]);
    }

    #[test]
    fn gone_bundles_are_forgotten_but_skipped_and_scan_ones_are_kept() {
        let prev: HashMap<BundleKey, u32> = [
            ((1, WISH_GAME), 30),
            ((2, WISH_GAME), 30),
            ((3, WISH_GAME), 30),
            ((4, 777), 30), // a scan bundle of a game: never touched here
        ]
        .into();
        let skip: HashSet<u32> = [3].into();
        let (_, s) = wish_alerts(&[value(1, 10000, 7000)], &HashMap::new(), &prev, &skip, 20);
        assert_eq!(s, vec![((2, WISH_GAME), None), ((1, WISH_GAME), Some(30))]);
    }

    #[test]
    fn scan_state_and_wishlist_state_do_not_erase_each_other() {
        use crate::scan::GameBundle;
        use crate::watch::stale_bundle_states;
        let prev: HashMap<BundleKey, u32> =
            [((1, WISH_GAME), 30), ((5, 100), 40), ((6, 100), 40)].into();
        let scanned = vec![GameBundle {
            game_appid: 100,
            bundleid: 5,
            name: "B".into(),
            missing: vec![1, 2],
            other_unowned: 0,
            final_price: 1,
            bundle_discount_pct: 0,
            must_purchase_as_set: false,
        }];
        // Only the scan's own stale row goes; the wishlist one stays.
        assert_eq!(stale_bundle_states(&prev, &scanned), vec![((6, 100), None)]);
    }

    #[test]
    fn overlapping_bundles_raise_one_alert_per_top_item_and_a_capped_total() {
        let names: HashMap<u32, String> = HashMap::new();
        let mut a = value(1, 10000, 6000);
        let mut b = value(2, 10000, 7000);
        a.top_appid = 50;
        b.top_appid = 50;
        let prev: HashMap<BundleKey, u32> = [((1, WISH_GAME), 0), ((2, WISH_GAME), 0)].into();
        let (al, st) = wish_alerts(&[a, b], &names, &prev, &HashSet::new(), 20);
        assert_eq!(al.len(), 1);
        assert_eq!(al[0].price, 6000);
        assert_eq!(st.len(), 2, "both record their state");
        let many: Vec<BundleValue> = (1..=9u32)
            .map(|i| {
                let mut v = value(i, 10000, 6000);
                v.top_appid = 100 + i;
                v
            })
            .collect();
        let prev: HashMap<BundleKey, u32> = (1..=9u32).map(|i| ((i, WISH_GAME), 0)).collect();
        let (al, _) = wish_alerts(&many, &names, &prev, &HashSet::new(), 20);
        assert_eq!(al.len(), MAX_WISH_ALERTS);
    }

    #[test]
    fn bundles_not_fetched_this_check_are_neither_judged_nor_forgotten() {
        let db = Db::open_in_memory().unwrap();
        let w = World(vec![item(1, Some(5000)), item(2, Some(3000))]);
        let saved = SavedBundles {
            bundles: vec![bundle(9, &[1, 2], 5600, 0, false)],
            at: 1,
        };
        judge(
            &db,
            &saved,
            &set(&[9]),
            &w.map(),
            &none,
            &HashSet::new(),
            20,
        );
        // Steam paused: nothing fetched; prices of the items changed, the bundle price is old.
        let w2 = World(vec![item(1, Some(9000)), item(2, Some(9000))]);
        let a = judge(
            &db,
            &saved,
            &set(&[]),
            &w2.map(),
            &none,
            &HashSet::new(),
            20,
        );
        assert!(a.is_empty());
        assert_eq!(
            load_bundle_state(&db).unwrap().get(&(9, WISH_GAME)),
            Some(&30)
        );
    }

    #[test]
    fn a_failed_refresh_keeps_the_saved_bundles() {
        let old = vec![
            bundle(1, &[1, 2], 1, 0, false),
            bundle(2, &[3, 4], 1, 0, false),
        ];
        let fresh = vec![bundle(2, &[3, 4], 5, 0, false)];
        let got = merge_saved(fresh.clone(), &old, |_| true);
        assert_eq!(
            got.iter()
                .map(|b| (b.bundleid, b.final_price))
                .collect::<Vec<_>>(),
            vec![(1, 1), (2, 5)]
        );
        // Complete: the old one that Steam no longer returns goes away.
        let got = merge_saved(fresh, &old, |_| false);
        assert_eq!(got.iter().map(|b| b.bundleid).collect::<Vec<_>>(), vec![2]);
    }

    #[test]
    fn judge_stores_state_apart_and_records_first_sight_silently() {
        let db = Db::open_in_memory().unwrap();
        let w = World(vec![item(1, Some(5000)), item(2, Some(3000))]);
        let saved = SavedBundles {
            bundles: vec![bundle(9, &[1, 2], 5600, 0, false)], // 30 % under 8000
            at: 1,
        };
        // A scan row of the same bundle id for a game must survive.
        store_bundle_state(&db, &[((9, 100), Some(55))]).unwrap();
        let a = judge(
            &db,
            &saved,
            &set(&[9]),
            &w.map(),
            &none,
            &HashSet::new(),
            20,
        );
        assert!(a.is_empty(), "first sight records only");
        let st = load_bundle_state(&db).unwrap();
        assert_eq!(st.get(&(9, WISH_GAME)), Some(&30));
        assert_eq!(st.get(&(9, 100)), Some(&55));
        // A failed item of the bundle keeps the state untouched.
        let cheaper = SavedBundles {
            bundles: vec![bundle(9, &[1, 2], 1000, 0, false)],
            at: 2,
        };
        let a = judge(&db, &cheaper, &set(&[9]), &w.map(), &none, &set(&[2]), 20);
        assert!(a.is_empty());
        assert_eq!(
            load_bundle_state(&db).unwrap().get(&(9, WISH_GAME)),
            Some(&30)
        );
        // Without the failure the jump from 30 to 87 alerts (grew by 10+ points).
        let a = judge(
            &db,
            &cheaper,
            &set(&[9]),
            &w.map(),
            &none,
            &HashSet::new(),
            20,
        );
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].bundle_items, Some(2));
    }

    #[test]
    fn owned_set_round_trips_and_keeps_only_asked_apps() {
        let db = Db::open_in_memory().unwrap();
        assert!(known_owned(&db).is_empty());
        store_known_owned(&db, &[1, 2, 3], &set(&[2, 3, 99]));
        assert_eq!(known_owned(&db), set(&[2, 3]));
        db.cache_put(
            SAVED_KEY,
            &serde_json::to_string(&SavedBundles {
                bundles: vec![bundle(1, &[5, 6], 1, 0, false)],
                at: 1,
            })
            .unwrap(),
        )
        .unwrap();
        assert_eq!(saved_apps(&db), vec![5, 6]);
        clear(&db).unwrap();
        assert!(known_owned(&db).is_empty() && load_saved(&db).bundles.is_empty());
    }

    #[test]
    fn old_alerts_without_the_new_field_still_load() {
        let json =
            r#"{"appid":1,"name":"A","kind":"bundle","discount":10,"price":1,"currency":"BRL"}"#;
        let a: Alert = serde_json::from_str(json).unwrap();
        assert_eq!(a.bundle_items, None);
    }

    #[test]
    fn the_automatic_check_never_asks_steam_who_owns_what() {
        // `owned_subset` makes Steam show the user as "in game": only the scan (the user's own
        // action) may call it. Production code of these two files must not mention it.
        // The tests of `watch.rs` live in their own file, so that one is read whole. Never cut at
        // the first `#[cfg(test)]`: a test helper in the middle would hide the code after it.
        let wish = include_str!("wishbundle.rs")
            .split("\nmod tests")
            .next()
            .unwrap();
        for (prod, near_the_end) in [
            (include_str!("watch.rs"), "async fn check_into"),
            (wish, "pub fn clear("),
        ] {
            assert!(
                prod.contains(near_the_end),
                "the guard must see all the code"
            );
            assert!(!prod.contains("owned_subset"));
        }
    }
}
