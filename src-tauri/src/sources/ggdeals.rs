//! GG.deals Prices API: lowest current and historical price, split into official stores ("retail")
//! and key resellers ("keyshops"), per Steam app id. Free key (personal use); every screen showing
//! this data must credit GG.deals with a link. Docs: https://gg.deals/api/prices/
use crate::{
    db::Db,
    error::{AppError, AppResult, Code, Source, http_status_error},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::time::Duration;
use tokio::{sync::Mutex, time::Instant};

/// Max ids per call (the documented example takes a comma-separated list; 100 is the limit used
/// by existing clients).
pub const BATCH: usize = 100;
/// Each id counts as one request against the quota (about 100 per minute): pace by ids.
const PER_ID: Duration = Duration::from_millis(600);
/// Prices change during the day; six hours keeps repeated views free.
pub const PRICE_TTL: i64 = 6 * 3600;
const NOT_FOUND: &str = "null";
/// A long-listed game used only to check that a key works.
const TEST_APPID: u32 = 220;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GgPrices {
    pub title: String,
    /// GG.deals page for the item (kept as returned: it may carry their referral tags).
    pub url: String,
    pub currency: String,
    /// All amounts in cents of `currency`; None = no offer known.
    pub current_retail: Option<i64>,
    pub current_keyshops: Option<i64>,
    pub historical_retail: Option<i64>,
    pub historical_keyshops: Option<i64>,
}

/// Lowest official-store price ever, in cents of `currency`.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HistoryLow {
    pub amount: i64,
    pub currency: String,
}

/// Historical lows already cached for `region` (from Compare or the price check), with no network
/// call. Any age is fine: a historical low only moves down, and the lists use it as a hint.
pub fn cached_lows(db: &Db, region: &str) -> AppResult<HashMap<u32, HistoryLow>> {
    Ok(cached_known(db, region)?.0)
}

/// Like `cached_lows`, plus every id with a stored answer (even "GG.deals has no page" or no
/// historical low): those were consulted, so the app knows there is nothing to know about them.
pub fn cached_known(db: &Db, region: &str) -> AppResult<(HashMap<u32, HistoryLow>, HashSet<u32>)> {
    let suffix = format!(":{region}");
    let mut lows = HashMap::new();
    let mut seen = HashSet::new();
    for (k, v) in db.cache_scan("gg:")? {
        let Some(id) = k
            .strip_prefix("gg:")
            .and_then(|r| r.strip_suffix(&suffix))
            .and_then(|r| r.parse::<u32>().ok())
        else {
            continue;
        };
        seen.insert(id);
        if let Ok(p) = serde_json::from_str::<GgPrices>(&v)
            && let Some(amount) = p.historical_retail
        {
            lows.insert(
                id,
                HistoryLow {
                    amount,
                    currency: p.currency,
                },
            );
        }
    }
    Ok((lows, seen))
}

/// "9.99" / "12" / 9.99 -> cents. Strings are parsed digit by digit (no float rounding).
fn cents(v: &Value) -> Option<i64> {
    let s = match v {
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        _ => return None,
    };
    let (int, frac) = s.split_once('.').unwrap_or((&s, ""));
    if int.is_empty() || !int.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    if !frac.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let mut f: String = frac.chars().take(2).collect();
    while f.len() < 2 {
        f.push('0');
    }
    int.parse::<i64>()
        .ok()?
        .checked_mul(100)?
        .checked_add(f.parse::<i64>().ok()?)
}

/// Only https links are kept (they end up in the system browser); anything else becomes "".
pub fn https_only(v: &Value) -> String {
    v.as_str()
        .filter(|u| u.starts_with("https://"))
        .unwrap_or_default()
        .to_string()
}

fn valid_currency(c: &str) -> bool {
    c.len() == 3 && c.chars().all(|ch| ch.is_ascii_uppercase())
}

/// `{"success":true,"data":{"<appid>":{title,url,prices:{...}} | null}}`. A null or missing entry
/// means GG.deals has no page for that id. `success:false` is an error with its message.
pub fn parse_prices(json: &str) -> AppResult<HashMap<u32, Option<GgPrices>>> {
    let v: Value = serde_json::from_str(json)?;
    if v["success"].as_bool() == Some(false) {
        let msg = v["data"]["message"]
            .as_str()
            .or_else(|| v["message"].as_str())
            .unwrap_or("request refused");
        return Err(AppError::coded(Code::Refused, Some(Source::GgDeals), msg));
    }
    let data = v["data"]
        .as_object()
        .ok_or_else(|| AppError::coded(Code::BadResponse, Some(Source::GgDeals), "no data"))?;
    Ok(data
        .iter()
        .filter_map(|(k, e)| {
            let id: u32 = k.parse().ok()?;
            let p = &e["prices"];
            let currency = p["currency"].as_str().unwrap_or_default();
            // Amounts without a valid currency can't be shown: treat as "no data".
            let entry = (!e.is_null() && valid_currency(currency)).then(|| GgPrices {
                title: e["title"].as_str().unwrap_or_default().to_string(),
                url: https_only(&e["url"]),
                currency: currency.to_string(),
                current_retail: cents(&p["currentRetail"]),
                current_keyshops: cents(&p["currentKeyshops"]),
                historical_retail: cents(&p["historicalRetail"]),
                historical_keyshops: cents(&p["historicalKeyshops"]),
            });
            Some((id, entry))
        })
        .collect())
}

