use crate::error::AppResult;
use crate::models::LaunchProfile;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    pub runtime: RuntimeConfig,
    pub default_device_serial: Option<String>,
    pub devices: BTreeMap<String, DeviceConfig>,
    pub favorites: Vec<FavoriteAppKey>,
    pub layouts: Vec<LayoutConfig>,
    pub defaults: LaunchProfile,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            runtime: RuntimeConfig::default(),
            default_device_serial: None,
            devices: BTreeMap::new(),
            favorites: Vec::new(),
            layouts: Vec::new(),
            defaults: LaunchProfile::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeConfig {
    pub adb_path: String,
    pub scrcpy_path: String,
    #[serde(default = "default_aapt_path")]
    pub aapt_path: String,
}

impl Default for RuntimeConfig {
    fn default() -> Self {
        Self {
            adb_path: r"D:\tool\scrcpy-win64-v4.0\adb.exe".to_string(),
            scrcpy_path: r"D:\tool\scrcpy-win64-v4.0\scrcpy.exe".to_string(),
            aapt_path: default_aapt_path(),
        }
    }
}

fn default_aapt_path() -> String {
    std::env::var("LOCALAPPDATA")
        .map(|local| {
            PathBuf::from(local)
                .join("Android")
                .join("Sdk")
                .join("build-tools")
                .join("35.0.0")
                .join("aapt.exe")
                .to_string_lossy()
                .to_string()
        })
        .unwrap_or_else(|_| "aapt.exe".to_string())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct DeviceConfig {
    pub display_name: String,
    pub apps: BTreeMap<String, CachedAppConfig>,
    #[serde(default)]
    pub app_order: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CachedAppConfig {
    pub label: String,
    pub alias: Option<String>,
    pub package_name: String,
    pub activity_name: String,
    pub favorite: bool,
    pub icon_cache_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FavoriteAppKey {
    pub device_serial: String,
    pub package_name: String,
    pub activity_name: String,
}

impl FavoriteAppKey {
    pub fn stable_key(&self) -> String {
        format!(
            "{}|{}|{}",
            self.device_serial, self.package_name, self.activity_name
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LayoutConfig {
    pub id: String,
    pub name: String,
    pub items: Vec<LayoutItemConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LayoutItemConfig {
    pub device_serial: String,
    pub package_name: String,
    pub activity_name: String,
    pub title: String,
    pub profile: LaunchProfile,
}

pub struct ConfigStore {
    path: PathBuf,
}

impl ConfigStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn load(&self) -> AppResult<AppConfig> {
        if !self.path.exists() {
            let config = AppConfig::default();
            self.save(&config)?;
            return Ok(config);
        }

        let data = fs::read_to_string(&self.path)?;
        Ok(serde_json::from_str(&data)?)
    }

    pub fn save(&self, config: &AppConfig) -> AppResult<()> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }

        let data = serde_json::to_string_pretty(config)?;
        fs::write(&self.path, data)?;
        Ok(())
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}
