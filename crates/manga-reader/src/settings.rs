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
    #[serde(default)]
    pub feed_width: Option<String>,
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
