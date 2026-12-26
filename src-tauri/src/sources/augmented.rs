//! Augmented Steam (temporary, remove when the ITAD key exists — item 66).
//!
//! Stand-in for the IsThereAnyDeal source while the owner has no ITAD key (registration of new
//! apps is paused until early 2027). It asks the price endpoint behind the Augmented Steam browser
//! extension (`POST https://api.augmentedsteam.com/prices/v2`), which serves IsThereAnyDeal's own
//! data: the cheapest store now and the all-time low (price, store, date) per Steam app id.
//!
//! This is NOT an official public API and may stop working at any time, so it is opt-in
//! (setting `augmented_steam`, off by default), identifies itself honestly, keeps far below the
//! server's 200 requests/hour per IP, and every failure is non-fatal (the compare just shows no
//! data from it). The `itad.link` URLs are kept as returned and ITAD is credited in the UI.
//! To remove it: delete this file, the `item 66` hooks (grep for "item 66") and the setting.
use super::itad::{Deal, ItadPrices, Money, drm_names};
use crate::{
    db::Db,
    error::{AppError, AppResult, Code, Source, http_status_error},
    ratelimit::RateLimiter,
    sources::ggdeals::{HistoryLow, https_only},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, VecDeque},
    sync::Mutex,
    time::Duration,
};
use tokio::time::Instant;

const API: &str = "https://api.augmentedsteam.com/prices/v2";
/// The Settings toggle ("1" = on; anything else, or missing, = off).
pub const SETTING: &str = "augmented_steam";
/// Ids per request (the server documents no cap; stay small).
pub const BATCH: usize = 50;
/// The server allows 200 requests/hour per IP; this session never asks for more than this.
const MAX_PER_HOUR: usize = 60;
const HOUR: Duration = Duration::from_secs(3600);
/// Prices change during the day; six hours keeps repeated views free.
pub const PRICE_TTL: i64 = 6 * 3600;
/// An id the server could not resolve is asked again after this (shorter: it may be indexed soon).
const MISS_TTL: i64 = 2 * 3600;
const NONE: &str = "null";
/// Marks an `ItadPrices` as coming from here (the UI credits it differently).
pub const VIA: &str = "augmented";

/// Whether the owner turned this source on (it is also off while an ITAD key exists: see the hook
/// in `commands.rs`).
pub fn enabled(db: &Db) -> bool {
    db.get_setting(SETTING).ok().flatten().as_deref() == Some("1")
}

/// The cheapest store right now. Amounts are cents of `currency`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AugBest {
    pub shop_id: u32,
    pub shop: String,
    #[serde(rename = "final")]
    pub final_: i64,
    pub regular: i64,
    pub currency: String,
    pub cut: u32,
    pub voucher: Option<String>,
    /// ITAD redirect link, as returned (it carries their tags).
    pub url: String,
    /// When the offer ends (Unix seconds), if known.
    pub expiry: Option<i64>,
    /// Where the key activates (see `Deal::drm`); empty = unknown.
    #[serde(default)]
    pub drm: Vec<String>,
}

/// The lowest price ever in the country: price, store and when.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AugLow {
    pub shop: String,
    #[serde(rename = "final")]
    pub final_: i64,
    pub currency: String,
    /// Unix seconds.
    pub date: Option<i64>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AugItem {
    pub best: Option<AugBest>,
    pub low: Option<AugLow>,
    /// The game's page on IsThereAnyDeal.
    pub info_url: String,
}

impl AugItem {
    /// The same data in the shape of the IsThereAnyDeal source, so Compare needs no second path.
    pub fn to_itad(&self) -> ItadPrices {
        ItadPrices {
            deals: self
                .best
                .iter()
                .map(|b| Deal {
                    shop_id: b.shop_id,
                    shop: b.shop.clone(),
                    price: Money {
                        amount: b.final_,
                        currency: b.currency.clone(),
                    },
                    regular: Money {
                        amount: b.regular,
                        currency: b.currency.clone(),
                    },
                    cut: b.cut,
                    voucher: b.voucher.clone(),
                    store_low: None,
                    url: b.url.clone(),
                    drm: b.drm.clone(),
                })
                .collect(),
            history_low: self.low.as_ref().map(|l| Money {
                amount: l.final_,
                currency: l.currency.clone(),
            }),
            via: Some(VIA.into()),
            info_url: Some(self.info_url.clone()).filter(|u| !u.is_empty()),
            history_low_shop: self.low.as_ref().map(|l| l.shop.clone()),
            history_low_at: self.low.as_ref().and_then(|l| l.date),
        }
    }
}

