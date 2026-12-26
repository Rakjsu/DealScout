//! The "I already have it" marks (item 120). Steam does not register every DLC the user has (it
//! came inside an edition, or was activated elsewhere), so the user marks it by hand. The marks only
//! hide: saved lists stay whole, so undoing one brings the DLC back with no new scan. It is a plain
//! setting, so cache cleaning, backups and account changes treat it like the other user lists.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::db::Db;
use crate::error::{AppError, AppResult};
use crate::scan::ScanResult;

/// Setting that holds the list (JSON array of `OwnedMark`).
const SETTING: &str = "owned_marks";
/// Most marks the list keeps.
pub const MAX_MARKS: usize = 2000;
const MAX_TEXT: usize = 200;

/// One DLC the user says they have. The names are only for display.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct OwnedMark {
    pub appid: u32,
    pub name: String,
    /// The game it belongs to, when the screen knows it.
    pub game: Option<String>,
}

/// The saved list; one that no longer parses counts as empty. The parser's message can quote a
/// value, so only the place of the damage is logged.
pub fn list(db: &Db) -> AppResult<Vec<OwnedMark>> {
    let Some(raw) = db.get_setting(SETTING)? else {
        return Ok(Vec::new());
    };
    Ok(serde_json::from_str(&raw).unwrap_or_else(|e| {
        log::warn!(
            "owned marks are damaged, treating them as empty (line {}, column {})",
            e.line(),
            e.column()
        );
        Vec::new()
    }))
}

pub fn ids(db: &Db) -> AppResult<HashSet<u32>> {
    Ok(list(db)?.into_iter().map(|m| m.appid).collect())
}

fn cut(text: &str) -> String {
    text.trim().chars().take(MAX_TEXT).collect()
}

/// Adds or removes one mark and returns the new list. Marking a marked id again only renames it.
/// Undoing needs no name.
pub fn set(db: &Db, mut mark: OwnedMark, owned: bool) -> AppResult<Vec<OwnedMark>> {
    mark.name = cut(&mark.name);
    mark.game = mark.game.map(|g| cut(&g)).filter(|g| !g.is_empty());
    if mark.appid == 0 || (owned && mark.name.is_empty()) {
        return Err(AppError::InvalidInput);
    }
    let mut list = list(db)?;
    list.retain(|m| m.appid != mark.appid);
    if owned {
        if list.len() >= MAX_MARKS {
            return Err(AppError::InvalidInput);
        }
        list.push(mark);
    }
    db.set_setting(SETTING, &serde_json::to_string(&list)?)?;
    Ok(list)
}

