use std::fs;
use std::path::PathBuf;

use anyhow::{Context, Result};
use tss_core::config::DeviceConfig;
use tss_core::model::DisplayFrame;

use crate::device::DisplayDevice;

pub struct SimulatedDevice {
    output_path: PathBuf,
}

impl SimulatedDevice {
    pub fn new(output_path: PathBuf) -> Self {
        Self { output_path }
    }
}

impl DisplayDevice for SimulatedDevice {
    fn initialize(&mut self, _config: &DeviceConfig) -> Result<()> {
        if let Some(parent) = self.output_path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("Failed to create output directory {} for simulated rendering device.", parent.display()))?;
        }
        Ok(())
    }

    fn render(&mut self, frame: &DisplayFrame) -> Result<()> {
        frame.save(&self.output_path).with_context(|| {
            format!(
                "Failed to save simulated frame to {}",
                self.output_path.display()
            )
        })?;
        Ok(())
    }
}