fn valid_currency(c: &str) -> bool {
    c.len() == 3 && c.chars().all(|ch| ch.is_ascii_uppercase())
}

/// `{"amountInt": 1299, "currency": "BRL"}` -> (cents, currency).
fn money(v: &Value) -> Option<(i64, String)> {
    let cur = v["currency"].as_str().filter(|c| valid_currency(c))?;
    Some((
        v["amountInt"].as_i64().filter(|a| *a >= 0)?,
        cur.to_string(),
    ))
}

/// Days since 1970-01-01 of a proleptic Gregorian date.
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// "2024-06-27T19:30:27+02:00" (fraction and `Z` allowed) -> Unix seconds.
pub fn parse_iso(s: &str) -> Option<i64> {
    let num = |a: usize, z: usize| -> Option<i64> { s.get(a..z)?.parse().ok() };
    let sep = |i: usize, c: char| s[i..].starts_with(c);
    if !s.is_ascii()
        || s.len() < 20
        || !(sep(4, '-') && sep(7, '-') && sep(13, ':') && sep(16, ':'))
        || !(sep(10, 'T') || sep(10, ' '))
    {
        return None;
    }
    let (y, mo, d) = (num(0, 4)?, num(5, 7)?, num(8, 10)?);
    let (h, mi, sec) = (num(11, 13)?, num(14, 16)?, num(17, 19)?);
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || sec > 60 {
        return None;
    }
    let mut rest = &s[19..];
    if let Some(frac) = rest.strip_prefix('.') {
        rest = frac.trim_start_matches(|c: char| c.is_ascii_digit());
    }
    let offset = match rest.as_bytes() {
        b"Z" => 0,
        [sign @ (b'+' | b'-'), _, _, b':', _, _] => {
            let hh: i64 = rest[1..3].parse().ok()?;
            let mm: i64 = rest[4..6].parse().ok()?;
            let o = hh * 3600 + mm * 60;
            if *sign == b'+' { o } else { -o }
        }
        _ => return None,
    };
    Some(days_from_civil(y, mo, d) * 86_400 + h * 3600 + mi * 60 + sec - offset)
}

/// One `prices` entry. None when it holds nothing usable: no offer and no low, or only a free game
/// (price 0 with regular 0 is "free", not a deal).
fn parse_item(e: &Value) -> Option<AugItem> {
    let best = (!e["current"].is_null())
        .then(|| {
            let c = &e["current"];
            let (price, currency) = money(&c["price"])?;
            let regular = money(&c["regular"]).map_or(price, |r| r.0);
            if price == 0 && regular == 0 {
                return None;
            }
            Some(AugBest {
                shop_id: u32::try_from(c["shop"]["id"].as_u64()?).ok()?,
                shop: c["shop"]["name"].as_str()?.to_string(),
                final_: price,
                regular,
                currency,
                cut: u32::try_from(c["cut"].as_u64().unwrap_or(0)).unwrap_or(0),
                voucher: c["voucher"].as_str().map(str::to_string),
                url: https_only(&c["url"]),
                expiry: c["expiry"].as_str().and_then(parse_iso),
                drm: drm_names(&c["drm"]),
            })
        })
        .flatten();
    let low = (!e["lowest"].is_null())
        .then(|| {
            let l = &e["lowest"];
            let (price, currency) = money(&l["price"])?;
            let regular = money(&l["regular"]).map_or(price, |r| r.0);
            if price == 0 && regular == 0 {
                return None;
            }
            Some(AugLow {
                shop: l["shop"]["name"].as_str()?.to_string(),
                final_: price,
                currency,
                date: l["timestamp"].as_str().and_then(parse_iso),
            })
        })
        .flatten();
    if best.is_none() && low.is_none() {
        return None;
    }
    Some(AugItem {
        best,
        low,
        info_url: https_only(&e["urls"]["info"]),
    })
}

