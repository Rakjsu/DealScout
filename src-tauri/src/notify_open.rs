//! Clicking a notification brings the window to the front on the right place. The frontend puts
//! the target in the notification's `extra`; the click comes back here, where it is validated
//! (the payload is data from outside the code, so it is checked against an allowlist).

use serde::Serialize;
use serde_json::Value;
use std::sync::Mutex;

/// Tabs a notification may open (Settings: the "update available" one, item 74).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Tab {
    #[serde(rename = "deals")]
    Deals,
    #[serde(rename = "wishlist")]
    Wishlist,
    #[serde(rename = "missingDlcs")]
    MissingDlcs,
    #[serde(rename = "offers")]
    Offers,
    #[serde(rename = "settings")]
    Settings,
}

/// Where to go after the click. An empty target just shows the window.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct OpenTarget {
    pub tab: Option<Tab>,
    pub appid: Option<u32>,
}

/// The last click, kept until the UI takes it (the click can arrive before the UI listens).
#[derive(Default)]
pub struct PendingOpen(pub Mutex<Option<OpenTarget>>);

/// Reads `{ tab, appid }` from a notification's extra. Anything unexpected is dropped: an unknown
/// tab, an appid that is not an integer in 1..=u32::MAX, or a payload that is not an object. An
/// appid without a valid tab is dropped too.
pub fn parse_open_target(extra: &Value) -> OpenTarget {
    let Some(obj) = extra.as_object() else {
        return OpenTarget::default();
    };
    let tab = match obj.get("tab").and_then(Value::as_str) {
        Some("deals") => Some(Tab::Deals),
        Some("wishlist") => Some(Tab::Wishlist),
        Some("missingDlcs") => Some(Tab::MissingDlcs),
        Some("offers") => Some(Tab::Offers),
        Some("settings") => Some(Tab::Settings),
        _ => None,
    };
    if tab.is_none() {
        return OpenTarget::default();
    }
    let appid = obj
        .get("appid")
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .filter(|&n| n > 0);
    OpenTarget { tab, appid }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn accepts_each_allowed_tab() {
        for (name, tab) in [
            ("deals", Tab::Deals),
            ("wishlist", Tab::Wishlist),
            ("missingDlcs", Tab::MissingDlcs),
            ("offers", Tab::Offers),
            ("settings", Tab::Settings),
        ] {
            let t = parse_open_target(&json!({ "tab": name }));
            assert_eq!(
                t,
                OpenTarget {
                    tab: Some(tab),
                    appid: None
                }
            );
        }
    }

    #[test]
    fn keeps_a_valid_appid() {
        let t = parse_open_target(&json!({ "tab": "offers", "appid": 220 }));
        assert_eq!(
            t,
            OpenTarget {
                tab: Some(Tab::Offers),
                appid: Some(220)
            }
        );
        let max = parse_open_target(&json!({ "tab": "offers", "appid": u32::MAX }));
        assert_eq!(max.appid, Some(u32::MAX));
    }

    #[test]
    fn rejects_unknown_tabs() {
        for tab in [
            json!("Settings"),
            json!("Offers"),
            json!(""),
            json!(3),
            json!(null),
            json!(["offers"]),
        ] {
            let t = parse_open_target(&json!({ "tab": tab, "appid": 220 }));
            assert_eq!(t, OpenTarget::default(), "{tab}");
        }
    }

    #[test]
    fn rejects_bad_appids_but_keeps_the_tab() {
        for appid in [
            json!(-1),
            json!(0),
            json!(1.5),
            json!(220.0),
            json!(u64::from(u32::MAX) + 1),
            json!(u64::MAX),
            json!("220"),
            json!(null),
            json!([220]),
        ] {
            let t = parse_open_target(&json!({ "tab": "offers", "appid": appid }));
            assert_eq!(
                t,
                OpenTarget {
                    tab: Some(Tab::Offers),
                    appid: None
                },
                "{appid}"
            );
        }
    }

    #[test]
    fn rejects_non_objects_and_missing_tab() {
        for v in [
            json!(null),
            json!("offers"),
            json!(7),
            json!([]),
            json!([{"tab": "offers"}]),
            json!({}),
        ] {
            assert_eq!(parse_open_target(&v), OpenTarget::default(), "{v}");
        }
        assert_eq!(
            parse_open_target(&json!({ "appid": 220 })),
            OpenTarget::default()
        );
    }

    #[test]
    fn serializes_for_the_frontend() {
        let t = OpenTarget {
            tab: Some(Tab::MissingDlcs),
            appid: Some(5),
        };
        assert_eq!(
            serde_json::to_value(t).unwrap(),
            json!({ "tab": "missingDlcs", "appid": 5 })
        );
        assert_eq!(
            serde_json::to_value(OpenTarget::default()).unwrap(),
            json!({ "tab": null, "appid": null })
        );
    }
}
