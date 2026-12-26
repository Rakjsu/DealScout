//! Tests of the background price check (`watch.rs`), kept apart because they are as long as the code.

use super::*;
use crate::sources::itad::{ItadPrices, Money};

#[test]
fn the_quiet_marker_is_read_from_the_setting() {
    let db = Db::open_in_memory().unwrap();
    assert!(!quiet_pending(&db));
    db.set_setting(QUIET_SETTING, "1").unwrap();
    assert!(quiet_pending(&db));
    db.set_setting(QUIET_SETTING, "").unwrap();
    assert!(!quiet_pending(&db));
}

#[test]
fn a_crashed_check_counts_nothing_and_is_retried_soon() {
    let s = crashed_summary();
    assert_eq!((s.checked, s.failed, s.alerts.len()), (0, 0, 0));
    assert!(s.empty.is_none(), "it is a failure, not an empty check");
    assert_eq!(s.error.as_ref().map(|e| e.code.as_str()), Some("internal"));
    assert_eq!(next_due(Some(&s), 6), s.at + RETRY_AFTER_FAILURE);
}

#[test]
fn a_crash_summary_is_stored_without_touching_the_baseline() {
    let db = Db::open_in_memory().unwrap();
    store_prev(
        &db,
        &[(
            7,
            Prev {
                discount: 50,
                final_: 500,
                currency: "USD".into(),
                low_notified: true,
                cheaper: None,
            },
        )],
    )
    .unwrap();
    db.set_setting(
        LAST_SETTING,
        &serde_json::to_string(&crashed_summary()).unwrap(),
    )
    .unwrap();
    let prev = load_prev(&db).unwrap();
    assert_eq!(prev.get(&7).map(|p| p.final_), Some(500));
    let last = last_summary(&db).unwrap().unwrap();
    assert_eq!(last.checked, 0);
    assert!(last.error.is_some());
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

#[test]
fn muting_a_base_game_mutes_its_dlcs() {
    let set: HashSet<u32> = [10].into_iter().collect();
    assert!(is_muted(&set, &details(10, None)));
    assert!(is_muted(&set, &details(11, Some(10))));
    assert!(!is_muted(&set, &details(12, Some(99))));
    assert!(!is_muted(&set, &details(13, None)));
}

#[test]
fn muted_items_leave_the_lookups() {
    let (a, b, c) = (details(1, None), details(2, Some(10)), details(3, None));
    let all = [&a, &b, &c];
    let muted: HashSet<u32> = [10].into_iter().collect();
    let ids: Vec<u32> = audible(&all, &muted).iter().map(|d| d.appid).collect();
    assert_eq!(ids, vec![1, 3]);
}

#[test]
fn silence_state_marks_the_sale_seen_and_resets_cheaper() {
    let prev = Prev {
        discount: 50,
        final_: 500,
        currency: "BRL".into(),
        low_notified: false,
        cheaper: Some(5),
    };
    let s = silence_state(prev.clone(), 50);
    assert!(s.low_notified);
    assert_eq!(s.cheaper, None);
    // Not on sale: low_notified is left alone.
    assert!(!silence_state(prev, 0).low_notified);
    // After unmuting, a big gap only records a baseline.
    let (alert, state) = judge_cheaper(None, &price(0, 5000), None, 20, 0.0);
    assert_eq!((alert, state), (None, None));
}

#[test]
fn muted_items_raise_no_alerts() {
    let d = details(11, Some(10));
    let p = price(50, 5000);
    let gg = GgPrices {
        title: "T".into(),
        url: "https://gg.deals/x".into(),
        currency: "BRL".into(),
        current_retail: Some(3000),
        current_keyshops: None,
        historical_retail: None,
        historical_keyshops: None,
    };
    let loud = item_alerts(&d, &p, false, Some(AlertKind::Sale), Some((40, &gg)), 0.0);
    assert_eq!(loud.len(), 2);
    assert!(item_alerts(&d, &p, true, Some(AlertKind::Sale), Some((40, &gg)), 0.0).is_empty());
}

#[test]
fn muted_many_is_one_all_or_nothing_write() {
    let db = Db::open_in_memory().unwrap();
    let mk = |appid: u32, name: &str| Muted {
        appid,
        name: name.into(),
    };
    let l = set_muted_many(&db, &[mk(1, " A "), mk(2, "B"), mk(1, "A2")], true).unwrap();
    assert_eq!(l, vec![mk(2, "B"), mk(1, "A2")]);
    // An invalid entry rejects the batch and leaves the list as it was.
    assert!(set_muted_many(&db, &[mk(3, "C"), mk(4, "  ")], true).is_err());
    assert!(set_muted_many(&db, &[mk(0, "x")], true).is_err());
    assert_eq!(muted_list(&db).unwrap(), l);
    // Unmuting needs no name and ignores ids that are not there.
    let l = set_muted_many(&db, &[mk(1, ""), mk(99, "")], false).unwrap();
    assert_eq!(l, vec![mk(2, "B")]);
    // A full list rejects the batch.
    let many: Vec<Muted> = (1..=MAX_MUTED as u32 + 1)
        .map(|i| mk(i + 1000, "n"))
        .collect();
    assert!(set_muted_many(&db, &many, true).is_err());
    assert_eq!(muted_list(&db).unwrap(), l);
}

#[test]
fn muted_list_roundtrip_and_validation() {
    let db = Db::open_in_memory().unwrap();
    assert!(muted_list(&db).unwrap().is_empty());
    let l = set_muted(&db, 7, "  Game  ", true).unwrap();
    assert_eq!(
        l,
        vec![Muted {
            appid: 7,
            name: "Game".into()
        }]
    );
    // Muting again renames, never duplicates.
    assert_eq!(set_muted(&db, 7, "Game 2", true).unwrap().len(), 1);
    assert!(set_muted(&db, 0, "x", true).is_err());
    assert!(set_muted(&db, 8, "   ", true).is_err());
    let long = "a".repeat(500);
    let l = set_muted(&db, 9, &long, true).unwrap();
    assert_eq!(l.iter().find(|m| m.appid == 9).unwrap().name.len(), 200);
    assert_eq!(set_muted(&db, 7, "", false).unwrap().len(), 1);
    assert_eq!(muted_list(&db).unwrap().len(), 1);
}
fn price(discount: u32, final_: i64) -> Price {
    Price {
        currency: "BRL".into(),
        initial: 10000,
        final_,
        discount_percent: discount,
    }
}
fn prev(discount: u32, low_notified: bool) -> Prev {
    Prev {
        discount,
        final_: 10000,
        currency: "BRL".into(),
        low_notified,
        cheaper: None,
    }
}

#[test]
fn a_hundred_percent_sale_already_alerts_like_any_sale() {
    // Behaviour before the "free now" kind existed: no guard on a final price of 0.
    let free = price(100, 0);
    let (a, n) = judge(Some(&prev(0, false)), &free, None);
    assert_eq!(a, Some(AlertKind::Sale));
    assert_eq!((n.discount, n.final_), (100, 0));
    let (a, _) = judge(Some(&prev(0, false)), &free, Some(0));
    assert_eq!(a, Some(AlertKind::Low));
    // Already 100% at the previous check, or the first sighting: no alert.
    assert_eq!(judge(Some(&prev(100, false)), &free, None).0, None);
    assert_eq!(judge(None, &free, None).0, None);
}

#[test]
fn free_now_needs_a_paid_item_at_exactly_zero() {
    let d = details(1, None);
    assert!(is_free_now(&d, &price(100, 0)));
    assert!(!is_free_now(&d, &price(99, 100)));
    assert!(!is_free_now(&d, &price(0, 0)));
    let mut base0 = price(100, 0);
    base0.initial = 0;
    assert!(!is_free_now(&d, &base0));
    let mut f2p = details(2, None);
    f2p.is_free = true;
    assert!(!is_free_now(&f2p, &price(100, 0)));
}

#[test]
fn free_now_replaces_one_sale_or_low_alert_and_respects_mutes() {
    let d = details(1, None);
    let free = price(100, 0);
    let sale = Some(AlertKind::Sale);
    assert_eq!(free_alert(sale, &d, &free), Some(AlertKind::Free));
    assert_eq!(
        free_alert(Some(AlertKind::Low), &d, &free),
        Some(AlertKind::Free)
    );
    assert_eq!(free_alert(None, &d, &free), None);
    assert_eq!(free_alert(sale, &d, &price(50, 5000)), sale);
    let alerts = item_alerts(&d, &free, false, free_alert(sale, &d, &free), None, 0.0);
    assert_eq!(alerts.len(), 1);
    assert_eq!(alerts[0].kind, AlertKind::Free);
    assert_eq!((alerts[0].discount, alerts[0].price), (100, 0));
    assert!(item_alerts(&d, &free, true, free_alert(sale, &d, &free), None, 0.0).is_empty());
}

#[test]
fn free_alerts_round_trip_through_the_log() {
    let db = Db::open_in_memory().unwrap();
    let d = details(1, None);
    let a = item_alerts(&d, &price(100, 0), false, Some(AlertKind::Free), None, 0.0);
    log_alerts(&db, 100, &a).unwrap();
    assert_eq!(alert_log(&db).unwrap()[0].alert.kind, AlertKind::Free);
}

#[test]
fn new_item_at_its_lowest_alerts_once_after_the_baseline() {
    let p = price(50, 5000);
    let mut b = NewBudget::new(true, 10);
    let (a, n) = judge_capped(None, &p, Some(5000), false, &mut b);
    assert_eq!(a, Some(AlertKind::Low));
    assert!(n.low_notified, "not re-alerted by the next check");
    assert_eq!(judge(Some(&n), &p, Some(5000)).0, None);
}

#[test]
fn new_item_before_the_baseline_is_silent() {
    let mut b = NewBudget::new(false, 10);
    let (a, n) = judge_capped(None, &price(50, 5000), Some(5000), false, &mut b);
    assert_eq!(a, None);
    assert!(n.low_notified);
    assert_eq!(b.left, 10);
}

#[test]
fn new_item_on_an_ordinary_sale_or_without_history_is_silent() {
    let mut b = NewBudget::new(true, 10);
    assert_eq!(
        judge_capped(None, &price(50, 5000), Some(4000), false, &mut b).0,
        None
    );
    assert_eq!(
        judge_capped(None, &price(50, 5000), None, false, &mut b).0,
        None
    );
    assert_eq!(
        judge_capped(None, &price(0, 5000), Some(5000), false, &mut b).0,
        None
    );
    assert_eq!((b.left, b.dropped), (10, 0));
}

#[test]
fn new_item_alerts_are_capped_per_check() {
    let mut b = NewBudget::new(true, 2);
    let p = price(50, 5000);
    let alerts: Vec<_> = (0..4)
        .map(|_| judge_capped(None, &p, Some(5000), false, &mut b))
        .collect();
    assert_eq!(alerts.iter().filter(|(a, _)| a.is_some()).count(), 2);
    assert_eq!(b.dropped, 2);
    assert!(
        alerts[3].1.low_notified,
        "the excess is recorded, never alerted later"
    );
}

#[test]
fn muted_new_items_alert_nothing_and_keep_the_allowance() {
    let mut b = NewBudget::new(true, 1);
    let (a, n) = judge_capped(None, &price(50, 5000), Some(5000), true, &mut b);
    assert_eq!((a, b.left, b.dropped), (None, 1, 0));
    assert!(n.low_notified);
}

#[test]
fn another_currency_or_stored_state_does_not_count_as_new() {
    let mut b = NewBudget::new(true, 10);
    let mut usd = prev(0, false);
    usd.currency = "EUR".into();
    assert_eq!(
        judge_capped(Some(&usd), &price(50, 5000), Some(5000), false, &mut b).0,
        None
    );
    // Stored state of the same currency follows the normal rule (not the new-item one).
    assert_eq!(
        judge_capped(
            Some(&prev(0, false)),
            &price(50, 5000),
            Some(5000),
            false,
            &mut b
        )
        .0,
        Some(AlertKind::Low)
    );
    assert_eq!(b.left, 10);
}

#[test]
fn new_item_free_now_becomes_the_free_alert() {
    let p = price(100, 0);
    let mut d = details(1, None);
    d.price = Some(p.clone());
    let mut b = NewBudget::new(true, 10);
    let (a, _) = judge_capped(None, &p, Some(0), false, &mut b);
    assert_eq!(a, Some(AlertKind::Low));
    assert_eq!(free_alert(a, &d, &p), Some(AlertKind::Free));
}

#[test]
fn baseline_is_derived_from_stored_state_or_the_marker() {
    let db = Db::open_in_memory().unwrap();
    let none = HashMap::new();
    assert!(!baseline_done(&db, &none));
    db.set_setting(BASELINE_SETTING, "1").unwrap();
    assert!(baseline_done(&db, &none));
    let db2 = Db::open_in_memory().unwrap();
    let existing = HashMap::from([(7, prev(0, false))]);
    assert!(
        baseline_done(&db2, &existing),
        "installs from before the marker"
    );
}

fn cand(appid: u32, discount: u32) -> LowCandidate {
    LowCandidate {
        appid,
        discount,
        is_new: false,
    }
}

#[test]
fn lookups_under_the_budget_are_all_kept() {
    let c = [cand(1, 10), cand(2, 90)];
    let (ids, out) = pick_lookups(&c, &HashMap::new(), 5);
    assert_eq!((ids, out), (vec![2, 1], 0));
}

#[test]
fn lookup_budget_is_half_top_half_oldest() {
    // Discounts fall with the id; ids 5..8 were looked up earlier than 3 and 4.
    let c: Vec<_> = (1..=8).map(|i| cand(i, 90 - i * 5)).collect();
    let seen = HashMap::from([(3, 500), (4, 600), (5, 100), (6, 200), (7, 300)]);
    let (ids, out) = pick_lookups(&c, &seen, 4);
    // Top 2 by discount (1, 2); then the oldest: never looked up (8), then 5.
    assert_eq!(ids, vec![1, 2, 8, 5]);
    assert_eq!(out, 4);
}

#[test]
fn new_items_go_to_the_top_of_the_budget() {
    let mut c: Vec<_> = (1..=6).map(|i| cand(i, 50)).collect();
    c[5].is_new = true;
    c[5].discount = 5;
    let (ids, _) = pick_lookups(&c, &HashMap::new(), 2);
    assert_eq!(ids[0], 6);
}

#[test]
fn rotation_reaches_every_item_and_never_passes_the_budget() {
    let c: Vec<_> = (1..=23).map(|i| cand(i, 1 + i % 7)).collect();
    let mut seen: HashMap<u32, i64> = HashMap::new();
    let mut covered: HashSet<u32> = HashSet::new();
    let mut rounds = 0;
    while covered.len() < c.len() {
        rounds += 1;
        assert!(rounds <= 12, "rotation must finish");
        let (ids, _) = pick_lookups(&c, &seen, 6);
        assert!(ids.len() <= 6);
        for id in &ids {
            seen.insert(*id, rounds as i64);
            covered.insert(*id);
        }
    }
}

#[test]
fn rotation_cursor_survives_between_checks() {
    let db = Db::open_in_memory().unwrap();
    assert!(load_lookup_at(&db).is_empty());
    store_lookup_at(&db, load_lookup_at(&db), &[1, 2], 1_000_000);
    store_lookup_at(&db, load_lookup_at(&db), &[3], 1_000_100);
    let m = load_lookup_at(&db);
    assert_eq!((m.get(&1), m.get(&3)), (Some(&1_000_000), Some(&1_000_100)));
    // Stale entries are dropped.
    store_lookup_at(
        &db,
        load_lookup_at(&db),
        &[4],
        1_000_100 + LOOKUP_AT_KEEP + 1,
    );
    assert_eq!(
        load_lookup_at(&db).keys().copied().collect::<Vec<_>>(),
        vec![4]
    );
}

#[test]
fn item_left_out_keeps_its_state_and_alerts_when_reached() {
    // Not looked up (no history): the stored state stays eligible for "lowest".
    let (a, n) = judge(Some(&prev(0, false)), &price(50, 5000), None);
    assert_eq!(a, Some(AlertKind::Sale));
    assert!(!n.low_notified);
    let (a, _) = judge(Some(&n), &price(50, 5000), Some(5000));
    assert_eq!(a, Some(AlertKind::Low));
}

#[test]
fn unlooked_first_sighting_stays_in_the_rotation() {
    let (_, mut n) = judge(None, &price(50, 5000), None);
    assert!(n.low_notified);
    reopen_unlooked(&mut n, true, false);
    assert!(!n.low_notified);
    let (a, _) = judge(Some(&n), &price(50, 5000), Some(5000));
    assert_eq!(a, Some(AlertKind::Low));
    let (_, mut n) = judge(None, &price(50, 5000), None);
    reopen_unlooked(&mut n, true, true);
    assert!(n.low_notified, "looked up, no history: stays quiet");
}

#[test]
fn seen_ids_only_grow() {
    let db = Db::open_in_memory().unwrap();
    store_seen(&db, &[1, 2]);
    store_seen(&db, &[3]);
    assert_eq!(load_seen(&db), HashSet::from([1, 2, 3]));
}

#[test]
fn new_items_spend_the_allowance_best_first() {
    let mk = |appid: u32, disc: u32, fin: i64| {
        let mut d = details(appid, None);
        d.price = Some(Price {
            initial: 5000,
            ..price(disc, fin)
        });
        d
    };
    let mut v = [
        mk(1, 5, 4750),
        mk(2, 90, 500),
        mk(3, 100, 0),
        mk(4, 90, 500),
    ];
    v.sort_by(new_alert_order);
    let ids: Vec<u32> = v.iter().map(|d| d.appid).collect();
    assert_eq!(ids, vec![3, 2, 4, 1]);
}

#[test]
fn first_sighting_is_a_silent_baseline() {
    // On sale but history not looked up: the running sale never alerts "lowest" later.
    assert!(judge(None, &price(50, 5000), None).1.low_notified);
    assert!(!judge(None, &price(50, 5000), Some(4000)).1.low_notified);
    assert!(!judge(None, &price(0, 10000), None).1.low_notified);
    let (a, n) = judge(None, &price(50, 5000), Some(5000));
    assert_eq!(a, None);
    assert!(
        n.low_notified,
        "already at its low: no alert later for this sale"
    );
    let (a, _) = judge(Some(&prev(0, false)), &price(50, 5000), None);
    assert_eq!(a, Some(AlertKind::Sale));
}

#[test]
fn alert_history_keeps_newest_first_and_trims() {
    let db = Db::open_in_memory().unwrap();
    let a = |appid: u32, kind| Alert {
        appid,
        name: format!("Game {appid}"),
        kind,
        discount: 50,
        price: 1990,
        currency: "BRL".into(),
        steam_price: None,
        url: None,
        bundle_name: None,
        low_price: None,
        bundle_items: None,
        outside_at: None,
    };
    log_alerts(&db, 100, &[a(1, AlertKind::Low), a(2, AlertKind::Sale)]).unwrap();
    log_alerts(&db, 200, &[a(3, AlertKind::Sale)]).unwrap();
    log_alerts(&db, 300, &[]).unwrap();
    let log = alert_log(&db).unwrap();
    let ids: Vec<(i64, u32)> = log.iter().map(|l| (l.at, l.alert.appid)).collect();
    assert_eq!(ids, vec![(200, 3), (100, 1), (100, 2)]);
    assert_eq!(log[1].alert, a(1, AlertKind::Low));
    let many: Vec<Alert> = (0..LOG_KEEP as u32 + 5)
        .map(|i| a(i, AlertKind::Sale))
        .collect();
    log_alerts(&db, 400, &many).unwrap();
    let log = alert_log(&db).unwrap();
    assert_eq!(log.len() as i64, LOG_KEEP);
    // The oldest went first; the last check is kept whole, in its own order.
    assert_eq!(log[0].alert.appid, 5);
    clear_alert_log(&db).unwrap();
    assert!(alert_log(&db).unwrap().is_empty());
}

#[test]
fn sale_alerts_when_discount_appears_or_grows_only() {
    assert_eq!(judge(Some(&prev(0, false)), &price(0, 10000), None).0, None);
    assert_eq!(
        judge(Some(&prev(20, false)), &price(40, 6000), None).0,
        Some(AlertKind::Sale)
    );
    assert_eq!(
        judge(Some(&prev(40, false)), &price(40, 6000), None).0,
        None
    );
    assert_eq!(
        judge(Some(&prev(40, false)), &price(20, 8000), None).0,
        None
    );
}

#[test]
fn lowest_ever_alerts_once_per_sale() {
    let (a, n) = judge(Some(&prev(0, false)), &price(75, 2500), Some(2500));
    assert_eq!(a, Some(AlertKind::Low));
    assert!(n.low_notified);
    let (a, n) = judge(Some(&n), &price(75, 2500), Some(2500));
    assert_eq!(a, None);
    assert!(n.low_notified);
    // Not looked up this time (None): the flag is kept while on sale.
    let (_, n) = judge(Some(&n), &price(75, 2500), None);
    assert!(n.low_notified);
    // Sale over: the flag resets, so the next sale may alert again.
    let (_, n) = judge(Some(&n), &price(0, 10000), None);
    assert!(!n.low_notified);
    assert_eq!(
        judge(Some(&n), &price(75, 2500), Some(2500)).0,
        Some(AlertKind::Low)
    );
}

#[test]
fn above_history_is_only_a_sale_and_currency_change_is_a_baseline() {
    assert_eq!(
        judge(Some(&prev(0, false)), &price(10, 9000), Some(5000)).0,
        Some(AlertKind::Sale)
    );
    let mut usd = prev(0, false);
    usd.currency = "USD".into();
    assert_eq!(judge(Some(&usd), &price(50, 5000), Some(5000)).0, None);
}

#[test]
fn state_roundtrip_and_settings() {
    let db = Db::open_in_memory().unwrap();
    store_prev(&db, &[(7, prev(30, true))]).unwrap();
    store_prev(&db, &[(7, prev(10, false))]).unwrap();
    assert_eq!(load_prev(&db).unwrap()[&7], prev(10, false));
    assert_eq!(interval_hours(&db).unwrap(), 6);
    assert!(notify_enabled(&db) && flag(&db, TRAY_SETTING));
    save_settings(&db, 12, false, false, 30).unwrap();
    assert_eq!(interval_hours(&db).unwrap(), 12);
    assert!(!notify_enabled(&db) && !flag(&db, TRAY_SETTING));
    assert!(save_settings(&db, 5, true, true, 20).is_err());
    assert!(save_settings(&db, 6, true, true, 15).is_err());
    assert_eq!(cheaper_pct(&db), 30, "a refused save changes nothing");
}

fn gg(currency: &str, retail: Option<i64>) -> GgPrices {
    GgPrices {
        title: "G".into(),
        url: "https://gg.deals/game/g/".into(),
        currency: currency.into(),
        current_retail: retail,
        current_keyshops: None,
        historical_retail: None,
        historical_keyshops: None,
    }
}
/// Steam at 100.00 BRL; the store price decides the gap.
fn cheaper_now(prev: Option<u32>, retail: i64, threshold: u32) -> (Option<u32>, Option<u32>) {
    judge_cheaper(
        prev,
        &price(0, 10000),
        Some(&gg("BRL", Some(retail))),
        threshold,
        0.0,
    )
}

#[test]
fn cheaper_percent_is_floored_and_needs_same_currency() {
    let steam = price(0, 10000);
    assert_eq!(
        cheaper_percent(&steam, Some(&gg("BRL", Some(7001))), 0.0),
        Some(29)
    );
    assert_eq!(
        cheaper_percent(&steam, Some(&gg("BRL", Some(7000))), 0.0),
        Some(30)
    );
    assert_eq!(
        cheaper_percent(&steam, Some(&gg("USD", Some(100))), 0.0),
        None
    );
    assert_eq!(cheaper_percent(&steam, Some(&gg("BRL", None)), 0.0), None);
    assert_eq!(cheaper_percent(&steam, None, 0.0), None);
    assert_eq!(
        cheaper_percent(&price(0, 0), Some(&gg("BRL", Some(0))), 0.0),
        None
    );
    // Steam itself is the cheapest (or tied): not cheaper.
    assert_eq!(
        cheaper_percent(&steam, Some(&gg("BRL", Some(10000))), 0.0),
        Some(0)
    );
    assert_eq!(
        cheaper_percent(&steam, Some(&gg("BRL", Some(12000))), 0.0),
        Some(0)
    );
}

#[test]
fn outside_price_adds_the_extra_cost_rounded_to_the_cent() {
    assert_eq!(outside_price(10000, 0.0), 10000);
    assert_eq!(outside_price(10000, 4.0), 10400);
    assert_eq!(outside_price(10000, 4.5), 10450);
    assert_eq!(outside_price(999, 0.5), 1004); // 1003.995
    assert_eq!(outside_price(0, 20.0), 0);
}

#[test]
fn extra_cost_makes_outside_stores_less_cheap() {
    let steam = price(0, 10000);
    let g = gg("BRL", Some(9700));
    assert_eq!(cheaper_percent(&steam, Some(&g), 0.0), Some(3));
    // 97.00 + 4% = 100.88: no longer cheaper than Steam.
    assert_eq!(cheaper_percent(&steam, Some(&g), 4.0), Some(0));
    let g = gg("BRL", Some(7000));
    assert_eq!(cheaper_percent(&steam, Some(&g), 4.0), Some(27));
    // The alert threshold works on the effective gap.
    assert_eq!(
        judge_cheaper(Some(0), &steam, Some(&g), 30, 4.0),
        (None, Some(27))
    );
    assert_eq!(
        judge_cheaper(Some(0), &steam, Some(&g), 30, 0.0),
        (Some(30), Some(30))
    );
}

#[test]
fn cheaper_alert_carries_the_effective_price() {
    let d = details(11, Some(10));
    let p = price(0, 10000);
    let g = gg("BRL", Some(7000));
    let a = item_alerts(&d, &p, false, None, Some((27, &g)), 4.0);
    assert_eq!(a[0].price, 7280);
    assert_eq!(a[0].steam_price, Some(10000));
}

#[test]
fn sales_notify_is_on_by_default_and_can_be_turned_off() {
    let db = Db::open_in_memory().unwrap();
    assert!(flag(&db, SALES_NOTIFY_SETTING));
    save_sales_notify(&db, false).unwrap();
    assert!(!flag(&db, SALES_NOTIFY_SETTING));
    save_sales_notify(&db, true).unwrap();
    assert!(flag(&db, SALES_NOTIFY_SETTING));
}

#[test]
fn extra_cost_setting_is_validated_and_defaults_to_off() {
    let db = Db::open_in_memory().unwrap();
    assert_eq!(extra_cost_pct(&db), 0.0);
    save_extra_cost(&db, 4.5).unwrap();
    assert_eq!(extra_cost_pct(&db), 4.5);
    assert!(save_extra_cost(&db, 20.5).is_err());
    assert!(save_extra_cost(&db, -1.0).is_err());
    assert!(save_extra_cost(&db, 3.3).is_err());
    assert!(save_extra_cost(&db, f64::NAN).is_err());
    assert_eq!(extra_cost_pct(&db), 4.5);
    db.set_setting("extra_cost_pct", "99").unwrap();
    assert_eq!(extra_cost_pct(&db), 0.0);
}

#[test]
fn cheaper_first_sighting_is_a_baseline_never_an_alert() {
    assert_eq!(cheaper_now(None, 5000, 20), (None, Some(50)));
    assert_eq!(cheaper_now(None, 9500, 20), (None, Some(5)));
}

#[test]
fn cheaper_alerts_when_crossing_the_threshold() {
    assert_eq!(cheaper_now(Some(0), 7500, 20), (Some(25), Some(25)));
    assert_eq!(cheaper_now(Some(0), 8000, 20), (Some(20), Some(20)));
    assert_eq!(cheaper_now(Some(0), 8100, 20), (None, Some(19)));
}

#[test]
fn cheaper_does_not_repeat_but_realerts_when_it_grows_by_ten_points() {
    assert_eq!(cheaper_now(Some(25), 7500, 20), (None, Some(25)));
    assert_eq!(cheaper_now(Some(25), 7000, 20), (None, Some(25)));
    assert_eq!(cheaper_now(Some(25), 6500, 20), (Some(35), Some(35)));
    // Dipping but still above the threshold keeps the stored value.
    assert_eq!(cheaper_now(Some(40), 7800, 20), (None, Some(40)));
}

#[test]
fn cheaper_resets_below_the_threshold_and_alerts_again() {
    let (a, state) = cheaper_now(Some(30), 9500, 20);
    assert_eq!((a, state), (None, Some(5)));
    assert_eq!(cheaper_now(state, 7000, 20), (Some(30), Some(30)));
    // Steam became the cheapest: reset as well.
    assert_eq!(cheaper_now(Some(30), 10000, 20), (None, Some(0)));
}

#[test]
fn lowering_the_threshold_does_not_flood_alerts() {
    // Judged at threshold 50 with a 30% gap: the real percent is stored.
    let (a, state) = cheaper_now(Some(30), 7000, 50);
    assert_eq!((a, state), (None, Some(30)));
    // Threshold lowered to 20: already that cheaper, no alert without a real change.
    assert_eq!(cheaper_now(state, 7000, 20), (None, Some(30)));
    // A first judgement below the threshold also keeps the real value.
    assert_eq!(cheaper_now(None, 7000, 50), (None, Some(30)));
    // Raising the threshold: crossing it later still alerts.
    assert_eq!(cheaper_now(Some(30), 4000, 50), (Some(60), Some(60)));
}

fn no_ids() -> HashSet<u32> {
    HashSet::new()
}

#[test]
fn wish_queue_filters_dedupes_and_orders_by_age() {
    let wishlist: HashSet<u32> = [1, 2, 3, 4, 5, 6].into();
    let skip: HashSet<u32> = [2].into();
    // 9 is not in the wishlist (DLC only), 3 has no price, 2 is a sale candidate.
    let items = [
        (5, 100),
        (1, 100),
        (2, 100),
        (3, 0),
        (9, 100),
        (4, 100),
        (1, 100),
        (6, 100),
    ];
    // Never compared first (appid order), then the oldest; 6 has a valid cached answer.
    let last: HashMap<u32, i64> = [(1, 500), (4, 100)].into();
    let cached: HashSet<u32> = [6].into();
    assert_eq!(
        wish_queue(&items, &wishlist, &skip, &cached, &last),
        (vec![6], vec![5, 4, 1])
    );
    assert_eq!(
        wish_queue(&items, &wishlist, &skip, &no_ids(), &HashMap::new()).1,
        vec![1, 4, 5, 6]
    );
}

#[test]
fn newest_stamp_of_any_lookup_counts() {
    let low: HashMap<u32, i64> = [(1, 10), (2, 50)].into();
    let wish: HashMap<u32, i64> = [(1, 30), (3, 5)].into();
    let m = newest_stamps(&low, &wish);
    assert_eq!((m[&1], m[&2], m[&3]), (30, 50, 5));
}

#[test]
fn quota_split_reserves_places_for_the_wishlist() {
    assert_eq!(low_budget(0), 500);
    assert_eq!(low_budget(30), 470);
    assert_eq!(low_budget(417), 400);
    assert_eq!(low_budget(100), 400);
    assert_eq!(low_budget(101), 400);
}

/// One simulated check with the same arithmetic as `check_into`. Returns (candidates looked up,
/// wishes looked up).
fn round(
    cands: &[LowCandidate],
    wishes: &[u32],
    low_at: &mut HashMap<u32, i64>,
    wish_at: &mut HashMap<u32, i64>,
    cached: &HashSet<u32>,
    at: i64,
) -> (Vec<u32>, Vec<u32>) {
    let wishlist: HashSet<u32> = wishes
        .iter()
        .chain(cands.iter().map(|c| &c.appid))
        .copied()
        .collect();
    let skip: HashSet<u32> = cands.iter().map(|c| c.appid).collect();
    let items: Vec<(u32, i64)> = wishlist.iter().map(|&i| (i, 100)).collect();
    let (free, queue) = wish_queue(
        &items,
        &wishlist,
        &skip,
        cached,
        &newest_stamps(low_at, wish_at),
    );
    let (lookups, _) = pick_lookups(cands, low_at, low_budget(queue.len()));
    let room = MAX_LOW_LOOKUPS - lookups.len();
    let paid: Vec<u32> = queue.into_iter().take(room).collect();
    for &i in &lookups {
        low_at.insert(i, at);
    }
    for &i in &paid {
        wish_at.insert(i, at);
    }
    let _ = free;
    (lookups, paid)
}

fn cand_of(appid: u32) -> LowCandidate {
    LowCandidate {
        appid,
        discount: 10 + appid % 80,
        is_new: false,
    }
}

#[test]
fn rotation_reaches_every_wish_in_five_rounds_and_every_candidate_in_three() {
    let cands: Vec<LowCandidate> = (1..=465).map(cand_of).collect();
    let wishes: Vec<u32> = (10_001..=10_417).collect();
    let (mut low_at, mut wish_at) = (HashMap::new(), HashMap::new());
    let (mut seen_c, mut seen_w) = (HashSet::new(), HashSet::new());
    let (mut all_c_at, mut all_w_at) = (None, None);
    for r in 1..=6 {
        let (c, w) = round(&cands, &wishes, &mut low_at, &mut wish_at, &no_ids(), r);
        assert!(c.len() + w.len() <= MAX_LOW_LOOKUPS);
        assert!(w.len() <= WISH_RESERVE);
        seen_c.extend(c);
        seen_w.extend(w);
        if seen_c.len() == 465 && all_c_at.is_none() {
            all_c_at = Some(r);
        }
        if seen_w.len() == 417 && all_w_at.is_none() {
            all_w_at = Some(r);
        }
    }
    assert!(all_c_at.unwrap() <= 3, "candidates: {all_c_at:?}");
    assert!(all_w_at.unwrap() <= 5, "wishes: {all_w_at:?}");
}

#[test]
fn few_candidates_leave_their_places_to_the_wishlist() {
    let cands: Vec<LowCandidate> = (1..=50).map(cand_of).collect();
    let wishes: Vec<u32> = (10_001..=10_900).collect();
    let (c, w) = round(
        &cands,
        &wishes,
        &mut HashMap::new(),
        &mut HashMap::new(),
        &no_ids(),
        1,
    );
    assert_eq!((c.len(), w.len()), (50, 450));
    // Nothing waiting: the candidates keep the whole quota.
    let many: Vec<LowCandidate> = (1..=700).map(cand_of).collect();
    let (c, w) = round(
        &many,
        &[],
        &mut HashMap::new(),
        &mut HashMap::new(),
        &no_ids(),
        1,
    );
    assert_eq!((c.len(), w.len()), (500, 0));
}

#[test]
fn wishes_with_a_valid_cached_answer_take_no_place() {
    let wishes: Vec<u32> = (10_001..=10_300).collect();
    let cached: HashSet<u32> = (10_001..=10_250).collect();
    let (_, w) = round(
        &[],
        &wishes,
        &mut HashMap::new(),
        &mut HashMap::new(),
        &cached,
        1,
    );
    // Only the 50 without a cached answer compete for places.
    assert_eq!(w, (10_251..=10_300).collect::<Vec<_>>());
}

#[test]
fn gg_answer_validity_follows_the_cache_age() {
    let db = Db::open_in_memory().unwrap();
    assert!(!gg_answer_valid(&db, 7, "br", now()));
    db.cache_put("gg:7:br", "null").unwrap();
    assert!(gg_answer_valid(&db, 7, "br", now()));
    assert!(!gg_answer_valid(&db, 7, "us", now()));
    assert!(!gg_answer_valid(
        &db,
        7,
        "br",
        now() + crate::sources::ggdeals::PRICE_TTL + 5
    ));
    // An answer about to expire is not free: the lookup minutes later would refetch it.
    let near_end = crate::sources::ggdeals::PRICE_TTL - CACHE_MARGIN + 60;
    assert!(gg_answer_valid(&db, 7, "br", now() + near_end - 120));
    assert!(!gg_answer_valid(
        &db,
        7,
        "br",
        now() + near_end + CACHE_MARGIN
    ));
}

#[test]
fn wish_stamps_live_apart_and_expire() {
    let db = Db::open_in_memory().unwrap();
    store_stamps(
        &db,
        CHEAPER_AT_SETTING,
        load_stamps(&db, CHEAPER_AT_SETTING),
        &[1, 2],
        1_000_000,
    );
    assert!(load_lookup_at(&db).is_empty());
    assert_eq!(load_stamps(&db, CHEAPER_AT_SETTING).len(), 2);
    store_stamps(
        &db,
        CHEAPER_AT_SETTING,
        load_stamps(&db, CHEAPER_AT_SETTING),
        &[3],
        1_000_000 + LOOKUP_AT_KEEP + 1,
    );
    assert_eq!(
        load_stamps(&db, CHEAPER_AT_SETTING)
            .keys()
            .copied()
            .collect::<Vec<_>>(),
        vec![3]
    );
}

#[test]
fn first_comparison_only_records_and_a_rotation_does_not_repeat_alerts() {
    // Never compared (older versions only reached a few): baseline, no alert, so no flood.
    assert_eq!(cheaper_now(None, 7000, 20), (None, Some(30)));
    // Back in the rotation with the same gap: no new alert.
    assert_eq!(cheaper_now(Some(30), 7000, 20), (None, Some(30)));
    // Not consulted in this round (no data): the stored state stays.
    let steam = price(0, 10000);
    assert_eq!(
        judge_cheaper(Some(30), &steam, None, 20, 0.0),
        (None, Some(30))
    );
}

#[test]
fn old_summary_without_unchecked_wishes_reads_as_none() {
    let s: CheckSummary =
        serde_json::from_str(r#"{"at":1,"checked":2,"failed":0,"alerts":[],"error":null}"#)
            .unwrap();
    assert_eq!(s.unchecked_wishes, None);
    let mut s = s;
    s.unchecked_wishes = Some(12);
    let back: CheckSummary = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
    assert_eq!(back.unchecked_wishes, Some(12));
}

#[test]
fn cheaper_keeps_state_without_usable_data_and_is_off_at_zero() {
    let steam = price(0, 10000);
    assert_eq!(
        judge_cheaper(Some(30), &steam, None, 20, 0.0),
        (None, Some(30))
    );
    assert_eq!(judge_cheaper(None, &steam, None, 20, 0.0), (None, None));
    let none = gg("BRL", None);
    assert_eq!(
        judge_cheaper(Some(30), &steam, Some(&none), 20, 0.0),
        (None, Some(30))
    );
    let usd = gg("USD", Some(10));
    assert_eq!(
        judge_cheaper(Some(0), &steam, Some(&usd), 20, 0.0),
        (None, Some(0))
    );
    assert_eq!(cheaper_now(Some(0), 1000, 0), (None, Some(0)));
    assert_eq!(cheaper_now(None, 1000, 0), (None, None));
}

#[test]
fn cheaper_state_roundtrips_and_is_kept_for_items_not_judged() {
    let db = Db::open_in_memory().unwrap();
    let mut p = prev(10, false);
    p.cheaper = Some(35);
    store_prev(&db, &[(7, p.clone()), (8, prev(0, false))]).unwrap();
    let loaded = load_prev(&db).unwrap();
    assert_eq!(loaded[&7].cheaper, Some(35));
    assert_eq!(loaded[&8].cheaper, None, "never judged stays NULL");
    // A later check that did not judge the item (cheaper None) must not erase the state.
    let mut again = prev(20, true);
    again.cheaper = None;
    store_prev(&db, &[(7, again)]).unwrap();
    let loaded = load_prev(&db).unwrap();
    assert_eq!(loaded[&7].cheaper, Some(35));
    assert_eq!(loaded[&7].discount, 20);
    // Judged again: replaced, including a reset to 0.
    let mut reset = prev(20, true);
    reset.cheaper = Some(0);
    store_prev(&db, &[(7, reset)]).unwrap();
    assert_eq!(load_prev(&db).unwrap()[&7].cheaper, Some(0));
}

#[test]
fn judge_carries_the_stored_cheaper_state() {
    let mut p = prev(0, false);
    p.cheaper = Some(25);
    assert_eq!(judge(Some(&p), &price(0, 10000), None).1.cheaper, Some(25));
    assert_eq!(judge(None, &price(0, 10000), None).1.cheaper, None);
}

#[test]
fn cheaper_alerts_round_trip_through_the_history() {
    let db = Db::open_in_memory().unwrap();
    let cheaper = Alert {
        appid: 9,
        name: "Game 9".into(),
        kind: AlertKind::Cheaper,
        discount: 30,
        price: 7000,
        currency: "BRL".into(),
        steam_price: Some(10000),
        url: Some("https://gg.deals/game/g/".into()),
        bundle_name: None,
        low_price: None,
        bundle_items: None,
        outside_at: None,
    };
    let sale = Alert {
        kind: AlertKind::Sale,
        steam_price: None,
        url: None,
        ..cheaper.clone()
    };
    log_alerts(&db, 100, &[cheaper.clone(), sale.clone()]).unwrap();
    let log = alert_log(&db).unwrap();
    assert_eq!(log[0].alert, cheaper);
    assert_eq!(log[1].alert, sale);
    let json = serde_json::to_value(&log[0]).unwrap();
    assert_eq!(json["kind"], "cheaper");
    assert_eq!(json["steamPrice"], 10000);
}

fn game_bundle(missing: &[u32], price: i64, disc: u32, whole: bool, other: u32) -> GameBundle {
    GameBundle {
        game_appid: 10,
        bundleid: 500,
        name: "Big Pack".into(),
        missing: missing.to_vec(),
        other_unowned: other,
        final_price: price,
        bundle_discount_pct: disc,
        must_purchase_as_set: whole,
    }
}
fn dlc(appid: u32, final_: i64, free: bool) -> AppDetails {
    let mut d = details(appid, Some(10));
    d.is_free = free;
    d.price = if free || final_ == 0 {
        None
    } else {
        Some(price(0, final_))
    };
    d
}
fn index(v: &[AppDetails]) -> HashMap<u32, &AppDetails> {
    v.iter().map(|d| (d.appid, d)).collect()
}

#[test]
fn bundle_cost_applies_the_discount_to_what_is_missing() {
    let v = [dlc(1, 4000, false), dlc(2, 6000, false)];
    let c = bundle_cost(&game_bundle(&[1, 2, 2], 99999, 30, false, 0), &index(&v)).unwrap();
    assert_eq!((c.count, c.separate, c.price), (2, 10000, 7000));
    assert!(!c.incomplete);
    assert_eq!(c.currency, "BRL");
    assert_eq!(saving_percent(c.separate, c.price), 30);
}

#[test]
fn bundle_sold_whole_costs_its_full_price() {
    let v = [dlc(1, 4000, false), dlc(2, 6000, false)];
    let c = bundle_cost(&game_bundle(&[1, 2], 8000, 30, true, 0), &index(&v)).unwrap();
    assert_eq!((c.separate, c.price), (10000, 8000));
    assert_eq!(saving_percent(c.separate, c.price), 20);
    let dear = bundle_cost(&game_bundle(&[1, 2], 12000, 0, true, 0), &index(&v)).unwrap();
    assert_eq!(saving_percent(dear.separate, dear.price), 0);
}

#[test]
fn bundle_cost_ignores_free_items_and_flags_unknown_prices() {
    let v = [dlc(1, 4000, false), dlc(2, 0, true), dlc(3, 0, false)];
    let c = bundle_cost(&game_bundle(&[1, 2], 1, 50, false, 0), &index(&v)).unwrap();
    assert_eq!((c.count, c.separate, c.incomplete), (1, 4000, false));
    // 3 has no price, 9 is not known at all, other unowned apps in the bundle.
    assert!(
        bundle_cost(&game_bundle(&[1, 3], 1, 50, false, 0), &index(&v))
            .unwrap()
            .incomplete
    );
    assert!(
        bundle_cost(&game_bundle(&[1, 9], 1, 50, false, 0), &index(&v))
            .unwrap()
            .incomplete
    );
    assert!(
        bundle_cost(&game_bundle(&[1, 2], 1, 50, false, 2), &index(&v))
            .unwrap()
            .incomplete
    );
    assert_eq!(
        bundle_cost(&game_bundle(&[3, 9], 1, 50, false, 0), &index(&v)),
        None
    );
}

#[test]
fn saving_percent_is_floored_and_never_negative() {
    assert_eq!(saving_percent(10000, 7001), 29);
    assert_eq!(saving_percent(10000, 10000), 0);
    assert_eq!(saving_percent(0, 0), 0);
    assert_eq!(saving_percent(5000, 9000), 0);
}

#[test]
fn bundle_first_sighting_is_a_baseline_even_above_the_threshold() {
    assert_eq!(judge_bundle(None, 40, 20), (None, Some(40)));
    assert_eq!(judge_bundle(None, 5, 20), (None, Some(5)));
}

#[test]
fn bundle_alerts_on_crossing_and_on_a_ten_point_gain_only() {
    assert_eq!(judge_bundle(Some(5), 25, 20), (Some(25), Some(25)));
    assert_eq!(judge_bundle(Some(25), 25, 20), (None, Some(25)));
    assert_eq!(judge_bundle(Some(25), 34, 20), (None, Some(25)));
    assert_eq!(judge_bundle(Some(25), 35, 20), (Some(35), Some(35)));
    // Below the threshold: the real value is stored, and crossing again alerts.
    assert_eq!(judge_bundle(Some(30), 10, 20), (None, Some(10)));
    assert_eq!(judge_bundle(Some(10), 22, 20), (Some(22), Some(22)));
    // Off: nothing changes.
    assert_eq!(judge_bundle(Some(10), 50, 0), (None, Some(10)));
}

#[test]
fn bundle_alerts_build_the_alert_and_respect_mutes_and_state() {
    let v = [dlc(1, 4000, false), dlc(2, 6000, false)];
    let items = index(&v);
    let names: HashMap<u32, String> = [(10, "Base Game".to_string())].into();
    let b = [game_bundle(&[1, 2], 99999, 30, false, 0)];
    let none = HashMap::new();
    // First sighting: baseline only.
    let (a, st) = bundle_alerts(&b, &names, &items, &none, &HashSet::new(), 20);
    assert!(a.is_empty());
    assert_eq!(st, vec![((500, 10), Some(30))]);
    // Known below the threshold: alerts with the bundle's data.
    let prev: HashMap<BundleKey, u32> = [((500, 10), 5)].into();
    let (a, st) = bundle_alerts(&b, &names, &items, &prev, &HashSet::new(), 20);
    assert_eq!(st, vec![((500, 10), Some(30))]);
    assert_eq!(a.len(), 1);
    let al = &a[0];
    assert_eq!(
        (al.appid, al.kind, al.discount),
        (10, AlertKind::Bundle, 30)
    );
    assert_eq!((al.price, al.steam_price), (7000, Some(10000)));
    assert_eq!(al.name, "Base Game");
    assert_eq!(al.bundle_name.as_deref(), Some("Big Pack"));
    assert_eq!(
        al.url.as_deref(),
        Some("https://store.steampowered.com/bundle/500/")
    );
    // Muted base game: no alert, state forgotten.
    let muted: HashSet<u32> = [10].into();
    let (a, st) = bundle_alerts(&b, &names, &items, &prev, &muted, 20);
    assert!(a.is_empty());
    assert_eq!(st, vec![((500, 10), None)]);
    // Incomplete comparison: nothing, state untouched.
    let inc = [game_bundle(&[1, 2], 1, 30, false, 1)];
    let (a, st) = bundle_alerts(&inc, &names, &items, &prev, &HashSet::new(), 20);
    assert!(a.is_empty() && st.is_empty());
}

#[test]
fn bundle_prices_come_from_the_scan_and_fresh_wins() {
    let mk = |a, f| crate::scan::MissingDlc {
        game_appid: 10,
        game_name: "G".into(),
        dlc: dlc(a, f, false),
        covered_by: if a == 2 {
            vec!["Pass".into()]
        } else {
            Vec::new()
        },
        includes: Vec::new(),
    };
    let scanned = [mk(1, 4000), mk(2, 6000)];
    let newer = [dlc(1, 3000, false)];
    let m = bundle_price_map(&scanned, &index(&newer));
    assert_eq!(m[&1].price.as_ref().unwrap().final_, 3000);
    // A covered item (absent from the price check) still gets its saved price.
    assert_eq!(m[&2].price.as_ref().unwrap().final_, 6000);
    let b = game_bundle(&[1, 2], 99999, 30, false, 0);
    assert!(!bundle_cost(&b, &m).unwrap().incomplete);
    assert!(bundle_cost(&b, &index(&newer)).unwrap().incomplete);
}

#[test]
fn the_scan_time_is_read_without_the_rest() {
    assert_eq!(
        scan_time_of(r#"{"items":[{"x":1}],"failedGames":0,"scannedAt":1700000000}"#),
        1_700_000_000
    );
    // Saved before the field existed, damaged, or nonsense: unknown (0), never an error.
    assert_eq!(scan_time_of(r#"{"items":[]}"#), 0);
    assert_eq!(scan_time_of("not json"), 0);
    assert_eq!(scan_time_of(""), 0);
    assert_eq!(scan_time_of(r#"{"scannedAt":-5}"#), 0);
    assert_eq!(scan_time_of(r#"{"scannedAt":"soon"}"#), 0);
}

#[test]
fn the_stored_scan_time_comes_from_the_saved_scan() {
    let db = Db::open_in_memory().unwrap();
    assert_eq!(stored_scan_at(&db), 0);
    db.cache_put(
        crate::scan::LAST_SCAN_KEY,
        r#"{"items":[],"scannedAt":1234}"#,
    )
    .unwrap();
    assert_eq!(stored_scan_at(&db), 1234);
    db.cache_put(crate::scan::LAST_SCAN_KEY, "{broken").unwrap();
    assert_eq!(stored_scan_at(&db), 0);
}

#[test]
fn only_cheaper_alerts_get_the_price_time() {
    let d = details(11, Some(10));
    let g = gg("BRL", Some(7000));
    let mut a = item_alerts(
        &d,
        &price(50, 10000),
        false,
        Some(AlertKind::Sale),
        Some((27, &g)),
        0.0,
    );
    assert_eq!(a.len(), 2);
    stamp_outside(&mut a, 11, Some(1_700_000_000));
    assert_eq!(a[0].outside_at, None);
    assert_eq!(a[1].outside_at, Some(1_700_000_000));
    // Another item's alert, or an unknown / zero time, is left alone.
    stamp_outside(&mut a, 99, Some(5));
    stamp_outside(&mut a, 11, Some(0));
    assert_eq!(a[1].outside_at, None);
    // An alert saved before the field existed still loads.
    let old = r#"{"appid":1,"name":"G","kind":"cheaper","discount":30,"price":1,"currency":"BRL"}"#;
    assert_eq!(serde_json::from_str::<Alert>(old).unwrap().outside_at, None);
}

#[test]
fn old_scans_are_not_trusted_for_bundles() {
    let day = 86_400;
    assert!(scan_fresh_for_bundles(0, 99 * day));
    assert!(scan_fresh_for_bundles(100 * day, 110 * day));
    assert!(!scan_fresh_for_bundles(100 * day, 115 * day));
}

#[test]
fn stale_bundle_states_are_forgotten() {
    let prev: HashMap<BundleKey, u32> = [((500, 10), 30), ((501, 10), 5), ((500, 11), 7)].into();
    let scanned = [game_bundle(&[1, 2], 1, 1, false, 0)];
    assert_eq!(
        stale_bundle_states(&prev, &scanned),
        vec![((500, 11), None), ((501, 10), None)]
    );
    let db = Db::open_in_memory().unwrap();
    store_bundle_state(&db, &[((1, 10), Some(30))]).unwrap();
    clear_bundle_state(&db).unwrap();
    assert!(load_bundle_state(&db).unwrap().is_empty());
}

#[test]
fn bundle_state_roundtrips_and_forgets() {
    let db = Db::open_in_memory().unwrap();
    store_bundle_state(&db, &[((1, 10), Some(30)), ((2, 10), Some(5))]).unwrap();
    store_bundle_state(&db, &[((1, 10), Some(40)), ((2, 10), None)]).unwrap();
    let s = load_bundle_state(&db).unwrap();
    assert_eq!(s.len(), 1);
    assert_eq!(s[&(1, 10)], 40);
}

#[test]
fn refresh_takes_current_prices_and_drops_unreturned_bundles() {
    let old = [
        game_bundle(&[1, 2], 9000, 10, false, 0),
        GameBundle {
            bundleid: 501,
            ..game_bundle(&[1, 2], 9000, 10, false, 0)
        },
    ];
    let mut d = HashMap::new();
    d.insert(
        500,
        SteamBundle {
            bundleid: 500,
            name: "Renamed".into(),
            included_appids: vec![1, 2],
            final_price: 5000,
            bundle_discount_pct: 40,
            must_purchase_as_set: true,
        },
    );
    let r = refresh_bundles(&old, &d);
    assert_eq!(r.len(), 1);
    assert_eq!((r[0].final_price, r[0].bundle_discount_pct), (5000, 40));
    assert!(r[0].must_purchase_as_set);
    assert_eq!(r[0].name, "Renamed");
    assert_eq!(r[0].missing, vec![1, 2]);
}

#[test]
fn bundle_alerts_round_trip_through_the_history() {
    let db = Db::open_in_memory().unwrap();
    let al = Alert {
        appid: 10,
        name: "Base Game".into(),
        kind: AlertKind::Bundle,
        discount: 30,
        price: 7000,
        currency: "BRL".into(),
        steam_price: Some(10000),
        url: Some(bundle_url(500)),
        bundle_name: Some("Big Pack".into()),
        low_price: None,
        bundle_items: None,
        outside_at: None,
    };
    log_alerts(&db, 100, std::slice::from_ref(&al)).unwrap();
    assert_eq!(alert_log(&db).unwrap()[0].alert, al);
    let json = serde_json::to_value(&alert_log(&db).unwrap()[0]).unwrap();
    assert_eq!(json["kind"], "bundle");
    assert_eq!(json["bundleName"], "Big Pack");
}

fn soon(appid: u32, coming: bool) -> AppDetails {
    let mut d = details(appid, None);
    d.coming_soon = coming;
    d
}

#[test]
fn release_first_sighting_is_a_baseline_never_an_alert() {
    assert_eq!(judge_release(None, true), (false, Some(true)));
    // Seen only once released: nothing to remember, nothing to say.
    assert_eq!(judge_release(None, false), (false, None));
}

#[test]
fn release_alerts_only_on_the_coming_soon_to_released_transition() {
    assert_eq!(judge_release(Some(true), false), (true, Some(false)));
    assert_eq!(judge_release(Some(true), true), (false, Some(true)));
    assert_eq!(judge_release(Some(false), false), (false, Some(false)));
    // Pushed back to unreleased, then released again: alerts again.
    assert_eq!(judge_release(Some(false), true), (false, Some(true)));
}

#[test]
fn release_step_alerts_with_the_price_and_respects_mutes() {
    let mut out = soon(1, false);
    out.name = "Out Now".into();
    out.price = Some(price(0, 2990));
    let muted_item = soon(2, false);
    let items = [&out, &muted_item, &soon(3, true), &soon(4, false)];
    let prev: HashMap<u32, bool> = [(1, true), (2, true), (3, false)].into();
    let muted: HashSet<u32> = [2].into();
    let (alerts, states) = release_step(&items, &prev, &muted);
    assert_eq!(alerts.len(), 1);
    assert_eq!(alerts[0].kind, AlertKind::Released);
    assert_eq!((alerts[0].appid, alerts[0].price), (1, 2990));
    assert_eq!(alerts[0].currency, "BRL");
    // The muted item's state is still updated; item 4 was never unreleased.
    assert_eq!(states, vec![(1, false), (2, false), (3, true)]);
}

#[test]
fn release_without_a_price_yet_has_an_empty_currency() {
    let a = release_alert(&soon(7, false), false).unwrap();
    assert_eq!((a.price, a.currency.as_str()), (0, ""));
    assert!(release_alert(&soon(7, false), true).is_none());
}

#[test]
fn release_state_and_alert_round_trip() {
    let db = Db::open_in_memory().unwrap();
    store_release_state(&db, &[(1, true), (2, false)]).unwrap();
    store_release_state(&db, &[(1, false)]).unwrap();
    let s = load_release_state(&db).unwrap();
    assert_eq!((s[&1], s[&2]), (false, false));
    let a = release_alert(&soon(9, false), false).unwrap();
    log_alerts(&db, 100, std::slice::from_ref(&a)).unwrap();
    let log = alert_log(&db).unwrap();
    assert_eq!(log[0].alert, a);
    assert_eq!(log[0].alert.kind, AlertKind::Released);
}

#[test]
fn set_errors_keeps_the_first_and_counts_the_rest() {
    let mut s = CheckSummary::default();
    set_errors(&mut s, vec![]);
    assert!(s.error.is_none());
    assert_eq!(s.more_errors, 0);
    let one = AppError::Cancelled.info();
    set_errors(&mut s, vec![one.clone(), one.clone(), one.clone()]);
    assert_eq!(s.error, Some(one));
    assert_eq!(s.more_errors, 2);
}

fn hl(amount: i64, currency: &str) -> crate::sources::ggdeals::HistoryLow {
    crate::sources::ggdeals::HistoryLow {
        amount,
        currency: currency.into(),
    }
}

fn flags(
    discount: u32,
    final_: i64,
    cur: &str,
    cached: Option<i64>,
    fresh: Option<i64>,
    consulted: bool,
) -> (bool, bool, bool) {
    let c = cached.map(|a| hl(a, "BRL"));
    let f = sale_flags(
        discount,
        final_,
        known_low(cur, c.as_ref(), fresh),
        consulted,
    );
    (f.on_sale, f.at_low, f.unknown)
}

#[test]
fn counts_on_sale_and_lowest() {
    // Not on sale: never low, never unknown.
    assert_eq!(
        flags(0, 1000, "BRL", Some(1000), None, true),
        (false, false, false)
    );
    // Stored low (an item already notified is not looked up again) still counts.
    assert_eq!(
        flags(50, 1000, "BRL", Some(1000), None, true),
        (true, true, false)
    );
    assert_eq!(
        flags(50, 800, "BRL", Some(1000), None, true),
        (true, true, false)
    );
    // Above the low does not count, whatever low_notified said.
    assert_eq!(
        flags(50, 1001, "BRL", Some(1000), None, true),
        (true, false, false)
    );
    // Different currency: stored low ignored; consulted, so not unknown.
    assert_eq!(
        flags(50, 500, "USD", Some(1000), None, true),
        (true, false, false)
    );
    // Never consulted: unknown. Consulted with no data: not unknown, not low.
    assert_eq!(
        flags(50, 1000, "BRL", None, None, false),
        (true, false, true)
    );
    assert_eq!(
        flags(50, 1000, "BRL", None, None, true),
        (true, false, false)
    );
    // This check's lookup alone, and the lower of stored and fresh.
    assert_eq!(
        flags(50, 900, "BRL", None, Some(900), true),
        (true, true, false)
    );
    assert_eq!(
        flags(50, 900, "BRL", Some(1000), Some(800), true),
        (true, false, false)
    );
    assert_eq!(
        flags(50, 800, "BRL", Some(1000), Some(800), true),
        (true, true, false)
    );
    // A zero low is not a low (same as the lists).
    assert_eq!(
        flags(50, 0, "BRL", Some(0), None, true),
        (true, false, false)
    );
}

#[test]
fn old_summaries_have_no_low_counts() {
    let old = r#"{"at":5,"checked":1,"failed":0,"alerts":[],"error":null,"onSale":3,"atLow":1}"#;
    let s: CheckSummary = serde_json::from_str(old).unwrap();
    assert_eq!(
        (s.low_unknown, s.wishlist_at_low, s.wishlist_low_unknown),
        (None, None, None)
    );
    let json = serde_json::to_string(&CheckSummary {
        low_unknown: Some(2),
        wishlist_at_low: Some(1),
        wishlist_low_unknown: Some(0),
        ..Default::default()
    })
    .unwrap();
    assert!(json.contains("\"lowUnknown\":2") && json.contains("\"wishlistAtLow\":1"));
}

#[test]
fn price_time_survives_failed_attempts() {
    let ok = CheckSummary {
        at: 100,
        checked: 5,
        ..Default::default()
    };
    let mut a = CheckSummary {
        at: 200,
        ..Default::default()
    };
    carry_price_at(Some(&ok), &mut a);
    assert_eq!(a.price_at, Some(100));
    let mut b = CheckSummary {
        at: 300,
        ..Default::default()
    };
    carry_price_at(Some(&a), &mut b);
    assert_eq!(b.price_at, Some(100));
    let mut c = CheckSummary {
        at: 400,
        checked: 3,
        ..Default::default()
    };
    carry_price_at(Some(&b), &mut c);
    assert_eq!(c.price_at, Some(400));
    let mut d = CheckSummary {
        at: 500,
        ..Default::default()
    };
    carry_price_at(None, &mut d);
    assert_eq!(d.price_at, None);
}

#[test]
fn old_saved_summaries_have_no_counts() {
    let old = r#"{"at":5,"checked":3,"failed":0,"alerts":[],"error":null}"#;
    let s: CheckSummary = serde_json::from_str(old).unwrap();
    assert_eq!((s.on_sale, s.at_low), (None, None));
}

#[test]
fn due_time() {
    assert_eq!(next_due(None, 6), 0);
    let ok = CheckSummary {
        at: 1000,
        checked: 3,
        ..Default::default()
    };
    assert_eq!(next_due(Some(&ok), 6), 1000 + 6 * 3600);
    let failed = CheckSummary {
        at: 1000,
        error: Some(AppError::Cancelled.info()),
        ..Default::default()
    };
    assert_eq!(next_due(Some(&failed), 6), 1000 + RETRY_AFTER_FAILURE);
    let partial = CheckSummary {
        at: 1000,
        checked: 50,
        error: Some(AppError::Cancelled.info()),
        ..Default::default()
    };
    assert_eq!(next_due(Some(&partial), 6), 1000 + RETRY_AFTER_FAILURE);
}

#[test]
fn a_steam_pause_reschedules_the_check_for_when_it_ends() {
    let paused = CheckSummary {
        at: 1000,
        error: Some(AppError::SteamRateLimited { until: 1600 }.info()),
        ..Default::default()
    };
    assert_eq!(next_due(Some(&paused), 6), 1600 + RESUME_MARGIN);
    // Never later than the normal interval, never before the check itself.
    let far = CheckSummary {
        at: 1000,
        error: Some(AppError::SteamRateLimited { until: 10_000_000 }.info()),
        ..Default::default()
    };
    assert_eq!(next_due(Some(&far), 6), 1000 + 6 * 3600);
    let past = CheckSummary {
        at: 1000,
        error: Some(AppError::SteamRateLimited { until: 5 }.info()),
        ..Default::default()
    };
    assert_eq!(next_due(Some(&past), 6), 1001);
}

#[test]
fn repeated_pauses_back_off_to_the_retry_delay() {
    let mk = |n| CheckSummary {
        at: 1000,
        throttled_in_a_row: n,
        error: Some(AppError::SteamRateLimited { until: 1060 }.info()),
        ..Default::default()
    };
    assert_eq!(next_due(Some(&mk(1)), 6), 1060 + RESUME_MARGIN);
    assert_eq!(next_due(Some(&mk(2)), 6), 1000 + RETRY_AFTER_FAILURE);
    assert_eq!(next_due(Some(&mk(5)), 6), 1000 + RETRY_AFTER_FAILURE);
    // A long pause still wins over the floor.
    let long = CheckSummary {
        error: Some(AppError::SteamRateLimited { until: 1000 + 3000 }.info()),
        ..mk(3)
    };
    assert_eq!(next_due(Some(&long), 6), 4005);
}

#[test]
fn a_pause_labels_the_lost_batches_with_one_typed_error() {
    // Failed batches while the pause is on: the typed error, not "N items not checked".
    let mut errors: Vec<ErrorInfo> = throttle_error(4, Some(1600)).into_iter().collect();
    // Another step hit the same pause, after an unrelated failure.
    errors.insert(
        0,
        AppError::coded(Code::Network, Some(Source::Itad), "x").info(),
    );
    errors.push(AppError::SteamRateLimited { until: 1600 }.info());
    finish_errors(&mut errors, 4);
    let s = CheckSummary {
        error: None,
        ..Default::default()
    };
    let mut s = s;
    set_errors(&mut s, errors);
    let e = s.error.unwrap();
    assert_eq!(e.code, RATE_LIMITED);
    assert_eq!(e.params.until, Some(1600));
    assert_eq!(s.more_errors, 1, "pause error once + the other source");
    // No pause when nothing failed, or when the pause began without losing anything.
    assert!(throttle_error(0, Some(1600)).is_none());
    assert!(throttle_error(3, None).is_none());
    // Failures without a pause keep the generic error.
    let mut plain = Vec::new();
    finish_errors(&mut plain, 3);
    assert_eq!(plain.len(), 1);
    assert_ne!(plain[0].code, RATE_LIMITED);
    let mut none = Vec::new();
    finish_errors(&mut none, 0);
    assert!(none.is_empty());
}

#[test]
fn the_pause_error_survives_the_stored_summary() {
    let s = CheckSummary {
        at: 1000,
        failed: 3,
        error: Some(AppError::SteamRateLimited { until: 1600 }.info()),
        ..Default::default()
    };
    let back: CheckSummary = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
    assert_eq!(back, s);
    assert_eq!(back.error.unwrap().params.until, Some(1600));
}

// ---- item 81/82: discount floor, per-item mode, top of the wishlist ----

#[test]
fn floor_holds_back_only_the_ordinary_sale() {
    use AlertKind::*;
    use AlertMode::*;
    assert!(alert_passes(Sale, 50, 50, Any, false));
    assert!(!alert_passes(Sale, 49, 50, Any, false));
    // Floor 0 is the old behaviour.
    assert!(alert_passes(Sale, 1, 0, Any, false));
    // Lowest ever, free now and the other kinds always pass.
    assert!(alert_passes(Low, 10, 75, Any, false));
    assert!(alert_passes(Free, 100, 75, Any, false));
    assert!(alert_passes(Cheaper, 30, 75, Any, false));
    assert!(alert_passes(Bundle, 30, 75, Any, false));
    assert!(alert_passes(Released, 0, 75, Any, false));
}

#[test]
fn only_low_mode_blocks_the_sale_but_keeps_low_and_free() {
    use AlertKind::*;
    use AlertMode::*;
    assert!(!alert_passes(Sale, 90, 0, OnlyLow, false));
    assert!(
        !alert_passes(Sale, 90, 0, OnlyLow, true),
        "top N does not override only-low"
    );
    assert!(alert_passes(Low, 10, 75, OnlyLow, false));
    assert!(alert_passes(Free, 100, 75, OnlyLow, false));
    assert!(alert_passes(Cheaper, 30, 75, OnlyLow, false));
}

#[test]
fn muted_mode_blocks_everything() {
    for k in [
        AlertKind::Sale,
        AlertKind::Low,
        AlertKind::Free,
        AlertKind::Cheaper,
    ] {
        assert!(!alert_passes(k, 100, 0, AlertMode::Muted, true));
    }
}

#[test]
fn top_priority_bypasses_the_floor_and_only_the_floor() {
    assert!(alert_passes(AlertKind::Sale, 10, 75, AlertMode::Any, true));
    assert!(!alert_passes(
        AlertKind::Sale,
        10,
        75,
        AlertMode::Any,
        false
    ));
    assert!(in_top_priority(1, 10) && in_top_priority(10, 10));
    assert!(!in_top_priority(11, 10));
    assert!(!in_top_priority(0, 10), "no order set is never top");
    assert!(!in_top_priority(1, 0), "off at 0");
}

#[test]
fn top_n_counts_positions_not_raw_priority_values() {
    use crate::sources::steam::WishlistEntry;
    let e = |appid, priority| WishlistEntry {
        appid,
        priority,
        date_added: 0,
    };
    // Gaps after removals: the first 3 are the 3 lowest values, whatever they are.
    let r = priority_ranks(&[e(1, 20), e(2, 2), e(3, 9), e(4, 0), e(5, 5), e(6, 14)]);
    assert_eq!(r[&2], 1);
    assert_eq!(r[&5], 2);
    assert_eq!(r[&3], 3);
    assert!(!r.contains_key(&4));
    assert!(in_top_priority(r[&3], 3) && !in_top_priority(r[&6], 3));
}

#[test]
fn muting_clears_only_low_so_unmuting_goes_back_to_any() {
    let db = Db::open_in_memory().unwrap();
    set_alert_mode(&db, 1, "A", AlertMode::OnlyLow).unwrap();
    set_alert_mode(&db, 2, "B", AlertMode::OnlyLow).unwrap();
    set_muted(&db, 1, "A", true).unwrap();
    set_muted_many(
        &db,
        &[Muted {
            appid: 2,
            name: "B".into(),
        }],
        true,
    )
    .unwrap();
    assert!(only_low_list(&db).unwrap().is_empty());
    set_muted(&db, 1, "A", false).unwrap();
    assert!(only_low_list(&db).unwrap().is_empty());
}

#[test]
fn moving_the_floor_never_replays_a_discount_already_seen() {
    let pr = |d: u32| price(d, 10000 - i64::from(d) * 100);
    // Floor 50: a 30% sale appears and is held back, but its state is stored.
    let (a, st) = judge(Some(&prev(0, false)), &pr(30), None);
    assert_eq!(a, Some(AlertKind::Sale));
    assert!(!alert_passes(a.unwrap(), 30, 50, AlertMode::Any, false));
    assert_eq!(st.discount, 30);
    // The owner lowers the floor to 25: the same 30% is not a change, so nothing to alert.
    let (a, st) = judge(Some(&st), &pr(30), None);
    assert_eq!(a, None);
    // Only a later increase alerts, and it passes the new floor.
    let (a, _) = judge(Some(&st), &pr(40), None);
    assert_eq!(a, Some(AlertKind::Sale));
    assert!(alert_passes(a.unwrap(), 40, 25, AlertMode::Any, false));
    // Raising the floor later does not alert either, and a held-back sale that ended and came
    // back above the floor alerts as a new sale.
    let (a, st) = judge(Some(&prev(30, false)), &pr(0), None);
    assert_eq!(a, None);
    let (a, _) = judge(Some(&st), &pr(60), None);
    assert!(alert_passes(a.unwrap(), 60, 50, AlertMode::Any, false));
}

#[test]
fn a_lowest_ever_under_the_floor_still_alerts_once() {
    let (a, st) = judge(Some(&prev(0, false)), &price(20, 8000), Some(8000));
    assert_eq!(a, Some(AlertKind::Low));
    assert!(alert_passes(AlertKind::Low, 20, 75, AlertMode::Any, false));
    let (a, _) = judge(Some(&st), &price(20, 8000), Some(8000));
    assert_eq!(a, None);
}

#[test]
fn alert_rules_are_validated_and_default_to_off() {
    let db = Db::open_in_memory().unwrap();
    assert_eq!((min_alert_discount(&db), top_priority_always(&db)), (0, 0));
    save_alert_rules(&db, 50, 25, None).unwrap();
    assert_eq!(
        (min_alert_discount(&db), top_priority_always(&db)),
        (50, 25)
    );
    assert!(save_alert_rules(&db, 96, 0, None).is_err());
    assert!(save_alert_rules(&db, 0, 7, None).is_err());
    assert_eq!(
        (min_alert_discount(&db), top_priority_always(&db)),
        (50, 25)
    );
}

#[test]
fn floor_for_picks_the_floor_per_class() {
    use FloorClass::*;
    // No DLC floor: everything follows the list.
    for c in [List, Dlc, Unknown] {
        assert_eq!(floor_for(35, None, c), 35);
    }
    assert_eq!(floor_for(35, Some(75), List), 35);
    assert_eq!(floor_for(35, Some(75), Dlc), 75);
    assert_eq!(floor_for(35, Some(0), Dlc), 0);
    // Unknown: the lower of the two.
    assert_eq!(floor_for(35, Some(75), Unknown), 35);
    assert_eq!(floor_for(50, Some(25), Unknown), 25);
}

#[test]
fn floor_class_puts_the_wishlist_first() {
    use FloorClass::*;
    // A DLC on the wishlist follows the list, whether the wishlist was read or came from cache.
    assert_eq!(floor_class(true, true, true), List);
    assert_eq!(floor_class(true, true, false), List);
    // Not a missing DLC: always the list.
    assert_eq!(floor_class(false, false, true), List);
    assert_eq!(floor_class(false, false, false), List);
    assert_eq!(floor_class(false, true, true), Dlc);
    assert_eq!(floor_class(false, true, false), Unknown);
}

#[test]
fn dlc_floor_absent_zero_invalid_and_round_trip() {
    let db = Db::open_in_memory().unwrap();
    assert_eq!(min_dlc_alert_discount(&db), None);
    save_alert_rules(&db, 35, 0, Some(50)).unwrap();
    assert_eq!(min_dlc_alert_discount(&db), Some(50));
    save_alert_rules(&db, 35, 0, Some(0)).unwrap();
    assert_eq!(min_dlc_alert_discount(&db), Some(0));
    assert_eq!(min_alert_discount(&db), 35);
    // Above the maximum is refused and keeps the stored value.
    assert!(save_alert_rules(&db, 35, 0, Some(96)).is_err());
    assert_eq!(min_dlc_alert_discount(&db), Some(0));
    // Back to "same as the list".
    save_alert_rules(&db, 35, 0, None).unwrap();
    assert_eq!(min_dlc_alert_discount(&db), None);
    // Garbage or out-of-range stored values read as absent.
    for bad in ["abc", "96", "-1", ""] {
        db.set_setting(MIN_DLC_ALERT_SETTING, bad).unwrap();
        assert_eq!(min_dlc_alert_discount(&db), None, "{bad}");
    }
}

#[test]
fn item_mode_is_stored_and_muted_and_only_low_never_overlap() {
    let db = Db::open_in_memory().unwrap();
    set_alert_mode(&db, 5, "Game", AlertMode::OnlyLow).unwrap();
    assert_eq!(only_low_list(&db).unwrap(), vec![5]);
    assert!(muted_list(&db).unwrap().is_empty());
    // Muting takes it out of "only low" and uses the existing mute list.
    set_alert_mode(&db, 5, "Game", AlertMode::Muted).unwrap();
    assert!(only_low_list(&db).unwrap().is_empty());
    assert_eq!(muted_list(&db).unwrap().len(), 1);
    // Back to only low unmutes it.
    set_alert_mode(&db, 5, "Game", AlertMode::OnlyLow).unwrap();
    assert!(muted_list(&db).unwrap().is_empty());
    assert_eq!(only_low_list(&db).unwrap(), vec![5]);
    set_alert_mode(&db, 5, "Game", AlertMode::Any).unwrap();
    assert!(only_low_list(&db).unwrap().is_empty());
    assert!(set_alert_mode(&db, 0, "x", AlertMode::Any).is_err());
}

#[test]
fn mode_of_follows_the_base_game() {
    let muted: HashSet<u32> = [1].into();
    let low: HashSet<u32> = [2].into();
    assert_eq!(
        mode_of(&muted, &low, &details(10, Some(1))),
        AlertMode::Muted
    );
    assert_eq!(
        mode_of(&muted, &low, &details(10, Some(2))),
        AlertMode::OnlyLow
    );
    assert_eq!(mode_of(&muted, &low, &details(2, None)), AlertMode::OnlyLow);
    assert_eq!(mode_of(&muted, &low, &details(3, None)), AlertMode::Any);
}

fn stall_summary(at: i64, checked: u32, error: Option<&str>) -> CheckSummary {
    CheckSummary {
        at,
        checked,
        error: error.map(|code| ErrorInfo {
            code: code.into(),
            params: Default::default(),
            message: String::new(),
        }),
        price_at: Some(at - 100),
        ..Default::default()
    }
}

fn run_stall(sums: &[CheckSummary]) -> Vec<Option<i64>> {
    let mut st = StallState::default();
    sums.iter()
        .map(|s| {
            let (n, since) = stall_step(&st, s);
            st = n;
            since
        })
        .collect()
}

#[test]
fn stalled_notice_waits_for_three_failures_and_fires_once() {
    let fail = |at| stall_summary(at, 0, Some("network"));
    // Prices are fresh (price_at just before the first failure), so only the count matters.
    let out = run_stall(&[fail(1000), fail(2000)]);
    assert_eq!(out, vec![None, None], "two failures do not warn");
    let out = run_stall(&[fail(1000), fail(2000), fail(3000), fail(4000), fail(5000)]);
    assert_eq!(
        out,
        vec![None, None, Some(2900), None, None],
        "one warning per episode"
    );
}

#[test]
fn a_good_check_rearms_the_stalled_notice() {
    let fail = |at| stall_summary(at, 0, Some("network"));
    let good = stall_summary(4000, 5, None);
    let out = run_stall(&[
        fail(1000),
        fail(2000),
        fail(3000),
        good,
        fail(5000),
        fail(6000),
        fail(7000),
    ]);
    assert_eq!(
        out,
        vec![None, None, Some(2900), None, None, None, Some(6900)]
    );
    // A partial failure that still priced something is a good check too.
    let partial = stall_summary(4000, 3, Some("network"));
    assert_eq!(
        stall_step(
            &StallState {
                errors: 2,
                first_error_at: Some(1),
                notified: false
            },
            &partial
        )
        .0,
        StallState::default()
    );
}

#[test]
fn steam_pause_and_empty_checks_do_not_count_as_failures() {
    let fail = |at| stall_summary(at, 0, Some("network"));
    let paused = |at| stall_summary(at, 0, Some(RATE_LIMITED));
    let out = run_stall(&[
        fail(1000),
        paused(2000),
        fail(3000),
        paused(4000),
        fail(5000),
    ]);
    // Only three real failures, in total: the third one warns, the pauses were skipped.
    assert_eq!(out, vec![None, None, None, None, Some(4900)]);
    let st = StallState {
        errors: 2,
        first_error_at: Some(1),
        notified: false,
    };
    let mut empty = stall_summary(9000, 0, None);
    empty.empty = Some("noAccount".into());
    assert_eq!(stall_step(&st, &empty), (st.clone(), None));
    // A check that ended on the pause never warns, even with old prices.
    let mut old = paused(9000 + 3 * STALL_SECS);
    old.price_at = Some(1);
    assert_eq!(
        stall_step(&StallState::default(), &old),
        (StallState::default(), None)
    );
}

#[test]
fn no_new_price_for_a_day_warns_on_the_second_failing_check() {
    let day = 10 * STALL_SECS;
    let old_failure = |at| {
        let mut s = stall_summary(at, 0, Some("network"));
        s.price_at = Some(day - STALL_SECS - 1);
        s
    };
    // One failure after a long sleep (network not up yet) is tolerated.
    let first = old_failure(day);
    let (st, since) = stall_step(&StallState::default(), &first);
    assert_eq!(since, None);
    assert!(!st.notified);
    // A second one right away (manual clicks) is still too soon.
    let (st, since) = stall_step(&st, &old_failure(day + 10));
    assert_eq!(since, None);
    // A failure a retry later confirms it.
    let (st, since) = stall_step(&st, &old_failure(day + STALL_MIN_SPAN));
    assert_eq!(since, first.price_at);
    assert!(st.notified);
    // Just inside the day: the second failure does not warn on age alone.
    let mut s = stall_summary(day + STALL_MIN_SPAN, 0, Some("network"));
    s.price_at = Some(day + STALL_MIN_SPAN - STALL_SECS);
    let prev = StallState {
        errors: 1,
        first_error_at: Some(day),
        notified: false,
    };
    assert_eq!(stall_step(&prev, &s).1, None);
}

#[test]
fn failures_in_quick_succession_do_not_warn() {
    let fail = |at| stall_summary(at, 0, Some("network"));
    // Three manual clicks in seconds: no warning; the next failure after the span does.
    let out = run_stall(&[
        fail(1000),
        fail(1005),
        fail(1010),
        fail(1015),
        fail(1000 + STALL_MIN_SPAN),
        fail(1000 + 2 * STALL_MIN_SPAN),
    ]);
    assert_eq!(out[..4], [None, None, None, None]);
    assert_eq!(out[4], Some(1000 + STALL_MIN_SPAN - 100));
    assert_eq!(out[5], None, "still one notice per episode");
}

#[test]
fn a_fresh_install_with_no_check_never_warns() {
    // Nothing priced yet (price_at None) and the first failures are not enough on their own.
    let mut s = stall_summary(5000, 0, Some("network"));
    s.price_at = None;
    assert_eq!(stall_step(&StallState::default(), &s).1, None);
    assert_eq!(
        stall_step(&StallState::default(), &CheckSummary::default()).1,
        None
    );
    let empty = CheckSummary {
        empty: Some("noAccount".into()),
        ..Default::default()
    };
    assert_eq!(
        stall_step(&StallState::default(), &empty),
        (StallState::default(), None)
    );
}

#[test]
fn stall_state_is_stored_as_json_in_settings() {
    let db = Db::open_in_memory().unwrap();
    assert_eq!(load_stall(&db), StallState::default());
    let st = StallState {
        errors: 3,
        first_error_at: Some(7),
        notified: true,
    };
    db.set_setting(STALL_SETTING, &serde_json::to_string(&st).unwrap())
        .unwrap();
    assert_eq!(load_stall(&db), st);
}

#[test]
fn sale_alerts_carry_the_lowest_price_only_when_it_is_below() {
    assert_eq!(
        sale_low_context(AlertKind::Sale, 2000, Some(1500)),
        Some(1500)
    );
    assert_eq!(sale_low_context(AlertKind::Sale, 2000, Some(2000)), None);
    assert_eq!(sale_low_context(AlertKind::Sale, 2000, Some(2500)), None);
    assert_eq!(sale_low_context(AlertKind::Sale, 2000, None), None);
    assert_eq!(sale_low_context(AlertKind::Low, 2000, Some(1500)), None);
}

#[test]
fn low_price_survives_the_alert_history_and_old_json() {
    let db = Db::open_in_memory().unwrap();
    let a = Alert {
        appid: 1,
        name: "G".into(),
        kind: AlertKind::Sale,
        discount: 40,
        price: 2000,
        currency: "BRL".into(),
        steam_price: None,
        url: None,
        bundle_name: None,
        low_price: Some(1500),
        bundle_items: None,
        outside_at: None,
    };
    log_alerts(&db, 10, std::slice::from_ref(&a)).unwrap();
    assert_eq!(alert_log(&db).unwrap()[0].alert, a);
    let old = r#"{"appid":1,"name":"G","kind":"sale","discount":40,"price":2000,"currency":"BRL"}"#;
    assert_eq!(serde_json::from_str::<Alert>(old).unwrap().low_price, None);
}

// ---- Item 94: check right after a seasonal sale starts ----

const START: i64 = 1_800_000_000;
const TARGET: i64 = START + SALE_CHECK_DELAY;
fn good(at: i64) -> CheckSummary {
    CheckSummary {
        at,
        checked: 10,
        price_at: Some(at),
        ..Default::default()
    }
}

#[test]
fn before_the_start_the_check_is_scheduled_for_start_plus_delay() {
    let last = good(START - 3600);
    let base = next_due(Some(&last), 6);
    assert!(base > TARGET);
    assert_eq!(
        next_due_with_sales(Some(&last), 6, &[START], START - 600),
        TARGET
    );
}

#[test]
fn inside_the_window_a_check_before_the_target_still_wants_it() {
    let last = good(START + 60);
    assert_eq!(
        next_due_with_sales(Some(&last), 6, &[START], START + 120),
        TARGET
    );
    // A past target is due right now (the app was closed at the start).
    let late = good(START - 3600);
    assert_eq!(
        next_due_with_sales(Some(&late), 6, &[START], START + 7200),
        TARGET
    );
}

#[test]
fn already_checked_after_the_target_uses_the_normal_rule() {
    let last = good(TARGET + 5);
    assert_eq!(
        next_due_with_sales(Some(&last), 6, &[START], TARGET + 10),
        next_due(Some(&last), 6)
    );
}

#[test]
fn a_failed_extra_check_waits_the_normal_retry_not_a_loop() {
    let failed = CheckSummary {
        at: TARGET + 5,
        error: Some(AppError::coded(Code::Network, None, "x").info()),
        ..Default::default()
    };
    assert_eq!(
        next_due_with_sales(Some(&failed), 6, &[START], TARGET + 10),
        TARGET + 5 + RETRY_AFTER_FAILURE
    );
}

#[test]
fn a_steam_pause_is_never_moved_up() {
    let paused = CheckSummary {
        at: START - 10,
        error: Some(
            AppError::SteamRateLimited {
                until: START + 3000,
            }
            .info(),
        ),
        ..Default::default()
    };
    assert_eq!(
        next_due_with_sales(Some(&paused), 6, &[START], START),
        next_due(Some(&paused), 6)
    );
}

#[test]
fn a_sale_started_over_a_day_ago_adds_nothing() {
    let last = good(START - 100);
    let now = START + 24 * 3600 + 1;
    assert_eq!(
        next_due_with_sales(Some(&last), 6, &[START], now),
        next_due(Some(&last), 6)
    );
}

#[test]
fn several_sales_use_the_earliest_pending_target() {
    let last = good(START - 100);
    let later = START + 100 * 24 * 3600;
    assert_eq!(
        next_due_with_sales(Some(&last), 6, &[later, START], START),
        TARGET
    );
    // The first one is done, so the second one (still ahead) is the target.
    let done = good(TARGET + 1);
    assert_eq!(
        next_due_with_sales(Some(&done), 6, &[START, TARGET + 100], TARGET + 2),
        next_due(Some(&done), 6).min(TARGET + 100 + SALE_CHECK_DELAY)
    );
}

#[test]
fn no_sales_or_no_previous_check_keep_the_normal_rule() {
    let last = good(START);
    assert_eq!(
        next_due_with_sales(Some(&last), 6, &[], START),
        next_due(Some(&last), 6)
    );
    assert_eq!(next_due_with_sales(None, 6, &[START], START), 0);
}

#[test]
fn fresh_prices_when_the_last_good_ones_predate_the_start_plus_delay() {
    let old = good(START - 600);
    assert!(sale_needs_fresh(Some(&old), &[START], TARGET));
    // A retry after a failure: price_at did not move, so it stays fresh.
    let failed = CheckSummary {
        at: TARGET,
        price_at: Some(START - 600),
        error: Some(AppError::coded(Code::Network, None, "x").info()),
        ..Default::default()
    };
    assert!(sale_needs_fresh(Some(&failed), &[START], TARGET + 1800));
    assert!(sale_needs_fresh(None, &[START], TARGET));
    // Prices fetched after the target are fine, and so is no sale, a future one, or an old one.
    assert!(!sale_needs_fresh(Some(&good(TARGET)), &[START], TARGET + 5));
    assert!(!sale_needs_fresh(Some(&old), &[], TARGET));
    assert!(!sale_needs_fresh(Some(&old), &[START], START - 1));
    assert!(!sale_needs_fresh(Some(&old), &[START], START + 24 * 3600));
}

#[test]
fn sale_starts_from_the_front_are_validated() {
    assert_eq!(
        sanitize_sale_starts(vec![START + 5, START, START]).unwrap(),
        vec![START, START + 5]
    );
    assert!(sanitize_sale_starts(vec![]).unwrap().is_empty());
    assert!(sanitize_sale_starts(vec![0]).is_err());
    assert!(sanitize_sale_starts(vec![-1]).is_err());
    assert!(sanitize_sale_starts(vec![5_000_000_000]).is_err());
    let many: Vec<i64> = (0..=MAX_SALE_STARTS as i64).map(|i| START + i).collect();
    assert!(sanitize_sale_starts(many).is_err());
    let state = WatchState::default();
    state.set_sale_starts(vec![START]);
    assert_eq!(state.sale_starts(), vec![START]);
}

#[test]
fn an_old_summary_loads_without_the_wishlist_count() {
    let old = r#"{"at":5,"checked":1,"failed":0,"alerts":[],"error":null,"onSale":3,"atLow":1}"#;
    let s: CheckSummary = serde_json::from_str(old).unwrap();
    assert_eq!(s.wishlist_on_sale, None);
    assert_eq!(s.on_sale, Some(3));
    let json = serde_json::to_string(&CheckSummary {
        wishlist_on_sale: Some(2),
        ..Default::default()
    })
    .unwrap();
    assert!(json.contains("\"wishlistOnSale\":2"));
}

fn offer(shop_id: u32, amount: i64, currency: &str, drm: &[&str]) -> Deal {
    let money = |amount: i64| Money {
        amount,
        currency: currency.into(),
    };
    Deal {
        shop_id,
        shop: format!("Shop {shop_id}"),
        price: money(amount),
        regular: money(amount),
        cut: 0,
        voucher: None,
        store_low: None,
        url: String::new(),
        drm: drm.iter().map(|s| s.to_string()).collect(),
    }
}

#[test]
fn a_price_only_other_launchers_take_is_recognised() {
    let only = |o: &[Deal]| only_other_launchers(o, 3000, "BRL");
    // What the source says, including DRM free (it does not reach the game on Steam either).
    assert!(only(&[offer(900, 3000, "BRL", &["Epic"])]));
    assert!(only(&[offer(900, 3000, "BRL", &["Drm Free"])]));
    // No `drm`: the first-party stores are known by their id, others are not.
    for shop in [16, 48, 52, 62, 35] {
        assert!(only(&[offer(shop, 3000, "BRL", &[])]), "shop {shop}");
    }
    assert!(!only(&[offer(900, 3000, "BRL", &[])]));
    // A Steam key, an unknown one or Steam itself at that price keeps the alert.
    let epic = offer(16, 3000, "BRL", &["Epic"]);
    for other in [
        offer(900, 3000, "BRL", &["Ubisoft Store", "steam"]),
        offer(900, 3000, "BRL", &[]),
        offer(61, 3000, "BRL", &[]),
    ] {
        assert!(!only(&[epic.clone(), other]));
    }
    // A drm that names Steam wins over the shop.
    assert!(!only(&[offer(62, 3000, "BRL", &["Steam"])]));
    // Only offers at exactly that price and currency speak.
    assert!(!only(&[offer(16, 2999, "BRL", &["Epic"])]));
    assert!(!only(&[offer(16, 3000, "USD", &["Epic"])]));
    assert!(!only(&[]));
    assert!(only(&[epic, offer(900, 3500, "BRL", &["Steam"])]));
}

#[test]
fn another_launchers_price_counts_as_no_saving_and_a_later_steam_key_alerts() {
    let steam = price(0, 5000);
    let epic = [offer(16, 3000, "BRL", &["Epic"])];
    let judge = |prev: Option<u32>, retail: i64, offers: &[Deal], extra: f64| {
        let seen = gg_for_steam(&gg("BRL", Some(retail)), steam.final_, offers);
        judge_cheaper(prev, &steam, Some(&seen), 20, extra)
    };
    // Never judged, above or below the threshold before: all stored as "not cheaper".
    for prev in [None, Some(0), Some(50)] {
        assert_eq!(judge(prev, 3000, &epic, 0.0), (None, Some(0)));
        assert_eq!(judge(prev, 3000, &epic, 5.0), (None, Some(0)));
    }
    // A Steam key shows up: it alerts, though the price is the same.
    let key = [offer(900, 3000, "BRL", &["Steam"])];
    assert_eq!(judge(Some(0), 3000, &key, 0.0), (Some(40), Some(40)));
    // No stored answer (or none at this price): as before.
    assert_eq!(judge(Some(0), 3000, &[], 0.0), (Some(40), Some(40)));
    assert_eq!(judge(Some(0), 2500, &epic, 0.0), (Some(50), Some(50)));
}

/// One DLC through several checks, Steam at 50.00 and the limit at 20 %: the alert and what is kept.
struct HeldDlc {
    state: Option<u32>,
    held: Option<u32>,
}

impl HeldDlc {
    fn check(&mut self, retail: Option<i64>, offers: &[Deal]) -> Option<u32> {
        let g = gg("BRL", retail);
        let (alert, state) = judge_dlc_cheaper(
            self.state,
            &mut self.held,
            &price(0, 5000),
            Some(&g),
            offers,
            20,
            0.0,
        );
        self.state = state;
        alert
    }
}

#[test]
fn a_held_back_dlc_does_not_alert_when_the_proof_is_lost() {
    let epic = [offer(16, 3000, "BRL", &["Epic"])];
    let start = || {
        let mut d = HeldDlc {
            state: Some(0),
            held: None,
        };
        assert_eq!(d.check(Some(3000), &epic), None);
        assert_eq!((d.state, d.held), (Some(0), Some(40)));
        d
    };
    // The stored answer is gone (another source, turned off, cleaned): as before item 119.
    let mut d = start();
    assert_eq!(d.check(Some(3000), &[]), None);
    assert_eq!((d.state, d.held), (Some(40), None));
    // The store moved its price a little and the saved offer is still the old one.
    let mut d = start();
    assert_eq!(d.check(Some(2950), &epic), None);
    assert_eq!(d.state, Some(40));
    // A real growth still alerts.
    let mut d = start();
    assert_eq!(d.check(Some(2500), &[]), Some(50));
    // No GG.deals price this time: what was held back waits for the next answer.
    let mut d = start();
    assert_eq!(d.check(None, &[]), None);
    assert_eq!((d.state, d.held), (Some(0), Some(40)));
    assert_eq!(d.check(Some(3000), &[]), None);
}

#[test]
fn a_held_back_dlc_alerts_for_a_usable_store_at_the_same_price() {
    let epic = [offer(16, 3000, "BRL", &["Epic"])];
    for usable in [
        offer(900, 3000, "BRL", &["Steam"]),
        offer(900, 3000, "BRL", &[]),
    ] {
        let mut d = HeldDlc {
            state: Some(0),
            held: None,
        };
        d.check(Some(3000), &epic);
        assert_eq!(d.check(Some(3000), &[usable]), Some(40));
        assert_eq!((d.state, d.held), (Some(40), None));
    }
    // Never judged and never held back: only a baseline, as for any item.
    let mut d = HeldDlc {
        state: None,
        held: None,
    };
    assert_eq!(d.check(Some(3000), &[]), None);
    assert_eq!(d.state, Some(40));
}

#[test]
fn the_held_back_percents_are_read_from_the_setting() {
    let db = Db::open_in_memory().unwrap();
    assert!(load_held(&db).is_empty());
    let held: HashMap<u32, u32> = [(7, 40)].into();
    db.set_setting(CHEAPER_HELD_SETTING, &serde_json::to_string(&held).unwrap())
        .unwrap();
    assert_eq!(load_held(&db), held);
    db.set_setting(CHEAPER_HELD_SETTING, "[broken").unwrap();
    assert!(load_held(&db).is_empty());
}

#[test]
fn a_mark_made_during_the_check_drops_its_alerts_but_not_a_bundle() {
    let a = |appid: u32, kind| Alert {
        appid,
        name: format!("Item {appid}"),
        kind,
        discount: 50,
        price: 1990,
        currency: "BRL".into(),
        steam_price: None,
        url: None,
        bundle_name: None,
        low_price: None,
        bundle_items: None,
        outside_at: None,
    };
    let mut alerts = vec![
        a(1, AlertKind::Low),
        a(2, AlertKind::Sale),
        a(2, AlertKind::Cheaper),
        a(2, AlertKind::Bundle),
    ];
    drop_marked_alerts(&mut alerts, &[2].into());
    let left: Vec<_> = alerts.iter().map(|x| (x.appid, x.kind)).collect();
    assert_eq!(left, vec![(1, AlertKind::Low), (2, AlertKind::Bundle)]);
}

#[test]
fn stored_offers_follow_the_source_the_app_uses() {
    let db = Db::open_in_memory().unwrap();
    let key = Some("k".to_string());
    assert!(stored_offers(&db, 7, "br", &None).is_empty());
    let aug = r#"{"best":{"shopId":16,"shop":"Epic Game Store","final":3000,"regular":6000,
        "currency":"BRL","cut":50,"voucher":null,"url":"","expiry":null,"drm":["Epic"]},
        "low":null,"infoUrl":""}"#;
    db.cache_put("aug:7:BR", aug).unwrap();
    let itad = ItadPrices {
        deals: vec![offer(48, 2000, "BRL", &[])],
        ..Default::default()
    };
    db.cache_put("itad:id:7", "gid-7").unwrap();
    db.cache_put("itad:p:gid-7:BR", &serde_json::to_string(&itad).unwrap())
        .unwrap();
    // Augmented Steam only when turned on; with an ITAD key its cache is the one read.
    assert!(stored_offers(&db, 7, "br", &None).is_empty());
    assert_eq!(stored_offers(&db, 7, "br", &key), itad.deals);
    db.set_setting(crate::sources::augmented::SETTING, "1")
        .unwrap();
    let got = stored_offers(&db, 7, "br", &None);
    assert_eq!(
        got.iter()
            .map(|d| (d.shop_id, d.price.amount))
            .collect::<Vec<_>>(),
        vec![(16, 3000)]
    );
    assert_eq!(stored_offers(&db, 7, "br", &key), itad.deals);
    // Another country, a "no data" marker or an unknown id: nothing stored.
    assert!(stored_offers(&db, 7, "us", &None).is_empty());
    db.cache_put("aug:8:BR", "null").unwrap();
    db.cache_put("itad:id:8", "null").unwrap();
    assert!(stored_offers(&db, 8, "br", &None).is_empty());
    assert!(stored_offers(&db, 8, "br", &key).is_empty());
}

#[test]
fn marked_items_are_not_judged() {
    let all = [soon(1, false), soon(2, false), soon(3, false)];
    let failed: HashSet<u32> = [3].into_iter().collect();
    let owned: HashSet<u32> = [2].into_iter().collect();
    let judged = judged_items(all.iter(), &failed, &owned);
    assert_eq!(judged.iter().map(|d| d.appid).collect::<Vec<_>>(), vec![1]);
    // So a release it waited for raises nothing and its state is not rewritten.
    let prev: HashMap<u32, bool> = [(1, true), (2, true)].into_iter().collect();
    let (alerts, states) = release_step(&judged, &prev, &HashSet::new());
    assert_eq!(alerts.iter().map(|a| a.appid).collect::<Vec<_>>(), vec![1]);
    assert_eq!(states, vec![(1, false)]);
}

#[test]
fn bundle_alerts_read_the_scan_without_the_marked_items() {
    let db = Db::open_in_memory().unwrap();
    assert!(bundle_scan(&db, 100).unwrap().is_none());
    let scan = ScanResult {
        items: [11, 12, 13]
            .iter()
            .map(|&id| crate::scan::MissingDlc {
                game_appid: 10,
                game_name: "Game".into(),
                dlc: dlc(id, 1000, false),
                covered_by: vec![],
                includes: vec![],
            })
            .collect(),
        bundles: vec![game_bundle(&[11, 12, 13], 2000, 20, false, 0)],
        scanned_at: 100,
        ..Default::default()
    };
    let saved = serde_json::to_string(&scan).unwrap();
    db.cache_put(crate::scan::LAST_SCAN_KEY, &saved).unwrap();
    crate::owned_marks::set(
        &db,
        crate::owned_marks::OwnedMark {
            appid: 12,
            name: "Item".into(),
            game: None,
        },
        true,
    )
    .unwrap();
    let got = bundle_scan(&db, 100).unwrap().unwrap();
    assert_eq!(got.items.len(), 2);
    assert_eq!(got.bundles[0].missing, vec![11, 13]);
    // Still sold with the marked one, so the saving cannot be promised.
    assert!(
        bundle_cost(
            &got.bundles[0],
            &bundle_price_map(&got.items, &HashMap::new())
        )
        .is_some_and(|c| c.incomplete)
    );
    // The saved copy stays whole.
    let (kept, _) = db
        .cache_get_aged(crate::scan::LAST_SCAN_KEY)
        .unwrap()
        .unwrap();
    assert_eq!(kept, saved);
    // An old scan is still not trusted.
    assert!(
        bundle_scan(&db, 101 + BUNDLE_SCAN_MAX_AGE)
            .unwrap()
            .is_none()
    );
}