/// `{"prices": {"app/<id>": {...}} , "bundles": []}`. `prices` is an empty ARRAY when nothing
/// resolves; ids the server cannot map are simply absent (= no data, never zero, never an error).
pub fn parse_prices(json: &str) -> AppResult<HashMap<u32, AugItem>> {
    let v: Value = serde_json::from_str(json)?;
    match &v["prices"] {
        Value::Array(_) => Ok(HashMap::new()),
        Value::Object(o) => Ok(o
            .iter()
            .filter_map(|(k, e)| Some((k.strip_prefix("app/")?.parse().ok()?, parse_item(e)?)))
            .collect()),
        _ => Err(AppError::coded(
            Code::BadResponse,
            Some(Source::Augmented),
            "prices: missing",
        )),
    }
}

/// How long a 429 `Retry-After` (seconds) keeps this session quiet; a missing or odd value waits ten minutes.
pub fn retry_after(header: Option<&str>) -> Duration {
    header
        .and_then(|h| h.trim().parse::<u64>().ok())
        .map_or(Duration::from_secs(600), |s| {
            Duration::from_secs(s.clamp(1, 3600))
        })
}

/// This session's own request budget (in memory) and the pause a 429 asked for.
#[derive(Default)]
struct Budget {
    calls: VecDeque<Instant>,
    blocked_until: Option<Instant>,
}

impl Budget {
    /// Books one request, or says how long to wait (Err).
    fn reserve(&mut self, now: Instant) -> Result<(), Duration> {
        if let Some(until) = self.blocked_until {
            if until > now {
                return Err(until - now);
            }
            self.blocked_until = None;
        }
        while self
            .calls
            .front()
            .is_some_and(|t| now.duration_since(*t) >= HOUR)
        {
            self.calls.pop_front();
        }
        if self.calls.len() >= MAX_PER_HOUR {
            return Err(HOUR - now.duration_since(self.calls[0]));
        }
        self.calls.push_back(now);
        Ok(())
    }
}

/// What `Augmented::prices` found; `error` is why some ids may be missing (never fatal).
pub struct Answer {
    pub items: HashMap<u32, AugItem>,
    pub error: Option<AppError>,
}

pub struct Augmented {
    http: reqwest::Client,
    limit: RateLimiter,
    budget: Mutex<Budget>,
    api: String,
}

impl Default for Augmented {
    fn default() -> Self {
        Self::new()
    }
}

impl Augmented {
    pub fn new() -> Self {
        Self {
            http: reqwest::Client::builder()
                .user_agent(format!(
                    "DealScout/{} (+https://github.com/Rakjsu/DealScout)",
                    env!("CARGO_PKG_VERSION")
                ))
                .timeout(Duration::from_secs(20))
                .build()
                .expect("http client"),
            limit: RateLimiter::new(Duration::from_secs(1)),
            budget: Mutex::new(Budget::default()),
            api: API.to_string(),
        }
    }

    #[cfg(test)]
    fn with_api(api: String) -> Self {
        Self {
            limit: RateLimiter::new(Duration::ZERO),
            api,
            ..Self::new()
        }
    }

    fn reserve(&self) -> AppResult<()> {
        crate::guard::lock(&self.budget)
            .reserve(Instant::now())
            .map_err(|_| AppError::coded(Code::RateLimited, Some(Source::Augmented), ""))
    }

