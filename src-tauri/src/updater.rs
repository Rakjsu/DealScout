//! Self-update from GitHub Releases (item 74). The check itself runs in the UI (plugin-updater's
//! JS API); this module decides whether the updater is configured at all. While `tauri.conf.json`
//! still holds the placeholder public key the plugin is not even registered, so nothing can fail.

/// The value kept in `plugins.updater.pubkey` until the owner generates the real key pair.
pub const PUBKEY_PLACEHOLDER: &str = "REPLACE_WITH_DEALSCOUT_UPDATER_PUBKEY";

/// True when `pubkey` looks like a real key (not empty, not the placeholder).
pub fn is_configured(pubkey: Option<&str>) -> bool {
    pubkey.is_some_and(|k| {
        let k = k.trim();
        !k.is_empty() && k != PUBKEY_PLACEHOLDER
    })
}

/// Reads the updater public key out of the app config.
pub fn configured_pubkey(config: &tauri::Config) -> Option<String> {
    config
        .plugins
        .0
        .get("updater")
        .and_then(|v| v.get("pubkey"))
        .and_then(|v| v.as_str())
        .map(str::to_owned)
}

/// Whether the UI should look for updates. Managed state, set once at start.
pub struct UpdaterEnabled(pub bool);

#[tauri::command]
pub fn updater_enabled(state: tauri::State<'_, UpdaterEnabled>) -> bool {
    state.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholder_and_empty_are_not_configured() {
        assert!(!is_configured(None));
        assert!(!is_configured(Some("")));
        assert!(!is_configured(Some("   ")));
        assert!(!is_configured(Some(PUBKEY_PLACEHOLDER)));
        assert!(!is_configured(Some(&format!(" {PUBKEY_PLACEHOLDER}\n"))));
    }

    #[test]
    fn a_real_key_is_configured() {
        assert!(is_configured(Some("dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWdu")));
    }

    #[test]
    fn the_shipped_config_still_has_the_placeholder_or_a_key() {
        let raw = include_str!("../tauri.conf.json");
        let v: serde_json::Value = serde_json::from_str(raw).unwrap();
        let key = v["plugins"]["updater"]["pubkey"].as_str().unwrap();
        assert!(!key.is_empty());
        assert_eq!(v["plugins"]["updater"]["windows"]["installMode"], "passive");
        assert!(
            v["bundle"].get("createUpdaterArtifacts").is_none(),
            "local builds must not need the private key"
        );
    }
}