/// The cached answer for `key`, or None when `fresh` asks to ignore the cache.
pub(crate) fn cache_lookup(db: &Db, key: &str, fresh: bool) -> AppResult<Option<String>> {
    if fresh {
        return Ok(None);
    }
    db.cache_get(key, PRICE_TTL)
}

/// When (Unix seconds) the cached GG.deals answer for `id` in `region` was fetched.
pub fn fetched_at(db: &Db, id: u32, region: &str) -> AppResult<Option<i64>> {
    db.cache_stored_at(&format!("gg:{id}:{region}"))
}

pub struct GgDeals {
    http: reqwest::Client,
    next: Mutex<Instant>,
}

impl GgDeals {
    pub fn new() -> Self {
        Self {
            http: reqwest::Client::builder()
                .user_agent("DealScout")
                .timeout(Duration::from_secs(20))
                .build()
                .expect("http client"),
            next: Mutex::new(Instant::now()),
        }
    }

    /// Waits until the quota allows `ids` more ids, then books them.
    async fn pace(&self, ids: usize) {
        let mut next = self.next.lock().await;
        let now = Instant::now();
        if *next > now {
            tokio::time::sleep_until(*next).await;
        }
        *next = Instant::now() + PER_ID * ids as u32;
    }

    /// Prices for Steam app ids in `region` (GG.deals region code, e.g. "br"), cached
    /// `PRICE_TTL`, or always fetched when `fresh`. Ids GG.deals does not know map to None.
    pub async fn prices(
        &self,
        db: &Db,
        key: &str,
        ids: &[u32],
        region: &str,
        fresh: bool,
    ) -> AppResult<HashMap<u32, Option<GgPrices>>> {
        let mut unique = ids.to_vec();
        unique.sort_unstable();
        unique.dedup();
        let ck = |id: u32| format!("gg:{id}:{region}");
        let mut out = HashMap::new();
        let mut todo = Vec::new();
        for id in unique {
            match cache_lookup(db, &ck(id), fresh)? {
                Some(c) if c == NOT_FOUND => {
                    out.insert(id, None);
                }
                Some(c) => match serde_json::from_str(&c) {
                    Ok(p) => {
                        out.insert(id, Some(p));
                    }
                    Err(_) => todo.push(id),
                },
                None => todo.push(id),
            }
        }
        for chunk in todo.chunks(BATCH) {
            let found = self.fetch(key, chunk, region).await?;
            for &id in chunk {
                match found.get(&id) {
                    Some(Some(p)) => {
                        db.cache_put(&ck(id), &serde_json::to_string(p)?)?;
                        out.insert(id, Some(p.clone()));
                    }
                    // Explicit null: GG.deals has no page for it.
                    Some(None) => {
                        db.cache_put(&ck(id), NOT_FOUND)?;
                        out.insert(id, None);
                    }
                    // Absent from the answer: unknown, so not cached.
                    None => {
                        out.insert(id, None);
                    }
                }
            }
        }
        Ok(out)
    }

    /// Checks a key with one real request (no cache), for Settings.
    pub async fn test_key(&self, key: &str, region: &str) -> AppResult<()> {
        self.fetch(key, &[TEST_APPID], region).await.map(|_| ())
    }

