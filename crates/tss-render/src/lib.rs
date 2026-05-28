use std::path::PathBuf;
#[cfg(target_os = "windows")]
use std::path::Path;
use std::process::Command;

use anyhow::{anyhow, Context, Result};
use image::imageops::FilterType;
use tss_core::config::{AppConfig, RenderConfig};
use tss_core::model::DisplayFrame;

pub struct ChromiumRenderer {
    browser_binary: PathBuf,
}

impl ChromiumRenderer {
    pub fn discover(config: &RenderConfig) -> Result<Self> {
        let browser_binary = if let Some(path) = &config.browser_path {
            path.clone()
        } else {
            discover_browser_binary()?
        };

        Ok(Self { browser_binary })
    }

    pub fn render(&self, config: &AppConfig) -> Result<DisplayFrame> {
        let target_url = config.source.resolved_url()?;
        let output_dir = tempfile::tempdir().context("Failed to create renderer temp dir")?;
        let screenshot = output_dir.path().join("frame.png");
        let profile_dir = output_dir.path().join("profile");
        let size = config.display_size();

        std::fs::create_dir_all(&profile_dir)
            .with_context(|| format!("Failed to create temporary browser profile at {}", profile_dir.display()))?;

        let mut command = Command::new(&self.browser_binary);
        command
            .arg("--headless=new")
            .arg("--disable-gpu")
            .arg("--hide-scrollbars")
            .arg("--mute-audio")
            .arg("--no-first-run")
            .arg("--no-default-browser-check")
            .arg("--disable-application-cache")
            .arg("--disable-cache")
            .arg("--disk-cache-size=0")
            .arg("--disable-extensions")
            .arg("--disable-sync")
            .arg("--run-all-compositor-stages-before-draw")
            .arg("--force-device-scale-factor=1")
            .arg(format!("--user-data-dir={}", profile_dir.display()))
            .arg(format!(
                "--window-size={},{}",
                size.width, size.height
            ))
            .arg(format!(
                "--virtual-time-budget={}",
                config.render.page_load_delay_ms
            ))
            .arg(format!("--screenshot={}", screenshot.display()));

        if matches!(config.source.kind, tss_core::model::SourceKind::LocalFile) {
            command.arg("--allow-file-access-from-files");
        }

        command.arg(target_url.as_str());

        let output = command
            .output()
            .with_context(|| format!("Failed to launch browser executable {}", self.browser_binary.display()))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(anyhow!(
                "Browser render failed with status {}: {}",
                output.status,
                stderr.trim()
            ));
        }

        let image = image::open(&screenshot)
            .with_context(|| format!("Failed to read rendered screenshot {}", screenshot.display()))?
            .into_rgba8();

        if image.width() == size.width && image.height() == size.height {
            return Ok(image);
        }

        Ok(image::imageops::resize(
            &image,
            size.width,
            size.height,
            FilterType::Triangle,
        ))
    }
}

fn discover_browser_binary() -> Result<PathBuf> {
    #[cfg(not(target_os = "windows"))]
    let candidates: &[&str] = &[
        "chromium",
        "chromium-browser",
        "google-chrome",
        "google-chrome-stable",
        "microsoft-edge",
        "msedge",
    ];

    #[cfg(target_os = "windows")]
    let candidates: &[&str] = &[
        "chromium",
        "chromium-browser",
        "google-chrome",
        "google-chrome-stable",
        "microsoft-edge",
        "msedge",
        "chrome",
        "msedge.exe",
        "chrome.exe",
    ];

    for candidate in candidates {
        if let Ok(path) = which::which(candidate) {
            return Ok(path);
        }
    }

    #[cfg(target_os = "windows")]
    for path in windows_browser_candidates() {
        if path.exists() {
            return Ok(path);
        }
    }

    Err(anyhow!(
        "Could not find a Chromium/Chrome browser automatically. Please set render.browser_path explicitly."
    ))
}

#[cfg(target_os = "windows")]
fn windows_browser_candidates() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(program_files) = std::env::var_os("ProgramFiles") {
        roots.push(PathBuf::from(program_files));
    }
    if let Some(program_files_x86) = std::env::var_os("ProgramFiles(x86)") {
        roots.push(PathBuf::from(program_files_x86));
    }

    let suffixes = [
        Path::new("Google/Chrome/Application/chrome.exe"),
        Path::new("Microsoft/Edge/Application/msedge.exe"),
    ];

    let mut results = Vec::new();
    for root in roots {
        for suffix in suffixes {
            results.push(root.join(suffix));
        }
    }
    results
}
