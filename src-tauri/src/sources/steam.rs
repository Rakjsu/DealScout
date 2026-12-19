use crate::{
    db::Db,
    error::{AppError, AppResult},
    ratelimit::RateLimiter,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::time::Duration;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OwnedGame {
    pub appid: u32,
    pub name: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Price {
    pub currency: String,
    pub initial: i64,
    #[serde(rename = "final")]
    pub final_: i64,
    pub discount_percent: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AppDetails {
    pub appid: u32,
    pub name: String,
    pub kind: String,
    pub is_free: bool,
    pub dlc: Vec<u32>,
    pub price: Option<Price>,
    pub header_image: Option<String>,
    /// Base game of a DLC (store `fullgame` / `parent_appid`); None for games and old cache entries.
    #[serde(default)]
    pub parent: Option<u32>,
}

pub fn parse_owned(json: &str) -> AppResult<Vec<OwnedGame>> {
    #[derive(Deserialize)]
    struct R {
        response: Inner,
    }
    #[derive(Deserialize)]
    struct Inner {
        #[serde(default)]
        games: Vec<OwnedGame>,
    }
    Ok(serde_json::from_str::<R>(json)?.response.games)
}

pub fn parse_wishlist(json: &str) -> AppResult<Vec<u32>> {
    #[derive(Deserialize)]
    struct R {
        response: Inner,
    }
    #[derive(Deserialize)]
    struct Inner {
        #[serde(default)]
        items: Vec<Item>,
    }
    #[derive(Deserialize)]
    struct Item {
        appid: u32,
    }
    Ok(serde_json::from_str::<R>(json)?
        .response
        .items
        .into_iter()
        .map(|i| i.appid)
        .collect())
}

pub fn parse_appdetails(json: &str, appid: u32) -> AppResult<Option<AppDetails>> {
    let v: Value = serde_json::from_str(json)?;
    let entry = v
        .get(appid.to_string())
        .ok_or_else(|| AppError::Parse(format!("no entry for {appid}")))?;
    if !entry
        .get("success")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        return Ok(None);
    }
    let d = entry
        .get("data")
        .ok_or_else(|| AppError::Parse("no data".into()))?;
    let price = d
        .get("price_overview")
        .map(|p| -> AppResult<Price> {
            Ok(Price {
                currency: p["currency"].as_str().unwrap_or_default().to_string(),
                initial: p["initial"].as_i64().unwrap_or(0),
                final_: p["final"].as_i64().unwrap_or(0),
                discount_percent: p["discount_percent"].as_u64().unwrap_or(0) as u32,
            })
        })
        .transpose()?;
    Ok(Some(AppDetails {
        appid,
        name: d["name"].as_str().unwrap_or_default().to_string(),
        kind: d["type"].as_str().unwrap_or_default().to_string(),
        is_free: d["is_free"].as_bool().unwrap_or(false),
        dlc: d
            .get("dlc")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_u64().map(|n| n as u32))
                    .collect()
            })
            .unwrap_or_default(),
        price,
        header_image: d["header_image"].as_str().map(str::to_string),
        // appdetails sends fullgame.appid as a string ("298110"); accept a number too.
        parent: d["fullgame"]["appid"]
            .as_str()
            .and_then(|a| a.parse().ok())
            .or_else(|| {
                d["fullgame"]["appid"]
                    .as_u64()
                    .and_then(|n| u32::try_from(n).ok())
            }),
    }))
}

/// Max ids per batched Store call (GetItems and multi-appid price_overview both accept 100).
pub const BATCH: usize = 100;
/// Cache value for an id the store did not return.
const NOT_LISTED: &str = "null";
const RETRY_DELAY: Duration = Duration::from_secs(5);
const WEEK_SECS: i64 = 7 * 24 * 3600;
const DESC_BATCH: usize = 25;

/// Basic info for one app from IStoreBrowseService/GetItems. Its best_purchase_option is not
/// used: it can be a bundle (e.g. a Deluxe Edition), which is not the item's own price.
#[derive(Debug, Clone, PartialEq)]
pub struct StoreItem {
    pub appid: u32,
    pub name: String,
    pub kind: String,
    pub is_free: bool,
    pub parent: Option<u32>,
}

