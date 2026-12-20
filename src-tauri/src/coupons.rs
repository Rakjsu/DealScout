//! Coupons the user types in (no public API lists them reliably). Applying them to a price is
//! done in the UI (src/lib/coupons.ts); this module only stores and validates them.
use crate::{
    db::Db,
    error::{AppError, AppResult},
};
use rusqlite::params;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Coupon {
    /// None when creating.
    pub id: Option<i64>,
    /// Store name as shown in the Compare panel ("Steam", "GOG", "Nuuvem"…), matched ignoring case.
    pub store: String,
    /// "percent" (value 1..=100) or "fixed" (value in cents of `currency`).
    pub kind: String,
    pub value: i64,
    /// Required for fixed coupons and for a minimum purchase.
    pub currency: Option<String>,
    /// Cents of `currency`.
    pub min_purchase: Option<i64>,
    /// Last valid day, YYYY-MM-DD.
    pub expires: Option<String>,
    pub code: String,
    pub note: String,
}

fn is_currency(c: &str) -> bool {
    c.len() == 3 && c.chars().all(|ch| ch.is_ascii_uppercase())
}

fn is_date(d: &str) -> bool {
    let b = d.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let num = |r: std::ops::Range<usize>| d[r].parse::<u32>().ok();
    match (num(0..4), num(5..7), num(8..10)) {
        (Some(y), Some(m), Some(day)) => {
            y >= 2000 && (1..=12).contains(&m) && (1..=31).contains(&day)
        }
        _ => false,
    }
}

/// Trims text fields and rejects anything the UI could not apply safely.
pub fn validate(mut c: Coupon) -> AppResult<Coupon> {
    c.store = c.store.trim().to_string();
    c.code = c.code.trim().to_string();
    c.note = c.note.trim().to_string();
    c.currency = c
        .currency
        .map(|x| x.trim().to_uppercase())
        .filter(|x| !x.is_empty());
    c.expires = c
        .expires
        .map(|x| x.trim().to_string())
        .filter(|x| !x.is_empty());
    let ok = !c.store.is_empty()
        && c.store.chars().count() <= 60
        && c.code.chars().count() <= 60
        && c.note.chars().count() <= 200
        && match c.kind.as_str() {
            "percent" => (1..=100).contains(&c.value),
            "fixed" => c.value > 0 && c.currency.is_some(),
            _ => false,
        }
        && c.currency.as_deref().is_none_or(is_currency)
        && c.min_purchase.is_none_or(|m| m >= 0)
        && (c.min_purchase.is_none() || c.currency.is_some())
        && c.expires.as_deref().is_none_or(is_date);
    if ok {
        Ok(c)
    } else {
        Err(AppError::InvalidInput)
    }
}

pub fn list(db: &Db) -> AppResult<Vec<Coupon>> {
    let conn = db.conn.lock().unwrap();
    let mut st = conn.prepare(
        "SELECT id, store, kind, value, currency, min_purchase, expires, code, note
         FROM coupons ORDER BY store COLLATE NOCASE, id",
    )?;
    let rows = st
        .query_map([], |r| {
            Ok(Coupon {
                id: r.get(0)?,
                store: r.get(1)?,
                kind: r.get(2)?,
                value: r.get(3)?,
                currency: r.get(4)?,
                min_purchase: r.get(5)?,
                expires: r.get(6)?,
                code: r.get(7)?,
                note: r.get(8)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// Inserts (no id) or updates (id) a coupon; returns its id.
pub fn save(db: &Db, c: Coupon) -> AppResult<i64> {
    let c = validate(c)?;
    let conn = db.conn.lock().unwrap();
    match c.id {
        Some(id) => {
            let n = conn.execute(
                "UPDATE coupons SET store=?2, kind=?3, value=?4, currency=?5, min_purchase=?6,
                 expires=?7, code=?8, note=?9 WHERE id=?1",
                params![
                    id,
                    c.store,
                    c.kind,
                    c.value,
                    c.currency,
                    c.min_purchase,
                    c.expires,
                    c.code,
                    c.note
                ],
            )?;
            if n == 0 {
                return Err(AppError::InvalidInput);
            }
            Ok(id)
        }
        None => {
            conn.execute(
                "INSERT INTO coupons(store, kind, value, currency, min_purchase, expires, code, note)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
                params![c.store, c.kind, c.value, c.currency, c.min_purchase, c.expires, c.code, c.note],
            )?;
            Ok(conn.last_insert_rowid())
        }
    }
}

pub fn delete(db: &Db, id: i64) -> AppResult<()> {
    db.conn
        .lock()
        .unwrap()
        .execute("DELETE FROM coupons WHERE id = ?1", [id])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pct(v: i64) -> Coupon {
        Coupon {
            id: None,
            store: " GOG ".into(),
            kind: "percent".into(),
            value: v,
            currency: None,
            min_purchase: None,
            expires: Some("2027-01-31".into()),
            code: " SAVE10 ".into(),
            note: String::new(),
        }
    }

    #[test]
    fn validation() {
        let c = validate(pct(10)).unwrap();
        assert_eq!((c.store.as_str(), c.code.as_str()), ("GOG", "SAVE10"));
        assert!(validate(pct(0)).is_err());
        assert!(validate(pct(101)).is_err());
        let mut f = pct(500);
        f.kind = "fixed".into();
        assert!(validate(f.clone()).is_err(), "fixed needs a currency");
        f.currency = Some("brl".into());
        assert_eq!(
            validate(f.clone()).unwrap().currency.as_deref(),
            Some("BRL")
        );
        f.currency = Some("REAIS".into());
        assert!(validate(f).is_err());
        let mut m = pct(10);
        m.min_purchase = Some(5000);
        assert!(validate(m.clone()).is_err(), "minimum needs a currency");
        m.currency = Some("BRL".into());
        assert!(validate(m).is_ok());
        let mut d = pct(10);
        d.expires = Some("31/01/2027".into());
        assert!(validate(d).is_err());
        let mut k = pct(10);
        k.kind = "bogo".into();
        assert!(validate(k).is_err());
        let mut s = pct(10);
        s.store = "  ".into();
        assert!(validate(s).is_err());
    }

    #[test]
    fn crud() {
        let db = Db::open_in_memory().unwrap();
        let id = save(&db, pct(10)).unwrap();
        let mut c = list(&db).unwrap().remove(0);
        assert_eq!((c.id, c.value), (Some(id), 10));
        c.value = 15;
        assert_eq!(save(&db, c).unwrap(), id);
        assert_eq!(list(&db).unwrap()[0].value, 15);
        let mut ghost = pct(5);
        ghost.id = Some(999);
        assert!(save(&db, ghost).is_err());
        delete(&db, id).unwrap();
        assert!(list(&db).unwrap().is_empty());
    }
}
