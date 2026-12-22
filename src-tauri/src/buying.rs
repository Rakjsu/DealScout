//! The "I will buy this" marks (items 112 and 113): a list the user keeps by hand or lets the
//! budget pick. Only the user changes it; checks, cache cleaning and account or region changes
//! leave it alone. It is a plain setting, so no table changes.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::db::Db;
use crate::error::{AppError, AppResult};
use crate::sources::steam::AppDetails;

/// Setting that holds the list (JSON array of `Buying`).
const BUYING_SETTING: &str = "buying";
/// Most marks the list keeps.
pub const MAX_BUYING: usize = 2000;
const MAX_BUYING_NAME: usize = 200;

/// One marked item. `dlc`: it came from the missing-DLC list (false = the wishlist). `auto`: the
/// budget picked it (false = marked by hand).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Buying {
    pub appid: u32,
    pub name: String,
    #[serde(default)]
    pub dlc: bool,
    #[serde(default)]
    pub auto: bool,
}

/// Where a mark stands against the saved lists and the prices.
#[derive(Serialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum BuyingState {
    OnSale,
    OffSale,
    /// Left the list it came from (bought or removed).
    Gone,
}

/// A mark plus its state, as the screen gets it.
#[derive(Serialize, Debug, PartialEq)]
pub struct BuyingView {
    pub appid: u32,
    pub name: String,
    pub dlc: bool,
    pub auto: bool,
    pub state: BuyingState,
}

/// The saved list; one that no longer parses counts as empty (never logs the names).
pub fn buying_list(db: &Db) -> AppResult<Vec<Buying>> {
    let Some(raw) = db.get_setting(BUYING_SETTING)? else {
        return Ok(Vec::new());
    };
    Ok(serde_json::from_str(&raw).unwrap_or_else(|e| {
        log::warn!("buying list is damaged, treating it as empty: {e}");
        Vec::new()
    }))
}

/// Replaces the WHOLE list in one write, so a failure leaves the old list untouched. An id listed
/// twice stays once, with its last value, at the place of its last occurrence.
pub fn save_buying(db: &Db, items: Vec<Buying>) -> AppResult<()> {
    let mut seen = HashSet::new();
    let mut list = Vec::with_capacity(items.len());
    for mut it in items.into_iter().rev() {
        it.name = it.name.trim().chars().take(MAX_BUYING_NAME).collect();
        if it.appid == 0 || it.name.is_empty() {
            return Err(AppError::InvalidInput);
        }
        if seen.insert(it.appid) {
            list.push(it);
        }
    }
    if list.len() > MAX_BUYING {
        return Err(AppError::InvalidInput);
    }
    list.reverse();
    db.set_setting(BUYING_SETTING, &serde_json::to_string(&list)?)
}

/// Each mark with its state, in the saved order. `wishlist` / `scan` are the ids of the saved
/// lists (None = no copy saved, so a mark that came from it cannot be judged and is not "gone").
/// A wishlist mark leaves when it is off the saved wishlist even if the last scan still lists it:
/// the scan only changes when the user scans again.
pub fn views(
    items: &[Buying],
    wishlist: Option<&HashSet<u32>>,
    scan: Option<&HashSet<u32>>,
    on_sale: &HashSet<u32>,
) -> Vec<BuyingView> {
    items
        .iter()
        .map(|m| {
            let gone = if m.dlc {
                scan.is_some()
                    && !wishlist.is_some_and(|w| w.contains(&m.appid))
                    && !scan.is_some_and(|s| s.contains(&m.appid))
            } else {
                wishlist.is_some_and(|w| !w.contains(&m.appid))
            };
            let state = if gone {
                BuyingState::Gone
            } else if on_sale.contains(&m.appid) {
                BuyingState::OnSale
            } else {
                BuyingState::OffSale
            };
            BuyingView {
                appid: m.appid,
                name: m.name.clone(),
                dlc: m.dlc,
                auto: m.auto,
                state,
            }
        })
        .collect()
}

/// The base game of a DLC from any saved copy of it (one per language; copies from before the
/// field existed lack it). A key range keeps this to the matches instead of the whole table.
fn saved_parent(db: &Db, appid: u32) -> Option<u32> {
    db.cache_scan_prefix(&format!("item:{appid}:"))
        .ok()?
        .iter()
        .find_map(|(_, v)| serde_json::from_str::<AppDetails>(v).ok()?.parent)
}

/// The user's games from the saved answer, however old; None when there is none to trust.
fn saved_owned(db: &Db) -> Option<HashSet<u32>> {
    let id = db.get_setting("steam_id").ok().flatten()?;
    let (raw, _) = db.cache_get_aged(&format!("owned:{id}")).ok().flatten()?;
    let games = crate::sources::steam::parse_owned(&raw).ok()?;
    Some(games.into_iter().map(|g| g.appid).collect())
}