fn item_kind(code: u64) -> &'static str {
    match code {
        0 => "game",
        1 => "demo",
        4 => "dlc",
        11 => "music",
        // Seen on "Dying Light Standard Edition", listed among the game's DLCs.
        14 => "edition",
        _ => "other",
    }
}

pub fn parse_store_items(json: &str) -> AppResult<Vec<StoreItem>> {
    let v: Value = serde_json::from_str(json)?;
    let items = v["response"]["store_items"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    Ok(items
        .iter()
        .filter(|i| i["success"].as_u64() == Some(1))
        .filter_map(|i| {
            let appid = u32::try_from(i["appid"].as_u64()?).ok()?;
            Some(StoreItem {
                appid,
                name: i["name"].as_str().unwrap_or_default().to_string(),
                kind: item_kind(i["type"].as_u64().unwrap_or(u64::MAX)).to_string(),
                is_free: i["is_free"].as_bool().unwrap_or(false),
                parent: i["related_items"]["parent_appid"]
                    .as_u64()
                    .and_then(|n| u32::try_from(n).ok()),
            })
        })
        .collect())
}

/// Multi-appid `appdetails?filters=price_overview`: apps without a price come back as `"data": []`.
pub fn parse_prices(json: &str) -> AppResult<HashMap<u32, Price>> {
    let v: Value = serde_json::from_str(json)?;
    let obj = v
        .as_object()
        .ok_or_else(|| AppError::Parse("prices: not an object".into()))?;
    Ok(obj
        .iter()
        .filter_map(|(k, e)| {
            let p = e.get("data")?.get("price_overview")?;
            Some((
                k.parse().ok()?,
                Price {
                    currency: p["currency"].as_str()?.to_string(),
                    initial: p["initial"].as_i64()?,
                    final_: p["final"].as_i64()?,
                    discount_percent: p["discount_percent"].as_u64().unwrap_or(0) as u32,
                },
            ))
        })
        .collect())
}

/// Combines GetItems basics with price_overview prices (same source of price as before batching).
pub fn merge_items(items: Vec<StoreItem>, prices: &HashMap<u32, Price>) -> Vec<AppDetails> {
    items
        .into_iter()
        .map(|i| AppDetails {
            price: prices.get(&i.appid).cloned(),
            appid: i.appid,
            name: i.name,
            kind: i.kind,
            is_free: i.is_free,
            dlc: Vec::new(),
            header_image: None,
            parent: i.parent,
        })
        .collect()
}

/// Store descriptions (BBCode stripped) from GetItems with `include_full_description`.
pub fn parse_descriptions(json: &str) -> AppResult<HashMap<u32, String>> {
    let v: Value = serde_json::from_str(json)?;
    let items = v["response"]["store_items"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    Ok(items
        .iter()
        .filter(|i| i["success"].as_u64() == Some(1))
        .filter_map(|i| {
            let appid = u32::try_from(i["appid"].as_u64()?).ok()?;
            let text = i["full_description_bbcode"].as_str().unwrap_or_default();
            Some((appid, crate::coverage::strip_bbcode(text)))
        })
        .collect())
}

pub struct Steam {
    http: reqwest::Client,
    store_limit: RateLimiter,
}

impl Steam {
    pub fn new() -> Self {
        Self {
            http: reqwest::Client::builder()
                .user_agent("DealScout")
                .timeout(Duration::from_secs(20))
                .build()
                .expect("http client"),
            store_limit: RateLimiter::new(Duration::from_millis(1500)),
        }
    }

    async fn get_text(&self, url: &str) -> AppResult<String> {
        let r = self.http.get(url).send().await?.error_for_status()?;
        Ok(r.text().await?)
    }

    pub async fn owned_games(
        &self,
        db: &Db,
        key: &str,
        steamid: &str,
    ) -> AppResult<Vec<OwnedGame>> {
        let ck = format!("owned:{steamid}");
        if let Some(c) = db.cache_get(&ck, 24 * 3600)? {
            return parse_owned(&c);
        }
        let url = format!(
            "https://api.steampowered.com/IPlayerService/GetOwnedGames/v1/?key={key}&steamid={steamid}&include_appinfo=1&include_played_free_games=1"
        );
        let body = self.get_text(&url).await?;
        let games = parse_owned(&body)?;
        // Empty usually means a private profile: don't pin that for the whole TTL.
        if !games.is_empty() {
            db.cache_put(&ck, &body)?;
        }
        Ok(games)
    }

    pub async fn wishlist(&self, db: &Db, steamid: &str) -> AppResult<Vec<u32>> {
        let ck = format!("wishlist:{steamid}");
        if let Some(c) = db.cache_get(&ck, 3600)? {
            return parse_wishlist(&c);
        }
        let url = format!(
            "https://api.steampowered.com/IWishlistService/GetWishlist/v1/?steamid={steamid}"
        );
        let body = self.get_text(&url).await?;
        let ids = parse_wishlist(&body)?;
        if !ids.is_empty() {
            db.cache_put(&ck, &body)?;
        }
        Ok(ids)
    }

    /// Cached per (appid, cc, lang). Only cache-misses wait on the store limiter.
    pub async fn app_details(
        &self,
        db: &Db,
        appid: u32,
        cc: &str,
        lang: &str,
        max_age_secs: i64,
    ) -> AppResult<Option<AppDetails>> {
        let ck = format!("appdetails:{appid}:{cc}:{lang}");
        if let Some(c) = db.cache_get(&ck, max_age_secs)? {
            return parse_appdetails(&c, appid);
        }
        self.store_limit.wait().await;
        let url = format!(
            "https://store.steampowered.com/api/appdetails?appids={appid}&cc={cc}&l={lang}&filters=basic,price_overview"
        );
        let body = self.get_text(&url).await?;
        let d = parse_appdetails(&body, appid)?;
        db.cache_put(&ck, &body)?;
        Ok(d)
    }

    /// Name, type and price for many apps, `BATCH` ids per call (two calls per batch, both on the
    /// store limiter). Cached per app as a small JSON; ids the store does not return (delisted,
    /// region-locked) are cached as `NOT_LISTED` so they are not refetched every time. A batch is
    /// retried once; if it still fails, the other batches are kept (and cached) and the first error
    /// is returned, so a partial list is never reported as complete.
    /// `on_progress(done, total)` fires after each batch.
    pub async fn items_details(
        &self,
        db: &Db,
        ids: &[u32],
        cc: &str,
        lang: &str,
        max_age_secs: i64,
        mut on_progress: impl FnMut(u32, u32),
    ) -> AppResult<HashMap<u32, AppDetails>> {
        let mut unique = ids.to_vec();
        unique.sort_unstable();
        unique.dedup();
        let total = unique.len() as u32;
        let key = |id: u32| format!("item:{id}:{cc}:{lang}");
        let mut out = HashMap::new();
        let mut todo = Vec::new();
        for id in unique {
            match db.cache_get(&key(id), max_age_secs)? {
                Some(c) if c == NOT_LISTED => {}
                Some(c) => match serde_json::from_str::<AppDetails>(&c) {
                    Ok(d) => {
                        out.insert(id, d);
                    }
                    Err(_) => todo.push(id),
                },
                None => todo.push(id),
            }
        }
        let mut done = total - todo.len() as u32;
        if total > 0 {
            on_progress(done, total);
        }
        let mut first_err = None;
        for chunk in todo.chunks(BATCH) {
            let fetched = match self.fetch_batch(chunk, cc, lang).await {
                Ok(list) => Ok(list),
                Err(_) => {
                    tokio::time::sleep(RETRY_DELAY).await;
                    self.fetch_batch(chunk, cc, lang).await
                }
            };
            match fetched {
                Ok(list) => {
                    let returned: HashSet<u32> = list.iter().map(|d| d.appid).collect();
                    for d in list {
                        db.cache_put(&key(d.appid), &serde_json::to_string(&d)?)?;
                        out.insert(d.appid, d);
                    }
                    for &id in chunk.iter().filter(|id| !returned.contains(id)) {
                        db.cache_put(&key(id), NOT_LISTED)?;
                    }
                }
                Err(e) => {
                    first_err.get_or_insert(e);
                }
            }
            done += chunk.len() as u32;
            on_progress(done, total);
        }
        match first_err {
            Some(e) => Err(e),
            None => Ok(out),
        }
    }

    /// English store descriptions, cached a week per app (`desc:{id}`). Used only to check which
    /// DLCs a season pass names, so English keeps the description and DLC names in one language.
    /// A chunk that fails twice is skipped (its ids get no description, so no verdict) instead of
    /// discarding the others; `on_progress(done, total)` fires after each chunk.
    pub async fn descriptions(
        &self,
        db: &Db,
        ids: &[u32],
        mut on_progress: impl FnMut(u32, u32),
    ) -> AppResult<HashMap<u32, String>> {
        let mut unique = ids.to_vec();
        unique.sort_unstable();
        unique.dedup();
        let key = |id: u32| format!("desc:{id}");
        let mut out = HashMap::new();
        let mut todo = Vec::new();
        for id in unique {
            match db.cache_get(&key(id), WEEK_SECS)? {
                Some(c) if c == NOT_LISTED => {}
                Some(c) => {
                    out.insert(id, c);
                }
                None => todo.push(id),
            }
        }
        let total = todo.len() as u32;
        let mut done = 0;
        // Full descriptions are long: smaller chunks keep each response a reasonable size.
        for chunk in todo.chunks(DESC_BATCH) {
            let found = match self.fetch_descriptions(chunk).await {
                Ok(f) => Ok(f),
                Err(_) => {
                    tokio::time::sleep(RETRY_DELAY).await;
                    self.fetch_descriptions(chunk).await
                }
            };
            done += chunk.len() as u32;
            on_progress(done, total);
            let found = match found {
                Ok(f) => f,
                Err(e) => {
                    // No verdict for these passes (safe); logged so it is diagnosable.
                    eprintln!("pass descriptions skipped for {} apps: {e}", chunk.len());
                    continue;
                }
            };
            for &id in chunk {
                match found.get(&id) {
                    Some(d) => {
                        db.cache_put(&key(id), d)?;
                        out.insert(id, d.clone());
                    }
                    None => db.cache_put(&key(id), NOT_LISTED)?,
                }
            }
        }
        Ok(out)
    }

    async fn fetch_descriptions(&self, ids: &[u32]) -> AppResult<HashMap<u32, String>> {
        let input = serde_json::json!({
            "ids": ids.iter().map(|id| serde_json::json!({ "appid": id })).collect::<Vec<_>>(),
            "context": { "language": "english", "country_code": "US" },
            "data_request": { "include_full_description": true },
        });
        self.store_limit.wait().await;
        parse_descriptions(
            &self
                .get_query(
                    "https://api.steampowered.com/IStoreBrowseService/GetItems/v1/",
                    &[("input_json", input.to_string())],
                )
                .await?,
        )
    }

    async fn fetch_batch(&self, ids: &[u32], cc: &str, lang: &str) -> AppResult<Vec<AppDetails>> {
        let input = serde_json::json!({
            "ids": ids.iter().map(|id| serde_json::json!({ "appid": id })).collect::<Vec<_>>(),
            "context": { "language": lang, "country_code": cc.to_uppercase() },
            "data_request": { "include_basic_info": true },
        });
        self.store_limit.wait().await;
        let items = parse_store_items(
            &self
                .get_query(
                    "https://api.steampowered.com/IStoreBrowseService/GetItems/v1/",
                    &[("input_json", input.to_string())],
                )
                .await?,
        )?;
        let appids = ids.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
        self.store_limit.wait().await;
        let prices = parse_prices(
            &self
                .get_query(
                    "https://store.steampowered.com/api/appdetails",
                    &[
                        ("appids", appids),
                        ("cc", cc.to_string()),
                        ("filters", "price_overview".to_string()),
                    ],
                )
                .await?,
        )?;
        Ok(merge_items(items, &prices))
    }

    async fn get_query(&self, url: &str, query: &[(&str, String)]) -> AppResult<String> {
        let r = self
            .http
            .get(url)
            .query(query)
            .send()
            .await?
            .error_for_status()?;
        Ok(r.text().await?)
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
    fn owned() {
        let g = parse_owned(&fx("steam_owned.json")).unwrap();
        assert_eq!(
            g,
            vec![
                OwnedGame {
                    appid: 292030,
                    name: "The Witcher 3: Wild Hunt".into()
                },
                OwnedGame {
                    appid: 620,
                    name: "Portal 2".into()
                }
            ]
        );
    }
    #[test]
    fn wishlist() {
        assert_eq!(
            parse_wishlist(&fx("steam_wishlist.json")).unwrap(),
            vec![1091500, 413150]
        );
    }
    #[test]
    fn game_details() {
        let d = parse_appdetails(&fx("steam_appdetails_game.json"), 292030)
            .unwrap()
            .unwrap();
        assert_eq!(d.dlc, vec![355880, 378648]);
        assert_eq!(d.kind, "game");
        assert_eq!(
            d.price.unwrap(),
            Price {
                currency: "BRL".into(),
                initial: 12999,
                final_: 2599,
                discount_percent: 80
            }
        );
    }
    #[test]
    fn dlc_details_no_dlc_field() {
        let d = parse_appdetails(&fx("steam_appdetails_dlc.json"), 378648)
            .unwrap()
            .unwrap();
        assert!(d.dlc.is_empty());
        assert_eq!(d.kind, "dlc");
        assert_eq!(d.parent, Some(292030));
    }
    #[test]
    fn failed_details_is_none() {
        assert!(
            parse_appdetails(&fx("steam_appdetails_fail.json"), 999999)
                .unwrap()
                .is_none()
        );
    }
    const ITEMS: &str = r#"{"response":{"store_items":[
        {"appid":620,"success":1,"name":"Portal 2","type":0,"best_purchase_option":{"final_price_in_cents":"679","original_price_in_cents":"3399","discount_pct":80}},
        {"appid":378648,"success":1,"name":"Blood and Wine","type":4,"related_items":{"parent_appid":292030}},
        {"appid":652960,"success":1,"name":"Deluxe Upgrade","type":4,"best_purchase_option":{"bundleid":4418,"purchase_option_name":"Deluxe Edition","final_price_in_cents":"6530","price_before_bundle_discount":"7098"}},
        {"appid":2956320,"success":1,"name":"Toolkit","type":4,"is_free":true},
        {"appid":1229370,"success":1,"name":"Soundtrack","type":11},
        {"appid":1697640,"success":1,"name":"Standard Edition","type":14},
        {"appid":999998,"success":1,"name":"Mystery","type":99},
        {"appid":999999,"success":2}
    ]}}"#;
    const PRICES: &str = r#"{"620":{"success":true,"data":{"price_overview":{"currency":"BRL","initial":3399,"final":679,"discount_percent":80}}},"378648":{"success":true,"data":[]},"652960":{"success":true,"data":[]}}"#;

    #[test]
    fn store_items_parse_kinds_free_and_skip_failures() {
        let items = parse_store_items(ITEMS).unwrap();
        let kinds: Vec<(u32, &str)> = items.iter().map(|i| (i.appid, i.kind.as_str())).collect();
        assert_eq!(
            kinds,
            vec![
                (620, "game"),
                (378648, "dlc"),
                (652960, "dlc"),
                (2956320, "dlc"),
                (1229370, "music"),
                (1697640, "edition"),
                (999998, "other")
            ]
        );
        assert!(items[3].is_free);
        assert!(!items[0].is_free);
        assert_eq!(items[1].parent, Some(292030));
        assert_eq!(items[0].parent, None);
    }

    #[test]
    fn descriptions_strip_bbcode_and_skip_failures() {
        let d = parse_descriptions(r#"{"response":{"store_items":[
            {"appid":10,"success":1,"full_description_bbcode":"[h2]Includes[/h2][list][*]Overrun[/list]"},
            {"appid":11,"success":1},
            {"appid":12,"success":2}
        ]}}"#)
        .unwrap();
        assert_eq!(d.len(), 2);
        assert!(d[&10].contains("Overrun") && !d[&10].contains('['));
        assert_eq!(d[&11], "");
    }

    #[test]
    fn old_cache_entries_without_parent_still_load() {
        let old = r#"{"appid":1,"name":"X","kind":"dlc","isFree":false,"dlc":[],"price":null,"headerImage":null}"#;
        let d: AppDetails = serde_json::from_str(old).unwrap();
        assert_eq!(d.parent, None);
    }

    #[test]
    fn prices_skip_apps_without_price() {
        let p = parse_prices(PRICES).unwrap();
        assert_eq!(p.len(), 1);
        assert_eq!(p[&620].final_, 679);
        assert_eq!(p[&620].currency, "BRL");
    }

    #[test]
    fn merge_uses_price_overview_only_never_a_bundle_price() {
        let out = merge_items(
            parse_store_items(ITEMS).unwrap(),
            &parse_prices(PRICES).unwrap(),
        );
        let by: HashMap<u32, &AppDetails> = out.iter().map(|d| (d.appid, d)).collect();
        assert_eq!(by[&620].price.as_ref().unwrap().final_, 679);
        assert_eq!(by[&620].name, "Portal 2");
        assert!(by[&378648].price.is_none());
        // 652960's best purchase option is a bundle (R$65,30): not the DLC's price.
        assert!(by[&652960].price.is_none());
    }

    #[test]
    fn items_without_price_overview_stay_unpriced() {
        let out = merge_items(parse_store_items(ITEMS).unwrap(), &HashMap::new());
        assert!(out.iter().all(|d| d.price.is_none()));
    }

    #[test]
    fn details_round_trip_through_cache_json() {
        let d = merge_items(
            parse_store_items(ITEMS).unwrap(),
            &parse_prices(PRICES).unwrap(),
        )
        .remove(0);
        let back: AppDetails = serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
        assert_eq!(back, d);
    }

    #[tokio::test]
    async fn items_details_reads_cache_and_not_listed_marks_without_network() {
        let db = Db::open_in_memory().unwrap();
        let d = merge_items(
            parse_store_items(ITEMS).unwrap(),
            &parse_prices(PRICES).unwrap(),
        )
        .remove(0);
        db.cache_put("item:620:br:brazilian", &serde_json::to_string(&d).unwrap())
            .unwrap();
        db.cache_put("item:999999:br:brazilian", NOT_LISTED)
            .unwrap();
        let mut seen = Vec::new();
        let out = Steam::new()
            .items_details(&db, &[620, 999999, 620], "br", "brazilian", 3600, |a, b| {
                seen.push((a, b))
            })
            .await
            .unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[&620], d);
        assert_eq!(seen, vec![(2, 2)]);
    }

    #[tokio::test]
    async fn items_details_with_no_ids_reports_no_progress() {
        let db = Db::open_in_memory().unwrap();
        let mut calls = 0;
        let out = Steam::new()
            .items_details(&db, &[], "br", "brazilian", 3600, |_, _| calls += 1)
            .await
            .unwrap();
        assert!(out.is_empty());
        assert_eq!(calls, 0);
    }

    /// Live check against the real Store (public app ids only). Run with `cargo test -- --ignored`.
    #[tokio::test]
    #[ignore]
    async fn live_batch_matches_store() {
        let db = Db::open_in_memory().unwrap();
        // Portal 2 (game, priced), Blood and Wine (DLC, no standalone price in BR),
        // a bundle-only Deluxe Upgrade, a soundtrack, and an id that does not exist.
        let ids = [620, 378648, 652960, 1229370, 4_000_000_000];
        let out = Steam::new()
            .items_details(&db, &ids, "br", "brazilian", 3600, |_, _| {})
            .await
            .unwrap();
        assert_eq!(out[&620].kind, "game");
        assert_eq!(out[&620].price.as_ref().unwrap().currency, "BRL");
        assert_eq!(out[&378648].kind, "dlc");
        assert!(out[&652960].price.is_none());
        assert_eq!(out[&1229370].kind, "music");
        assert!(!out.contains_key(&4_000_000_000));
        assert_eq!(
            db.cache_get("item:4000000000:br:brazilian", 3600)
                .unwrap()
                .as_deref(),
            Some(NOT_LISTED)
        );
    }

    #[test]
    fn empty_wishlist_has_no_items_field() {
        assert!(parse_wishlist(r#"{"response":{}}"#).unwrap().is_empty());
    }
}
