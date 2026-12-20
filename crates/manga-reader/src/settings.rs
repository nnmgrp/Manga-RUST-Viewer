use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use wasm_bindgen::JsValue;

const STORAGE_KEY: &str = "mrv:settings:v1";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredSettings {
    #[serde(default)]
    pub theme: Option<String>,
    #[serde(default)]
    pub fit: Option<String>,
    #[serde(default, rename = "seriesDirections", alias = "series_directions")]
    pub series_directions: HashMap<String, String>,
    #[serde(default)]
    pub comments_layout: Option<String>,
    #[serde(default)]
    pub comments_open: Option<bool>,
    #[serde(default)]
    pub comments_tab: Option<String>,
    #[serde(default)]
    pub chrome: Option<String>,
    #[serde(default)]
    pub progress: Option<String>,
    #[serde(default)]
    pub stage_bg: Option<String>,
    #[serde(default)]
    pub stage_bg_alpha: Option<u8>,
    #[serde(default)]
    pub page_brightness: Option<u8>,
    #[serde(default, rename = "pageSepia")]
    pub page_sepia: Option<u8>,
    #[serde(default)]
    pub feed_width: Option<String>,
    #[serde(default, rename = "autoTabletSpread")]
    pub auto_tablet_spread: Option<bool>,
}

pub fn load() -> StoredSettings {
    let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) else {
        return StoredSettings::default();
    };
    let Ok(Some(raw)) = storage.get_item(STORAGE_KEY) else {
        return StoredSettings::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn save(settings: &StoredSettings) {
    let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) else {
        return;
    };
    if let Ok(raw) = serde_json::to_string(settings) {
        let _: Result<(), JsValue> = storage.set_item(STORAGE_KEY, &raw);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_v020_json_deserializes_with_defaults() {
        let raw = r#"{"theme":"dark","fit":"height"}"#;
        let parsed: StoredSettings = serde_json::from_str(raw).expect("parse legacy settings");
        assert_eq!(parsed.theme.as_deref(), Some("dark"));
        assert_eq!(parsed.fit.as_deref(), Some("height"));
        assert!(parsed.series_directions.is_empty());
        assert_eq!(parsed.progress, None);
        assert_eq!(parsed.stage_bg, None);
        assert_eq!(parsed.stage_bg_alpha, None);
        assert_eq!(parsed.page_brightness, None);
        assert_eq!(parsed.page_sepia, None);
        assert_eq!(parsed.feed_width, None);
        assert_eq!(parsed.auto_tablet_spread, None);
    }

    #[test]
    fn new_camel_case_and_alias_fields_deserialize() {
        let raw = r#"{
            "theme": "sepia",
            "progress": "top",
            "stageBg": "preset:midnight",
            "stageBgAlpha": 45,
            "pageBrightness": 90,
            "pageSepia": 25,
            "feedWidth": "narrow",
            "autoTabletSpread": false,
            "seriesDirections": { "s1": "ltr" }
        }"#;
        let parsed: StoredSettings = serde_json::from_str(raw).expect("parse new settings");
        assert_eq!(parsed.progress.as_deref(), Some("top"));
        assert_eq!(parsed.stage_bg.as_deref(), Some("preset:midnight"));
        assert_eq!(parsed.stage_bg_alpha, Some(45));
        assert_eq!(parsed.page_brightness, Some(90));
        assert_eq!(parsed.page_sepia, Some(25));
        assert_eq!(parsed.feed_width.as_deref(), Some("narrow"));
        assert_eq!(parsed.auto_tablet_spread, Some(false));
        assert_eq!(
            parsed.series_directions.get("s1").map(String::as_str),
            Some("ltr")
        );

        let alias_raw = r#"{"series_directions":{"s2":"rtl"}}"#;
        let alias_parsed: StoredSettings =
            serde_json::from_str(alias_raw).expect("parse snake_case alias");
        assert_eq!(
            alias_parsed.series_directions.get("s2").map(String::as_str),
            Some("rtl")
        );
    }
}
