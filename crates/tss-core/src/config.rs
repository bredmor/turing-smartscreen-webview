use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use url::Url;

use crate::model::{DeviceBackend, DisplayOrientation, DisplaySize, SourceKind};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppConfig {
    pub source: SourceConfig,
    pub render: RenderConfig,
    pub device: DeviceConfig,
    pub app: AppBehaviorConfig,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceConfig {
    pub kind: SourceKind,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RenderConfig {
    pub refresh_interval_secs: u64,
    pub page_load_delay_ms: u64,
    pub browser_path: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceConfig {
    pub backend: DeviceBackend,
    pub serial_port: String,
    pub brightness_percent: u8,
    pub orientation: DisplayOrientation,
    pub reset_on_startup: bool,
    pub simulation_output_path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppBehaviorConfig {
    pub start_on_login: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        let config_dir = dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("turing-smartscreen-webview");
        Self {
            source: SourceConfig {
                kind: SourceKind::Url,
                value: "https://example.com".to_owned(),
            },
            render: RenderConfig {
                refresh_interval_secs: 15,
                page_load_delay_ms: 1_500,
                browser_path: None,
            },
            device: DeviceConfig {
                backend: DeviceBackend::Simulated,
                serial_port: "AUTO".to_owned(),
                brightness_percent: 20,
                orientation: DisplayOrientation::Portrait,
                reset_on_startup: true,
                simulation_output_path: config_dir.join("screencap.png"),
            },
            app: AppBehaviorConfig {
                start_on_login: false,
            },
        }
    }
}

impl AppConfig {
    pub fn load_or_create() -> Result<Self> {
        let path = config_path()?;
        if path.exists() {
            let raw = fs::read_to_string(&path)
                .with_context(|| format!("Failed to read config: {}", path.display()))?;
            let config = toml::from_str::<AppConfig>(&raw)
                .with_context(|| format!("Failed to parse config TOML: {}", path.display()))?;
            return Ok(config);
        }

        let config = Self::default();
        config.save()?;
        Ok(config)
    }

    pub fn save(&self) -> Result<()> {
        let path = config_path()?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("Failed creating config directory {}", parent.display()))?;
        }

        let raw = toml::to_string_pretty(self).context("Failed serializing app config")?;
        fs::write(&path, raw)
            .with_context(|| format!("Failed writing config: {}", path.display()))?;
        Ok(())
    }

    pub fn display_size(&self) -> DisplaySize {
        self.device.orientation.rotated_size(DisplaySize::rev_a_native())
    }
}

impl SourceConfig {
    pub fn resolved_url(&self) -> Result<Url> {
        match self.kind {
            SourceKind::Url => Url::parse(self.value.trim())
                .with_context(|| format!("Invalid URL '{}'", self.value)),
            SourceKind::LocalFile => {
                let path = resolve_local_path(self.value.trim())?;
                Url::from_file_path(&path).map_err(|_| anyhow!("Failed to convert '{}' to file:// URL", path.display()))
            }
        }
    }
}

pub fn config_path() -> Result<PathBuf> {
    let dir = dirs::config_dir().ok_or_else(|| anyhow!("Couldn't resolve config dir"))?;
    Ok(dir.join("turing-smartscreen-webview").join("config.toml"))
}

pub fn config_dir() -> Result<PathBuf> {
    let path = config_path()?;
    let parent = path
        .parent()
        .ok_or_else(|| anyhow!("Config path didn't have a parent directory"))?;
    Ok(parent.to_path_buf())
}

fn resolve_local_path(raw: &str) -> Result<PathBuf> {
    let path = Path::new(raw);
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .context("Failed to resolve CWD")?
            .join(path)
    };

    absolute
        .canonicalize()
        .with_context(|| format!("Failed to resolve local file '{}'", absolute.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url_source(value: &str) -> SourceConfig {
        SourceConfig { kind: SourceKind::Url, value: value.to_owned() }
    }

    fn file_source(value: &str) -> SourceConfig {
        SourceConfig { kind: SourceKind::LocalFile, value: value.to_owned() }
    }

    #[test]
    fn url_valid_https() {
        let url = url_source("https://example.com").resolved_url().unwrap();
        assert_eq!(url.scheme(), "https");
        assert_eq!(url.host_str(), Some("example.com"));
    }

    #[test]
    fn url_leading_trailing_whitespace_accepted() {
        assert!(url_source("  https://example.com  ").resolved_url().is_ok());
    }

    #[test]
    fn url_invalid_string_returns_error() {
        assert!(url_source("not a url").resolved_url().is_err());
    }

    #[test]
    fn url_empty_string_returns_error() {
        assert!(url_source("").resolved_url().is_err());
    }

    #[test]
    fn local_file_absolute_existing_path() {
        let path = std::env::temp_dir().join("tss_test_resolved_url.html");
        std::fs::write(&path, b"").unwrap();

        let url = file_source(&path.to_string_lossy()).resolved_url().unwrap();
        assert_eq!(url.scheme(), "file");
        assert!(url.path().ends_with("tss_test_resolved_url.html"));

        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn local_file_nonexistent_returns_error() {
        assert!(file_source("/nonexistent/path/to/tss_test.html").resolved_url().is_err());
    }
}

