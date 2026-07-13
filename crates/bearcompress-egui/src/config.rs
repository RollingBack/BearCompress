use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AppConfig {
    pub language: String,
    pub tier: String,
    pub format: String,
    pub theme: String,
    /// Exclude system junk (Thumbs.db, .DS_Store, __pycache__, etc.) when compressing.
    #[serde(default)]
    pub exclude_junk: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            language: "zh".into(),
            tier: "auto".into(),
            format: "zst".into(),
            theme: "dark".into(),
            exclude_junk: false,
        }
    }
}

pub fn config_path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("BearCompress").join("settings.json"))
}

pub fn load() -> AppConfig {
    let Some(path) = config_path() else {
        return AppConfig::default();
    };
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save(cfg: &AppConfig) {
    let Some(path) = config_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(cfg) {
        let _ = fs::write(path, json);
    }
}