    /// One paced POST for up to `BATCH` ids. 429 pauses this source for the time it asked.
    async fn fetch(&self, ids: &[u32], country: &str) -> AppResult<HashMap<u32, AugItem>> {
        self.reserve()?;
        self.limit.wait().await;
        let body = json!({
            "country": country, "apps": ids, "subs": [], "bundles": [], "shops": [], "voucher": true,
        });
        let r = self
            .http
            .post(&self.api)
            .json(&body)
            .send()
            .await
            .map_err(|e| AppError::from_reqwest(e, false).with_source(Source::Augmented))?;
        let status = r.status();
        if status.as_u16() == 429 {
            let wait = retry_after(r.headers().get("retry-after").and_then(|h| h.to_str().ok()));
            log::warn!(
                "rate limit (HTTP 429) from Augmented Steam, paused for {} s",
                wait.as_secs()
            );
            crate::guard::lock(&self.budget).blocked_until = Some(Instant::now() + wait);
        }
        if !status.is_success() {
            return Err(http_status_error(status.as_u16(), Source::Augmented));
        }
        let text = r
            .text()
            .await
            .map_err(|e| AppError::from_reqwest(e, false).with_source(Source::Augmented))?;
        parse_prices(&text).map_err(|e| e.with_source(Source::Augmented))
    }

    /// Best store now and all-time low for Steam app ids in `country` (e.g. "br"). Cached
    /// `PRICE_TTL` (a "no data" marker `MISS_TTL`); `fresh` ignores the cache. Ids with no data are
    /// absent. A failure keeps what was found (and any older cached copy) and is reported in `error`.
    pub async fn prices(&self, db: &Db, appids: &[u32], country: &str, fresh: bool) -> Answer {
        let mut items = HashMap::new();
        let error = self
            .fill(db, &mut items, appids, &country.to_uppercase(), fresh)
            .await
            .err();
        Answer { items, error }
    }

    async fn fill(
        &self,
        db: &Db,
        items: &mut HashMap<u32, AugItem>,
        appids: &[u32],
        cc: &str,
        fresh: bool,
    ) -> AppResult<()> {
        let ck = |id: u32| format!("aug:{id}:{cc}");
        let mut unique = appids.to_vec();
        unique.sort_unstable();
        unique.dedup();
        let mut todo = Vec::new();
        for id in unique {
            match db.cache_get_aged(&ck(id))? {
                Some((v, age)) if !fresh && v == NONE && age <= MISS_TTL => {}
                Some((v, age)) if !fresh && v != NONE && age <= PRICE_TTL => {
                    match serde_json::from_str(&v) {
                        Ok(item) => {
                            items.insert(id, item);
                        }
                        Err(_) => todo.push(id),
                    }
                }
                _ => todo.push(id),
            }
        }
        for (n, chunk) in todo.chunks(BATCH).enumerate() {
            match self.fetch(chunk, cc).await {
                Ok(found) => {
                    for id in chunk {
                        match found.get(id) {
                            Some(item) => {
                                db.cache_put(&ck(*id), &serde_json::to_string(item)?)?;
                                items.insert(*id, item.clone());
                            }
                            None => db.cache_put(&ck(*id), NONE)?,
                        }
                    }
                }
                Err(e) => {
                    // An older copy beats nothing for what could not be fetched.
                    for id in &todo[n * BATCH..] {
                        if let Some((v, _)) = db.cache_get_aged(&ck(*id))?
                            && let Ok(item) = serde_json::from_str(&v)
                        {
                            items.insert(*id, item);
                        }
                    }
                    return Err(e);
                }
            }
        }
        Ok(())
    }
}

/// When (Unix seconds) the cached answer for a Steam app was fetched.
pub fn fetched_at(db: &Db, appid: u32, country: &str) -> AppResult<Option<i64>> {
    db.cache_stored_at(&format!("aug:{appid}:{}", country.to_uppercase()))
}

/// The saved answer for an app, however old, in IsThereAnyDeal's shape; None when nothing (or only
/// the "no data" marker) is stored. No network.
pub fn stored(db: &Db, appid: u32, country: &str) -> Option<ItadPrices> {
    let key = format!("aug:{appid}:{}", country.to_uppercase());
    let (raw, _) = db.cache_get_aged(&key).ok()??;
    Some(serde_json::from_str::<AugItem>(&raw).ok()?.to_itad())
}

/// All-time lows already cached for `country` (no network, any age: a historical low only moves down).
pub fn cached_lows(db: &Db, country: &str) -> AppResult<HashMap<u32, HistoryLow>> {
    Ok(cached_known(db, country)?.0)
}