/// The scan as shown and judged: without the marked DLCs. A bundle still holds them and Steam may
/// charge for them, so they count as "others not owned" (the comparison reads as incomplete
/// instead of promising a saving that may be false); one left with fewer than 2 missing is dropped.
pub fn without_marked(mut scan: ScanResult, marked: &HashSet<u32>) -> ScanResult {
    scan.items.retain(|m| !marked.contains(&m.dlc.appid));
    for m in &mut scan.items {
        m.includes.retain(|id| !marked.contains(id));
    }
    for b in &mut scan.bundles {
        let before = b.missing.len();
        b.missing.retain(|id| !marked.contains(id));
        b.other_unowned += (before - b.missing.len()) as u32;
    }
    scan.bundles.retain(|b| b.missing.len() >= 2);
    scan
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::{GameBundle, MissingDlc};
    use crate::sources::steam::AppDetails;

    fn mark(appid: u32, name: &str) -> OwnedMark {
        OwnedMark {
            appid,
            name: name.into(),
            game: None,
        }
    }

    fn item(appid: u32, includes: &[u32]) -> MissingDlc {
        MissingDlc {
            game_appid: 100,
            game_name: "Game".into(),
            dlc: AppDetails {
                appid,
                name: format!("Item {appid}"),
                kind: "dlc".into(),
                is_free: false,
                dlc: vec![],
                price: None,
                header_image: None,
                parent: Some(100),
                region_locked: false,
                coming_soon: false,
                release: None,
            },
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

    fn marked(ids: &[u32]) -> HashSet<u32> {
        ids.iter().copied().collect()
    }

    #[test]
    fn marks_are_stored_renamed_and_undone() {
        let db = Db::open_in_memory().unwrap();
        assert!(list(&db).unwrap().is_empty() && ids(&db).unwrap().is_empty());
        let with_game = OwnedMark {
            appid: 1,
            name: "  Pack  ".into(),
            game: Some("  Game  ".into()),
        };
        let l = set(&db, with_game, true).unwrap();
        assert_eq!(
            (l[0].name.as_str(), l[0].game.as_deref()),
            ("Pack", Some("Game"))
        );
        set(&db, mark(2, "Other"), true).unwrap();
        // Marking twice only renames (a blank game is no game).
        let again = OwnedMark {
            appid: 1,
            name: "New name".into(),
            game: Some("   ".into()),
        };
        let l = set(&db, again, true).unwrap();
        assert_eq!(l, vec![mark(2, "Other"), mark(1, "New name")]);
        assert_eq!(ids(&db).unwrap(), marked(&[1, 2]));
        // Undoing needs no name.
        assert_eq!(
            set(&db, mark(1, ""), false).unwrap(),
            vec![mark(2, "Other")]
        );
        assert_eq!(list(&db).unwrap(), vec![mark(2, "Other")]);
    }

    #[test]
    fn bad_marks_change_nothing_and_long_texts_are_cut() {
        let db = Db::open_in_memory().unwrap();
        assert!(set(&db, mark(0, "x"), true).is_err());
        assert!(set(&db, mark(0, "x"), false).is_err());
        assert!(set(&db, mark(3, "   "), true).is_err());
        assert!(list(&db).unwrap().is_empty());
        let long = OwnedMark {
            appid: 3,
            name: "é".repeat(500),
            game: Some("ç".repeat(500)),
        };
        let l = set(&db, long, true).unwrap();
        assert_eq!(l[0].name.chars().count(), 200);
        assert_eq!(l[0].game.as_ref().map(|g| g.chars().count()), Some(200));
    }

    #[test]
    fn the_stored_shape_is_camel_case_and_tolerates_missing_fields() {
        let db = Db::open_in_memory().unwrap();
        db.set_setting("owned_marks", r#"[{"appid":5,"name":"X"}]"#)
            .unwrap();
        assert_eq!(list(&db).unwrap(), vec![mark(5, "X")]);
        let v = serde_json::to_value(mark(5, "X")).unwrap();
        assert_eq!(
            v,
            serde_json::json!({"appid": 5, "name": "X", "game": null})
        );
    }

    #[test]
    fn a_damaged_list_reads_as_empty() {
        let db = Db::open_in_memory().unwrap();
        db.set_setting("owned_marks", "{not json").unwrap();
        assert!(list(&db).unwrap().is_empty() && ids(&db).unwrap().is_empty());
    }

    #[test]
    fn a_full_list_is_an_error_but_renaming_still_works() {
        let db = Db::open_in_memory().unwrap();
        let full: Vec<OwnedMark> = (1..=2000).map(|i| mark(i, "n")).collect();
        db.set_setting("owned_marks", &serde_json::to_string(&full).unwrap())
            .unwrap();
        assert!(set(&db, mark(5000, "one too many"), true).is_err());
        assert_eq!(list(&db).unwrap(), full);
        assert_eq!(set(&db, mark(1, "renamed"), true).unwrap().len(), 2000);
        assert_eq!(set(&db, mark(2, ""), false).unwrap().len(), 1999);
    }

    #[test]
    fn marked_dlcs_leave_the_scan_includes_and_bundles() {
        let scan = ScanResult {
            items: vec![item(1, &[2, 3]), item(2, &[]), item(3, &[]), item(4, &[])],
            bundles: vec![
                bundle(10, &[2, 3, 4], 1), // loses one: 2 left, one more "other"
                bundle(11, &[2, 4], 0),    // fewer than 2 left: dropped
                bundle(12, &[3, 4], 0),    // untouched
            ],
            failed_games: 1,
            failed_items: 2,
            scanned_at: 3,
        };
        let got = without_marked(scan.clone(), &marked(&[2]));
        let left: Vec<u32> = got.items.iter().map(|m| m.dlc.appid).collect();
        assert_eq!(left, vec![1, 3, 4]);
        assert_eq!(got.items[0].includes, vec![3]);
        assert_eq!(
            got.bundles,
            vec![bundle(10, &[3, 4], 2), bundle(12, &[3, 4], 0)]
        );
        assert_eq!(
            (got.failed_games, got.failed_items, got.scanned_at),
            (1, 2, 3)
        );
        // No marks: nothing changes.
        let same = without_marked(scan.clone(), &HashSet::new());
        assert_eq!(same.bundles, scan.bundles);
        assert_eq!(same.items.len(), 4);
    }
}
