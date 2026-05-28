use anyhow::Result;
use tss_core::config::DeviceConfig;
use tss_core::model::{DeviceBackend, DisplayFrame};

use crate::rev_a::RevADevice;
use crate::simulated::SimulatedDevice;

pub trait DisplayDevice: Send {
    fn initialize(&mut self, config: &DeviceConfig) -> Result<()>;
    fn render(&mut self, frame: &DisplayFrame) -> Result<()>;
}

pub fn create_device(config: &DeviceConfig) -> Result<Box<dyn DisplayDevice>> {
    match config.backend {
        DeviceBackend::RevA => Ok(Box::new(RevADevice::open(config)?)),
        DeviceBackend::Simulated => Ok(Box::new(SimulatedDevice::new(
            config.simulation_output_path.clone(),
        ))),
    }
}