/// Like `cached_lows`, plus every id with a stored answer (even one without a low): consulted.
pub fn cached_known(
    db: &Db,
    country: &str,
) -> AppResult<(HashMap<u32, HistoryLow>, std::collections::HashSet<u32>)> {
    let suffix = format!(":{}", country.to_uppercase());
    let mut lows = HashMap::new();
    let mut seen = std::collections::HashSet::new();
    for (k, v) in db.cache_scan("aug:")? {
        let Some(id) = k
            .strip_prefix("aug:")
            .and_then(|r| r.strip_suffix(&suffix))
            .and_then(|r| r.parse::<u32>().ok())
        else {
            continue;
        };
        seen.insert(id);
        if let Ok(item) = serde_json::from_str::<AugItem>(&v)
            && let Some(low) = item.low
        {
            lows.insert(
                id,
                HistoryLow {
                    amount: low.final_,
                    currency: low.currency,
                },
            );
        }
    }
    Ok((lows, seen))
}

/// Adds `extra` lows to `base`, conservatively: an item without a known low takes it; otherwise
/// the lower of the two wins, and only when both are in the same currency (else `base` stays).
pub fn merge_lows(base: &mut HashMap<u32, HistoryLow>, extra: HashMap<u32, HistoryLow>) {
    for (id, low) in extra {
        match base.get_mut(&id) {
            None => {
                base.insert(id, low);
            }
            Some(b) if b.currency == low.currency && low.amount < b.amount => *b = low,
            Some(_) => {}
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
    fn parses_current_and_lowest() {
        let m = parse_prices(&fx("augmented_prices.json")).unwrap();
        let w = &m[&292030];
        let b = w.best.as_ref().unwrap();
        assert_eq!((b.shop.as_str(), b.shop_id), ("Blizzard", 4));
        assert_eq!((b.final_, b.regular, b.cut), (6399, 15999, 60));
        assert_eq!(b.currency, "BRL");
        assert!(
            b.url.starts_with("https://itad.link/"),
            "link kept as returned"
        );
        assert_eq!(b.expiry, None);
        let l = w.low.as_ref().unwrap();
        assert_eq!((l.shop.as_str(), l.final_), ("Steam", 1299));
        // 2024-06-27T19:30:27+02:00
        assert_eq!(l.date, Some(1_719_509_427));
        assert!(
            w.info_url
                .starts_with("https://isthereanydeal.com/game/id:")
        );
        // Expiry of an ongoing sale is read too (2027-01-04T19:00:00+01:00).
        let sale = m[&220].best.as_ref().unwrap();
        assert_eq!(sale.expiry, Some(1_799_085_600));
    }

    #[test]
    fn ids_the_server_cannot_map_are_just_absent() {
        let m = parse_prices(&fx("augmented_prices.json")).unwrap();
        assert!(!m.contains_key(&2), "missing id = no data");
        assert_eq!(m.len(), 3);
    }

    #[test]
    fn empty_array_prices_is_no_data_not_an_error() {
        let m = parse_prices(&fx("augmented_empty.json")).unwrap();
        assert!(m.is_empty());
        assert!(parse_prices(r#"{"bundles":[]}"#).is_err());
        assert!(parse_prices("not json").is_err());
    }

    #[test]
    fn a_free_game_is_not_a_deal() {
        let m = parse_prices(&fx("augmented_prices.json")).unwrap();
        // Team Fortress 2: free now (0 / 0), so no deal; its old paid low is still known.
        assert!(m[&440].best.is_none());
        assert_eq!(m[&440].low.as_ref().unwrap().final_, 1992);
        assert!(m[&440].to_itad().deals.is_empty());
        // Free now but with a real paid history keeps only the low.
        let j = r#"{"prices":{"app/570":{"current":{"shop":{"id":61,"name":"Steam"},
          "price":{"amountInt":0,"currency":"BRL"},"regular":{"amountInt":0,"currency":"BRL"},
          "cut":0,"voucher":null,"url":"https://itad.link/x/"},
          "lowest":{"shop":{"id":61,"name":"Steam"},"price":{"amountInt":500,"currency":"BRL"},
          "regular":{"amountInt":2000,"currency":"BRL"},"cut":75,"timestamp":"2020-01-01T00:00:00+00:00"}}}}"#;
        let it = &parse_prices(j).unwrap()[&570];
        assert!(it.best.is_none());
        assert_eq!(it.low.as_ref().unwrap().final_, 500);
    }

    #[test]
    fn unsupported_currency_or_link_is_dropped_not_trusted() {
        let j = r#"{"prices":{"app/1":{"current":{"shop":{"id":1,"name":"S"},
          "price":{"amountInt":100,"currency":"brl"},"regular":{"amountInt":200,"currency":"BRL"},
          "cut":50,"url":"https://x/"},"lowest":null},
          "app/2":{"current":{"shop":{"id":1,"name":"S"},
          "price":{"amountInt":100,"currency":"BRL"},"regular":{"amountInt":200,"currency":"BRL"},
          "cut":50,"url":"javascript:alert(1)"},"lowest":null}}}"#;
        let m = parse_prices(j).unwrap();
        assert!(!m.contains_key(&1), "bad currency = no data");
        assert_eq!(
            m[&2].best.as_ref().unwrap().url,
            "",
            "non-https link kept out"
        );
    }

    #[test]
    fn iso_timestamps() {
        assert_eq!(parse_iso("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_iso("1970-01-01T01:00:00+01:00"), Some(0));
        assert_eq!(parse_iso("1970-01-01T00:00:00.250-02:30"), Some(9000));
        assert_eq!(parse_iso("2024-02-29T12:00:00+00:00"), Some(1_709_208_000));
        for bad in [
            "",
            "2024",
            "2024-13-01T00:00:00Z",
            "2024-01-01T25:00:00Z",
            "2024-01-01T00:00:00",
            "ééééééééééééééééééééé",
        ] {
            assert_eq!(parse_iso(bad), None, "{bad}");
        }
    }

    #[test]
    fn converts_to_the_itad_shape() {
        let m = parse_prices(&fx("augmented_prices.json")).unwrap();
        let p = m[&292030].to_itad();
        assert_eq!(p.via.as_deref(), Some(VIA));
        assert_eq!(p.deals.len(), 1);
        assert_eq!(p.deals[0].price.amount, 6399);
        assert_eq!(p.deals[0].regular.amount, 15999);
        assert_eq!(p.history_low.as_ref().unwrap().amount, 1299);
        assert_eq!(p.history_low_shop.as_deref(), Some("Steam"));
        assert_eq!(p.history_low_at, Some(1_719_509_427));
        assert!(p.info_url.unwrap().contains("isthereanydeal.com"));
        // Nothing current: no deals, but the low stays.
        let only_low = AugItem {
            best: None,
            ..m[&292030].clone()
        }
        .to_itad();
        assert!(only_low.deals.is_empty() && only_low.history_low.is_some());
    }

    #[test]
    fn drm_names_are_parsed_and_passed_on() {
        let j = r#"{"prices":{"app/1":{"current":{"shop":{"id":50,"name":"Nuuvem"},
          "price":{"amountInt":100,"currency":"BRL"},"regular":{"amountInt":200,"currency":"BRL"},
          "cut":50,"url":"https://itad.link/x/",
          "drm":[{"id":1,"name":"Ubisoft Store"},{"id":2},{"name":7},"Epic",{"id":61,"name":"Steam"}]},
          "lowest":null}}}"#;
        let item = &parse_prices(j).unwrap()[&1];
        assert_eq!(item.best.as_ref().unwrap().drm, ["Ubisoft Store", "Steam"]);
        assert_eq!(item.to_itad().deals[0].drm, ["Ubisoft Store", "Steam"]);
    }

    #[tokio::test]
    async fn a_cached_answer_from_before_drm_is_still_valid() {
        let db = Db::open_in_memory().unwrap();
        db.cache_put(
            "aug:1:BR",
            r#"{"best":{"shopId":50,"shop":"Nuuvem","final":100,"regular":200,"currency":"BRL",
              "cut":50,"voucher":null,"url":"https://itad.link/x/","expiry":null},
              "low":null,"infoUrl":""}"#,
        )
        .unwrap();
        let a = Augmented::new().prices(&db, &[1], "br", false).await;
        assert!(a.error.is_none());
        let best = a.items[&1].best.as_ref().unwrap();
        assert_eq!(best.shop, "Nuuvem");
        assert!(best.drm.is_empty());
    }

    #[test]
    fn retry_after_is_bounded() {
        assert_eq!(retry_after(Some("120")), Duration::from_secs(120));
        assert_eq!(retry_after(Some(" 9999999 ")), HOUR);
        assert_eq!(retry_after(Some("0")), Duration::from_secs(1));
        assert_eq!(retry_after(None), Duration::from_secs(600));
        assert_eq!(
            retry_after(Some("Wed, 21 Oct 2026 07:28:00 GMT")),
            Duration::from_secs(600)
        );
    }

    #[tokio::test(start_paused = true)]
    async fn the_budget_caps_requests_per_hour_and_honours_a_pause() {
        let mut b = Budget::default();
        let t0 = Instant::now();
        for _ in 0..MAX_PER_HOUR {
            assert!(b.reserve(t0).is_ok());
        }
        assert!(b.reserve(t0).is_err(), "over the hourly budget");
        const { assert!(MAX_PER_HOUR < 200) }; // far below the server limit
        let later = t0 + HOUR;
        assert!(b.reserve(later).is_ok(), "the window slides");
        b.blocked_until = Some(later + Duration::from_secs(30));
        let wait = b.reserve(later + Duration::from_secs(10)).unwrap_err();
        assert_eq!(wait, Duration::from_secs(20));
        assert!(b.reserve(later + Duration::from_secs(31)).is_ok());
    }

    fn put(db: &Db, key: &str, item: &AugItem) {
        db.cache_put(key, &serde_json::to_string(item).unwrap())
            .unwrap();
    }
    fn low_item(price: i64, cur: &str) -> AugItem {
        AugItem {
            best: None,
            low: Some(AugLow {
                shop: "Steam".into(),
                final_: price,
                currency: cur.into(),
                date: Some(1),
            }),
            info_url: String::new(),
        }
    }

    #[tokio::test]
    async fn cached_answers_and_no_data_markers_need_no_network() {
        let db = Db::open_in_memory().unwrap();
        put(&db, "aug:292030:BR", &low_item(1299, "BRL"));
        db.cache_put("aug:2:BR", NONE).unwrap();
        let a = Augmented::new()
            .prices(&db, &[292030, 2, 292030], "br", false)
            .await;
        assert!(a.error.is_none());
        assert_eq!(a.items.len(), 1, "the no-data marker is not asked again");
        assert_eq!(a.items[&292030].low.as_ref().unwrap().final_, 1299);
        assert!(fetched_at(&db, 292030, "br").unwrap().is_some());
        assert_eq!(fetched_at(&db, 7, "br").unwrap(), None);
    }

    /// A one-shot local HTTP server answering every request with `reply`.
    async fn mock(reply: &'static str) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/prices/v2", l.local_addr().unwrap());
        tokio::spawn(async move {
            while let Ok((mut s, _)) = l.accept().await {
                let mut buf = vec![0u8; 8192];
                let _ = s.read(&mut buf).await;
                let _ = s.write_all(reply.as_bytes()).await;
                let _ = s.shutdown().await;
            }
        });
        url
    }

    #[tokio::test]
    async fn a_429_pauses_the_source_for_the_retry_after() {
        let db = Db::open_in_memory().unwrap();
        let aug = Augmented::with_api(
            mock("HTTP/1.1 429 Too Many Requests\r\nRetry-After: 120\r\nContent-Length: 0\r\n\r\n")
                .await,
        );
        let a = aug.prices(&db, &[292030], "br", false).await;
        assert!(a.error.is_some() && a.items.is_empty());
        let until = crate::guard::lock(&aug.budget)
            .blocked_until
            .expect("paused");
        let left = until.saturating_duration_since(Instant::now());
        assert!(left > Duration::from_secs(100) && left <= Duration::from_secs(120));
        // The next call does not reach the network at all.
        let again = aug.prices(&db, &[292030], "br", true).await;
        assert_eq!(again.error.unwrap().info().code, "rateLimited");
    }

    #[tokio::test]
    async fn an_empty_answer_writes_a_no_data_marker_for_every_id() {
        let db = Db::open_in_memory().unwrap();
        let body = "{\"prices\":[],\"bundles\":[]}";
        let reply: &'static str = Box::leak(
            format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
            .into_boxed_str(),
        );
        let aug = Augmented::with_api(mock(reply).await);
        let a = aug.prices(&db, &[10, 20], "br", false).await;
        assert!(a.error.is_none() && a.items.is_empty());
        for id in [10, 20] {
            let (v, _) = db.cache_get_aged(&format!("aug:{id}:BR")).unwrap().unwrap();
            assert_eq!(v, NONE);
        }
    }

    #[tokio::test]
    async fn a_paused_source_fails_softly_and_serves_the_older_copy() {
        let db = Db::open_in_memory().unwrap();
        put(&db, "aug:292030:BR", &low_item(1299, "BRL"));
        db.lock_conn()
            .execute("UPDATE cache SET stored_at = stored_at - 100000", [])
            .unwrap();
        let aug = Augmented::new();
        crate::guard::lock(&aug.budget).blocked_until = Some(Instant::now() + HOUR);
        // Expired entry + `fresh`: both would need the network, which is paused (a 429 earlier).
        for fresh in [false, true] {
            let a = aug.prices(&db, &[292030, 5], "br", fresh).await;
            let e = a.error.expect("reports why").info();
            assert_eq!(e.code, "rateLimited");
            assert_eq!(e.params.source.as_deref(), Some("augmented"));
            assert_eq!(a.items.len(), 1, "stale copy served, unknown id absent");
        }
    }

    #[test]
    fn lows_come_from_the_cache_only_for_the_region() {
        let db = Db::open_in_memory().unwrap();
        put(&db, "aug:1:BR", &low_item(500, "BRL"));
        put(&db, "aug:2:US", &low_item(900, "USD"));
        put(
            &db,
            "aug:3:BR",
            &AugItem {
                best: None,
                low: None,
                info_url: String::new(),
            },
        );
        db.cache_put("aug:4:BR", NONE).unwrap();
        let l = cached_lows(&db, "br").unwrap();
        assert_eq!(l.len(), 1);
        assert_eq!(
            l[&1],
            HistoryLow {
                amount: 500,
                currency: "BRL".into()
            }
        );
    }

    #[test]
    fn merging_lows_is_conservative() {
        let h = |a, c: &str| HistoryLow {
            amount: a,
            currency: c.into(),
        };
        let mut base = HashMap::from([
            (1, h(1000, "BRL")),
            (2, h(1000, "BRL")),
            (3, h(1000, "BRL")),
        ]);
        merge_lows(
            &mut base,
            HashMap::from([
                (1, h(800, "BRL")),  // lower, same currency: wins
                (2, h(1200, "BRL")), // higher: base stays
                (3, h(10, "USD")),   // other currency: base stays
                (4, h(300, "BRL")),  // unknown to base: taken
            ]),
        );
        assert_eq!(base[&1].amount, 800);
        assert_eq!(base[&2].amount, 1000);
        assert_eq!(base[&3], h(1000, "BRL"));
        assert_eq!(base[&4].amount, 300);
    }

    /// Live check against the real server (3 anonymous calls at most): `cargo test live_aug -- --ignored`.
    #[tokio::test]
    #[ignore]
    async fn live_aug() {
        let db = Db::open_in_memory().unwrap();
        let a = Augmented::new()
            .prices(&db, &[292030, 220, 2], "br", true)
            .await;
        assert!(a.error.is_none(), "{:?}", a.error);
        assert!(a.items.contains_key(&292030));
    }
}