/// Which wishlist DLCs (id, parent when the item knows it) may not have their base game: the
/// parent is unknown, or the saved games do not list it. Nothing is read without candidates, and
/// the games only when some parent is known. No network.
pub fn needs_base(db: &Db, cands: &[(u32, Option<u32>)]) -> HashSet<u32> {
    let parents: Vec<(u32, Option<u32>)> = cands
        .iter()
        .map(|&(id, p)| (id, p.or_else(|| saved_parent(db, id))))
        .collect();
    let owned = if parents.iter().any(|(_, p)| p.is_some()) {
        saved_owned(db)
    } else {
        None
    };
    parents
        .into_iter()
        .filter(|(_, p)| match (p, &owned) {
            (Some(p), Some(o)) => !o.contains(p),
            _ => true,
        })
        .map(|(id, _)| id)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b(appid: u32, name: &str, dlc: bool) -> Buying {
        Buying {
            appid,
            name: name.into(),
            dlc,
            auto: false,
        }
    }
    fn set(v: &[u32]) -> HashSet<u32> {
        v.iter().copied().collect()
    }

    #[test]
    fn roundtrip_keeps_order_and_flags() {
        let db = Db::open_in_memory().unwrap();
        assert!(buying_list(&db).unwrap().is_empty());
        let mut a = b(7, " Seven ", true);
        a.auto = true;
        save_buying(&db, vec![a, b(3, "Three", false)]).unwrap();
        let got = buying_list(&db).unwrap();
        assert_eq!(got.len(), 2);
        assert_eq!((got[0].appid, got[0].name.as_str()), (7, "Seven"));
        assert!(got[0].dlc && got[0].auto);
        assert_eq!(got[1].appid, 3);
        assert!(!got[1].dlc && !got[1].auto);
    }

    #[test]
    fn old_entries_without_flags_read_as_false() {
        let db = Db::open_in_memory().unwrap();
        db.set_setting("buying", r#"[{"appid":5,"name":"X"}]"#)
            .unwrap();
        let got = buying_list(&db).unwrap();
        assert_eq!(got, vec![b(5, "X", false)]);
    }

    #[test]
    fn a_damaged_list_reads_as_empty() {
        let db = Db::open_in_memory().unwrap();
        db.set_setting("buying", "{not json").unwrap();
        assert!(buying_list(&db).unwrap().is_empty());
    }

    #[test]
    fn rejects_bad_entries_and_changes_nothing() {
        let db = Db::open_in_memory().unwrap();
        save_buying(&db, vec![b(1, "Keep", false)]).unwrap();
        assert!(matches!(
            save_buying(&db, vec![b(2, "Ok", false), b(0, "Zero", false)]),
            Err(AppError::InvalidInput)
        ));
        assert!(matches!(
            save_buying(&db, vec![b(2, "  ", false)]),
            Err(AppError::InvalidInput)
        ));
        assert_eq!(buying_list(&db).unwrap(), vec![b(1, "Keep", false)]);
    }

    #[test]
    fn truncates_long_names() {
        let db = Db::open_in_memory().unwrap();
        save_buying(&db, vec![b(1, &"é".repeat(300), false)]).unwrap();
        assert_eq!(buying_list(&db).unwrap()[0].name.chars().count(), 200);
    }

    #[test]
    fn a_repeated_id_stays_once_with_the_last_value() {
        let db = Db::open_in_memory().unwrap();
        save_buying(
            &db,
            vec![b(1, "Old", false), b(2, "Two", false), b(1, "New", true)],
        )
        .unwrap();
        let got = buying_list(&db).unwrap();
        assert_eq!(got, vec![b(2, "Two", false), b(1, "New", true)]);
    }

    #[test]
    fn the_limit_is_enforced_and_the_old_list_stays() {
        let db = Db::open_in_memory().unwrap();
        save_buying(&db, vec![b(1, "Keep", false)]).unwrap();
        let ok: Vec<Buying> = (1..=2000).map(|i| b(i, "n", false)).collect();
        save_buying(&db, ok).unwrap();
        let too_many: Vec<Buying> = (1..=2001).map(|i| b(i, "n", false)).collect();
        assert!(matches!(
            save_buying(&db, too_many),
            Err(AppError::InvalidInput)
        ));
        assert_eq!(buying_list(&db).unwrap().len(), 2000);
        save_buying(&db, vec![]).unwrap();
        assert!(buying_list(&db).unwrap().is_empty());
    }

    #[test]
    fn wishlist_marks_leave_when_off_the_saved_wishlist_even_if_in_the_scan() {
        let items = vec![b(1, "a", false), b(2, "b", false), b(3, "c", false)];
        let wish = set(&[1, 2]);
        let scan = set(&[3]); // 3 is a DLC of the scan, but the mark came from the wishlist
        let v = views(&items, Some(&wish), Some(&scan), &set(&[1]));
        let st: Vec<BuyingState> = v.iter().map(|x| x.state).collect();
        assert_eq!(
            st,
            vec![BuyingState::OnSale, BuyingState::OffSale, BuyingState::Gone]
        );
    }

    #[test]
    fn dlc_marks_stay_while_in_either_list() {
        let items = vec![
            b(1, "in wishlist", true),
            b(2, "in scan", true),
            b(3, "nowhere", true),
        ];
        let wish = set(&[1]);
        let scan = set(&[2]);
        let v = views(&items, Some(&wish), Some(&scan), &set(&[2]));
        let st: Vec<BuyingState> = v.iter().map(|x| x.state).collect();
        assert_eq!(
            st,
            vec![BuyingState::OffSale, BuyingState::OnSale, BuyingState::Gone]
        );
        // No scan saved: the DLC mark cannot be judged, so it is not gone.
        let v = views(&items, Some(&wish), None, &set(&[]));
        assert!(v.iter().all(|x| x.state == BuyingState::OffSale));
    }

    #[test]
    fn without_the_matching_list_nothing_is_gone() {
        let items = vec![b(1, "a", false), b(2, "b", true)];
        let v = views(&items, None, None, &set(&[2]));
        assert_eq!(v[0].state, BuyingState::OffSale);
        assert_eq!(v[1].state, BuyingState::OnSale);
        // Only a scan is saved: a wishlist mark still cannot be judged.
        let v = views(&items, None, Some(&set(&[])), &set(&[]));
        assert_eq!(v[0].state, BuyingState::OffSale);
        assert_eq!(v[1].state, BuyingState::Gone);
    }

    #[test]
    fn states_serialize_in_camel_case() {
        let v = views(&[b(1, "a", false)], None, None, &set(&[1]));
        let j = serde_json::to_value(&v).unwrap();
        assert_eq!(j[0]["state"], "onSale");
        assert_eq!(
            serde_json::to_value(BuyingState::OffSale).unwrap(),
            "offSale"
        );
        assert_eq!(serde_json::to_value(BuyingState::Gone).unwrap(), "gone");
    }

    fn details(appid: u32, parent: Option<u32>) -> AppDetails {
        AppDetails {
            appid,
            name: format!("Item {appid}"),
            kind: "dlc".into(),
            is_free: false,
            dlc: vec![],
            price: None,
            header_image: None,
            parent,
            region_locked: false,
            coming_soon: false,
            release: None,
        }
    }
    fn put_meta(db: &Db, id: u32, lang: &str, parent: Option<u32>) {
        db.cache_put(
            &format!("item:{id}:br:{lang}"),
            &serde_json::to_string(&details(id, parent)).unwrap(),
        )
        .unwrap();
    }
    fn put_owned(db: &Db, steam_id: &str, ids: &[u32]) {
        let games: Vec<String> = ids
            .iter()
            .map(|i| format!(r#"{{"appid":{i},"name":"G{i}"}}"#))
            .collect();
        db.cache_put(
            &format!("owned:{steam_id}"),
            &format!(r#"{{"response":{{"games":[{}]}}}}"#, games.join(",")),
        )
        .unwrap();
    }

    #[test]
    fn needs_base_when_the_parent_is_not_owned() {
        let db = Db::open_in_memory().unwrap();
        db.set_setting("steam_id", "1").unwrap();
        put_owned(&db, "1", &[100]);
        let got = needs_base(&db, &[(1, Some(100)), (2, Some(200))]);
        assert_eq!(got, set(&[2]));
    }

    #[test]
    fn the_parent_can_come_from_a_saved_meta_of_any_language() {
        let db = Db::open_in_memory().unwrap();
        db.set_setting("steam_id", "1").unwrap();
        put_owned(&db, "1", &[100]);
        put_meta(&db, 1, "english", None); // an old copy without parent
        put_meta(&db, 1, "brazilian", Some(100));
        put_meta(&db, 11, "english", Some(999)); // another id sharing the digits as prefix
        put_meta(&db, 2, "english", Some(300));
        let got = needs_base(&db, &[(1, None), (2, None)]);
        assert_eq!(got, set(&[2]));
    }

    #[test]
    fn an_unknown_parent_needs_the_base() {
        let db = Db::open_in_memory().unwrap();
        db.set_setting("steam_id", "1").unwrap();
        put_owned(&db, "1", &[100]);
        put_meta(&db, 1, "english", None);
        assert_eq!(needs_base(&db, &[(1, None), (2, None)]), set(&[1, 2]));
    }

    #[test]
    fn no_steam_id_or_no_saved_games_means_it_cannot_be_guaranteed() {
        let db = Db::open_in_memory().unwrap();
        assert_eq!(needs_base(&db, &[(1, Some(100))]), set(&[1]));
        db.set_setting("steam_id", "1").unwrap();
        assert_eq!(needs_base(&db, &[(1, Some(100))]), set(&[1]));
        db.cache_put("owned:1", "not json").unwrap();
        assert_eq!(needs_base(&db, &[(1, Some(100))]), set(&[1]));
    }

    #[test]
    fn needs_base_with_no_candidates_reads_nothing() {
        let db = Db::open_in_memory().unwrap();
        assert!(needs_base(&db, &[]).is_empty());
    }

    #[test]
    fn owned_games_are_read_whatever_their_age() {
        let db = Db::open_in_memory().unwrap();
        db.set_setting("steam_id", "1").unwrap();
        put_owned(&db, "1", &[100]);
        db.exec("UPDATE cache SET stored_at = 1 WHERE key = 'owned:1'")
            .unwrap();
        assert!(needs_base(&db, &[(1, Some(100))]).is_empty());
    }
}