    /// One paced request; errors say what went wrong without the key.
    async fn fetch(
        &self,
        key: &str,
        chunk: &[u32],
        region: &str,
    ) -> AppResult<HashMap<u32, Option<GgPrices>>> {
        {
            self.pace(chunk.len()).await;
            let ids = chunk
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(",");
            let r = self
                .http
                .get("https://api.gg.deals/v1/prices/by-steam-app-id/")
                .query(&[("ids", ids.as_str()), ("key", key), ("region", region)])
                .send()
                .await
                .map_err(|e| AppError::from(e).with_source(Source::GgDeals))?;
            let status = r.status();
            let body = r
                .text()
                .await
                .map_err(|e| AppError::from(e).with_source(Source::GgDeals))?;
            match status.as_u16() {
                429 => {
                    log::warn!("rate limit (HTTP 429) from GG.deals");
                    return Err(AppError::coded(
                        Code::RateLimited,
                        Some(Source::GgDeals),
                        "",
                    ));
                }
                401 | 403 if serde_json::from_str::<Value>(&body).is_err() => {
                    return Err(AppError::coded(
                        Code::Unauthorized,
                        Some(Source::GgDeals),
                        "",
                    ));
                }
                _ => {}
            }
            // Error bodies carry a message (bad key, unknown region): parse_prices reports it.
            let found = parse_prices(&body).map_err(|e| {
                // A refusal carries the service's own reason; anything else is just the status.
                let refused = matches!(
                    e,
                    AppError::Coded {
                        code: Code::Refused,
                        ..
                    }
                );
                if status.is_success() || refused {
                    e
                } else {
                    http_status_error(status.as_u16(), Source::GgDeals)
                }
            })?;
            if !status.is_success() {
                return Err(http_status_error(status.as_u16(), Source::GgDeals));
            }
            Ok(found)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fx(name: &str) -> String {
        std::fs::read_to_string(format!(
            "{}/tests/fixtures/{name}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap()
    }

    #[test]
    fn parses_prices_nulls_and_missing() {
        let m = parse_prices(&fx("ggdeals_prices.json")).unwrap();
        let g = m[&220].as_ref().unwrap();
        assert_eq!(g.currency, "BRL");
        assert_eq!(g.current_retail, Some(999));
        assert_eq!(g.current_keyshops, Some(649));
        assert_eq!(g.historical_retail, Some(199));
        assert_eq!(g.historical_keyshops, Some(89));
        let d = m[&221].as_ref().unwrap();
        assert_eq!(d.current_retail, Some(1200));
        assert_eq!(d.historical_retail, Some(450));
        assert_eq!(d.current_keyshops, None);
        assert_eq!(m[&999999999], None);
    }

    #[test]
    fn failure_reports_the_message() {
        let e =
            parse_prices(r#"{"success":false,"data":{"message":"Invalid API key"}}"#).unwrap_err();
        assert!(e.to_string().contains("Invalid API key"));
    }

    #[test]
    fn bad_currency_or_link_is_dropped() {
        let j = r#"{"success":true,"data":{
          "1":{"title":"a","url":"javascript:alert(1)","prices":{"currentRetail":"1","currency":""}},
          "2":{"title":"b","url":"http://gg.deals/x","prices":{"currentRetail":"1","currency":"BRL"}}}}"#;
        let m = parse_prices(j).unwrap();
        assert_eq!(m[&1], None);
        assert_eq!(m[&2].as_ref().unwrap().url, "");
    }

    #[test]
    fn cents_parsing() {
        assert_eq!(cents(&Value::String("0.5".into())), Some(50));
        assert_eq!(cents(&Value::String("19.999".into())), Some(1999));
        assert_eq!(cents(&serde_json::json!(3)), Some(300));
        assert_eq!(cents(&Value::String("1,99".into())), None);
        assert_eq!(cents(&Value::String("".into())), None);
        assert_eq!(cents(&Value::Null), None);
    }

    #[tokio::test]
    async fn cached_prices_need_no_network() {
        let db = Db::open_in_memory().unwrap();
        let p = parse_prices(&fx("ggdeals_prices.json")).unwrap()[&220]
            .clone()
            .unwrap();
        db.cache_put("gg:220:br", &serde_json::to_string(&p).unwrap())
            .unwrap();
        db.cache_put("gg:5:br", NOT_FOUND).unwrap();
        assert!(fetched_at(&db, 220, "br").unwrap().is_some());
        assert_eq!(fetched_at(&db, 221, "br").unwrap(), None);
        // `fresh` ignores the cache, so the network path would be taken.
        assert!(cache_lookup(&db, "gg:220:br", false).unwrap().is_some());
        assert_eq!(cache_lookup(&db, "gg:220:br", true).unwrap(), None);
        let out = GgDeals::new()
            .prices(&db, "unused", &[220, 5, 220], "br", false)
            .await
            .unwrap();
        assert_eq!(out[&220], Some(p.clone()));
        assert_eq!(out[&5], None);
        // Other regions, unknown ids and "not found" entries are left out of the lows.
        db.cache_put("gg:221:us", &serde_json::to_string(&p).unwrap())
            .unwrap();
        let lows = cached_lows(&db, "br").unwrap();
        assert_eq!(lows.len(), 1);
        assert_eq!(
            lows[&220],
            HistoryLow {
                amount: p.historical_retail.unwrap(),
                currency: p.currency.clone()
            }
        );
        // "Consulted" ids include the not-found one, but not other regions.
        let (lows2, seen) = cached_known(&db, "br").unwrap();
        assert_eq!(lows2, lows);
        assert_eq!(seen, HashSet::from([220, 5]));
    }
}
