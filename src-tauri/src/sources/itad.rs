//! IsThereAnyDeal API v2: current price in each tracked store and historical lows. Lookup of
//! Steam app ids needs no key; prices need one (registration of new apps is paused until 2027,
//! so this source stays off until the user has a key). Docs: https://docs.isthereanydeal.com/
use crate::{
    db::Db,
    error::{AppError, AppResult, Code, Source, http_status_error},
    ratelimit::RateLimiter,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::time::Duration;

const API: &str = "https://api.isthereanydeal.com";
/// prices/v3 accepts 1..=200 game ids per call.
pub const BATCH: usize = 200;
pub const PRICE_TTL: i64 = 6 * 3600;
/// Steam app id -> ITAD game id never changes once found; a miss may be fixed later.
const ID_TTL: i64 = 90 * 24 * 3600;
const MISS_TTL: i64 = 7 * 24 * 3600;
const NONE: &str = "null";
/// ITAD's id for the Steam store.
const STEAM_SHOP: u32 = 61;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Money {
    /// Cents of `currency`.
    pub amount: i64,
    pub currency: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Deal {
    pub shop_id: u32,
    pub shop: String,
    pub price: Money,
    pub regular: Money,
    /// Discount in percent.
    pub cut: u32,
    /// Coupon code needed for this price, if any.
    pub voucher: Option<String>,
    /// Lowest price ever in this store.
    pub store_low: Option<Money>,
    /// ITAD redirect link (kept as returned: it carries their affiliate tags, which must stay).
    pub url: String,
    /// Where the key activates, as named by ITAD ("Steam", "Epic", "Drm Free"...). Empty =
    /// unknown, which is also how answers cached before this field existed read.
    #[serde(default)]
    pub drm: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct ItadPrices {
    /// Cheapest first.
    pub deals: Vec<Deal>,
    /// Lowest price ever across stores.
    pub history_low: Option<Money>,
    // Augmented Steam (temporary, remove when the ITAD key exists — item 66): set only when the
    // data came through that source instead of the official API.
    /// "augmented" when this answer came via Augmented Steam.
    #[serde(default)]
    pub via: Option<String>,
    /// The game's page on IsThereAnyDeal (only known via Augmented Steam).
    #[serde(default)]
    pub info_url: Option<String>,
    /// Store and date (Unix seconds) of `history_low` (only known via Augmented Steam).
    #[serde(default)]
    pub history_low_shop: Option<String>,
    #[serde(default)]
    pub history_low_at: Option<i64>,
}

fn money(v: &Value) -> Option<Money> {
    Some(Money {
        amount: v["amountInt"].as_i64()?,
        currency: v["currency"].as_str()?.to_string(),
    })
}

/// The names in a `drm: [{"id", "name"}]` list, in order; anything without a text name is skipped.
pub(crate) fn drm_names(v: &Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|d| d["name"].as_str().filter(|n| !n.is_empty()))
        .map(str::to_string)
        .collect()
}

/// `POST /lookup/id/shop/61/v1` answer: `{"app/<id>": "<uuid>" | null}`.
pub fn parse_lookup(json: &str) -> AppResult<HashMap<u32, Option<String>>> {
    let v: Value = serde_json::from_str(json)?;
    let obj = v.as_object().ok_or_else(|| {
        AppError::coded(
            Code::BadResponse,
            Some(Source::Itad),
            "lookup: not an object",
        )
    })?;
    Ok(obj
        .iter()
        .filter_map(|(k, id)| {
            let appid = k.strip_prefix("app/")?.parse().ok()?;
            Some((appid, id.as_str().map(str::to_string)))
        })
        .collect())
}

/// `POST /games/prices/v3` answer, keyed by ITAD game id.
pub fn parse_prices(json: &str) -> AppResult<HashMap<String, ItadPrices>> {
    let v: Value = serde_json::from_str(json)?;
    let games = v.as_array().ok_or_else(|| {
        AppError::coded(
            Code::BadResponse,
            Some(Source::Itad),
            "prices: not an array",
        )
    })?;
    Ok(games
        .iter()
        .filter_map(|g| {
            let id = g["id"].as_str()?.to_string();
            let mut deals: Vec<Deal> = g["deals"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|d| {
                            Some(Deal {
                                shop_id: u32::try_from(d["shop"]["id"].as_u64()?).ok()?,
                                shop: d["shop"]["name"].as_str()?.to_string(),
                                price: money(&d["price"])?,
                                regular: money(&d["regular"])?,
                                cut: u32::try_from(d["cut"].as_u64().unwrap_or(0)).unwrap_or(0),
                                voucher: d["voucher"].as_str().map(str::to_string),
                                store_low: money(&d["storeLow"]),
                                url: crate::sources::ggdeals::https_only(&d["url"]),
                                drm: drm_names(&d["drm"]),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            deals.sort_by_key(|d| d.price.amount);
            Some((
                id,
                ItadPrices {
                    deals,
                    history_low: money(&g["historyLow"]["all"]),
                    ..Default::default()
                },
            ))
        })
        .collect())
}

/// The cached answer for `key`, or None when `fresh` asks to ignore the cache.
fn cache_lookup(db: &Db, key: &str, fresh: bool) -> AppResult<Option<String>> {
    if fresh {
        return Ok(None);
    }
    db.cache_get(key, PRICE_TTL)
}

/// When (Unix seconds) the cached ITAD prices for a Steam app were fetched.
pub fn fetched_at(db: &Db, appid: u32, country: &str) -> AppResult<Option<i64>> {
    let Some((gid, _)) = db.cache_get_aged(&format!("itad:id:{appid}"))? else {
        return Ok(None);
    };
    if gid == NONE {
        return Ok(None);
    }
    db.cache_stored_at(&format!("itad:p:{gid}:{}", country.to_uppercase()))
}

/// The saved prices of a Steam app, however old; None when nothing is stored. No network.
pub fn stored(db: &Db, appid: u32, country: &str) -> Option<ItadPrices> {
    let (gid, _) = db.cache_get_aged(&format!("itad:id:{appid}")).ok()??;
    if gid == NONE {
        return None;
    }
    let key = format!("itad:p:{gid}:{}", country.to_uppercase());
    let (raw, _) = db.cache_get_aged(&key).ok()??;
    serde_json::from_str(&raw).ok()
}

pub struct Itad {
    http: reqwest::Client,
    limit: RateLimiter,
}

impl Itad {
    pub fn new() -> Self {
        Self {
            http: reqwest::Client::builder()
                .user_agent("DealScout")
                .timeout(Duration::from_secs(20))
                .build()
                .expect("http client"),
            // 1,000 requests per 5 minutes allowed; stay well below.
            limit: RateLimiter::new(Duration::from_millis(500)),
        }
    }

    async fn post(&self, path: &str, query: &[(&str, &str)], body: &Value) -> AppResult<String> {
        self.limit.wait().await;
        let r = self
            .http
            .post(format!("{API}{path}"))
            .query(query)
            .json(body)
            .send()
            .await
            .map_err(|e| AppError::from(e).with_source(Source::Itad))?;
        let status = r.status();
        let text = r
            .text()
            .await
            .map_err(|e| AppError::from(e).with_source(Source::Itad))?;
        if !status.is_success() {
            // The body ({"status_code","reason_phrase"}) is not shown: the status says enough.
            return Err(http_status_error(status.as_u16(), Source::Itad));
        }
        Ok(text)
    }

    /// Steam app id -> ITAD game id (no key needed), cached.
    async fn game_ids(&self, db: &Db, appids: &[u32]) -> AppResult<HashMap<u32, String>> {
        let ck = |id: u32| format!("itad:id:{id}");
        let mut out = HashMap::new();
        let mut todo = Vec::new();
        for &a in appids {
            match db.cache_get_aged(&ck(a))? {
                Some((c, age)) if c == NONE && age <= MISS_TTL => {}
                Some((c, age)) if c != NONE && age <= ID_TTL => {
                    out.insert(a, c);
                }
                _ => todo.push(a),
            }
        }
        for chunk in todo.chunks(BATCH) {
            let body = Value::from(chunk.iter().map(|a| format!("app/{a}")).collect::<Vec<_>>());
            let found = parse_lookup(
                &self
                    .post(&format!("/lookup/id/shop/{STEAM_SHOP}/v1"), &[], &body)
                    .await?,
            )?;
            for &a in chunk {
                match found.get(&a).cloned().flatten() {
                    Some(id) => {
                        db.cache_put(&ck(a), &id)?;
                        out.insert(a, id);
                    }
                    None => db.cache_put(&ck(a), NONE)?,
                }
            }
        }
        Ok(out)
    }

    /// Prices in every store ITAD tracks, for Steam app ids, in `country` (ISO code, e.g. "BR").
    /// Apps ITAD does not know are absent from the result. `fresh` ignores the price cache.
    pub async fn prices(
        &self,
        db: &Db,
        key: &str,
        appids: &[u32],
        country: &str,
        fresh: bool,
    ) -> AppResult<HashMap<u32, ItadPrices>> {
        let mut unique = appids.to_vec();
        unique.sort_unstable();
        unique.dedup();
        let ids = self.game_ids(db, &unique).await?;
        let country = country.to_uppercase();
        let ck = |gid: &str| format!("itad:p:{gid}:{country}");
        let mut by_game: HashMap<String, ItadPrices> = HashMap::new();
        let mut todo = Vec::new();
        for gid in ids.values() {
            match cache_lookup(db, &ck(gid), fresh)? {
                Some(c) => match serde_json::from_str(&c) {
                    Ok(p) => {
                        by_game.insert(gid.clone(), p);
                    }
                    Err(_) => todo.push(gid.clone()),
                },
                None => todo.push(gid.clone()),
            }
        }
        todo.sort();
        todo.dedup();
        for chunk in todo.chunks(BATCH) {
            let found = parse_prices(
                &self
                    .post(
                        "/games/prices/v3",
                        &[("key", key), ("country", &country)],
                        &Value::from(chunk.to_vec()),
                    )
                    .await?,
            )?;
            for gid in chunk {
                let p = found.get(gid).cloned().unwrap_or_default();
                db.cache_put(&ck(gid), &serde_json::to_string(&p)?)?;
                by_game.insert(gid.clone(), p);
            }
        }
        Ok(ids
            .into_iter()
            .filter_map(|(a, gid)| Some((a, by_game.get(&gid)?.clone())))
            .collect())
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
    fn lookup_maps_app_ids_and_misses() {
        let m = parse_lookup(&fx("itad_lookup.json")).unwrap();
        assert_eq!(
            m[&220].as_deref(),
            Some("018d937f-012f-73b8-ab2c-898516969e6a")
        );
        assert_eq!(m[&999999999], None);
    }

    #[test]
    fn prices_parse_the_official_example() {
        let m = parse_prices(&fx("itad_prices.json")).unwrap();
        let p = &m["018d937f-012f-73b8-ab2c-898516969e6a"];
        assert_eq!(
            p.history_low,
            Some(Money {
                amount: 99,
                currency: "USD".into()
            })
        );
        let d = &p.deals[0];
        assert_eq!((d.shop_id, d.shop.as_str(), d.cut), (61, "Steam", 0));
        assert_eq!(d.price.amount, 999);
        assert_eq!(d.store_low.as_ref().unwrap().amount, 99);
        assert_eq!(d.voucher, None);
        assert!(d.url.starts_with("https://"));
    }

    #[test]
    fn deals_are_sorted_cheapest_first() {
        let j = r#"[{"id":"g","historyLow":{"all":null},"deals":[
          {"shop":{"id":35,"name":"GOG"},"price":{"amountInt":500,"currency":"BRL"},"regular":{"amountInt":1000,"currency":"BRL"},"cut":50,"voucher":"SAVE","storeLow":null,"url":"u1"},
          {"shop":{"id":50,"name":"Nuuvem"},"price":{"amountInt":300,"currency":"BRL"},"regular":{"amountInt":1000,"currency":"BRL"},"cut":70,"voucher":null,"storeLow":null,"url":"u2"}]}]"#;
        let p = &parse_prices(j).unwrap()["g"];
        assert_eq!(
            p.deals.iter().map(|d| d.shop.as_str()).collect::<Vec<_>>(),
            ["Nuuvem", "GOG"]
        );
        assert_eq!(p.deals[1].voucher.as_deref(), Some("SAVE"));
        assert_eq!(p.history_low, None);
    }

    #[test]
    fn drm_names_are_kept_in_order_and_odd_items_skipped() {
        let j = r#"[{"id":"g","deals":[
          {"shop":{"id":50,"name":"Nuuvem"},"price":{"amountInt":300,"currency":"BRL"},"regular":{"amountInt":1000,"currency":"BRL"},"url":"u",
           "drm":[{"id":1,"name":"Ubisoft Store"},{"id":2},{"name":7},{"name":null},{"name":""},"Epic",null,{"id":61,"name":"Steam"}]},
          {"shop":{"id":35,"name":"GOG"},"price":{"amountInt":400,"currency":"BRL"},"regular":{"amountInt":1000,"currency":"BRL"},"url":"u","drm":"Steam"},
          {"shop":{"id":61,"name":"Steam"},"price":{"amountInt":500,"currency":"BRL"},"regular":{"amountInt":1000,"currency":"BRL"},"url":"u"}]}]"#;
        let deals = &parse_prices(j).unwrap()["g"].deals;
        assert_eq!(deals[0].drm, ["Ubisoft Store", "Steam"]);
        assert!(deals[1].drm.is_empty(), "not a list = unknown");
        assert!(deals[2].drm.is_empty(), "missing = unknown");
        let out = serde_json::to_value(&deals[0]).unwrap();
        assert_eq!(out["drm"], serde_json::json!(["Ubisoft Store", "Steam"]));
    }

    #[tokio::test]
    async fn a_cached_answer_from_before_drm_is_still_valid() {
        let db = Db::open_in_memory().unwrap();
        db.cache_put("itad:id:220", "g1").unwrap();
        db.cache_put(
            "itad:p:g1:BR",
            r#"{"deals":[{"shopId":50,"shop":"Nuuvem","price":{"amount":300,"currency":"BRL"},
              "regular":{"amount":1000,"currency":"BRL"},"cut":70,"voucher":null,"storeLow":null,
              "url":"https://itad.link/x/"}],"historyLow":null}"#,
        )
        .unwrap();
        let out = Itad::new()
            .prices(&db, "unused", &[220], "br", false)
            .await
            .unwrap();
        assert_eq!(out[&220].deals[0].shop, "Nuuvem");
        assert!(out[&220].deals[0].drm.is_empty());
    }

    #[tokio::test]
    async fn cached_ids_and_prices_need_no_network() {
        let db = Db::open_in_memory().unwrap();
        db.cache_put("itad:id:220", "g1").unwrap();
        db.cache_put("itad:id:5", NONE).unwrap();
        let p = ItadPrices {
            deals: vec![],
            history_low: Some(Money {
                amount: 1,
                currency: "BRL".into(),
            }),
            ..Default::default()
        };
        db.cache_put("itad:p:g1:BR", &serde_json::to_string(&p).unwrap())
            .unwrap();
        let out = Itad::new()
            .prices(&db, "unused", &[220, 5], "br", false)
            .await
            .unwrap();
        assert_eq!(out[&220], p);
        assert!(fetched_at(&db, 220, "br").unwrap().is_some());
        assert_eq!(fetched_at(&db, 5, "br").unwrap(), None);
        assert_eq!(cache_lookup(&db, "itad:p:g1:BR", true).unwrap(), None);
        assert!(!out.contains_key(&5));
    }
}
