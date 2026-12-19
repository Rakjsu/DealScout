use crate::{
    db::Db,
    error::{AppError, AppResult},
    ratelimit::RateLimiter,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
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
    }))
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
    }
    #[test]
    fn failed_details_is_none() {
        assert!(
            parse_appdetails(&fx("steam_appdetails_fail.json"), 999999)
                .unwrap()
                .is_none()
        );
    }
    #[test]
    fn empty_wishlist_has_no_items_field() {
        assert!(parse_wishlist(r#"{"response":{}}"#).unwrap().is_empty());
    }
}
