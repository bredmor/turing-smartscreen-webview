use std::fmt;

use image::RgbaImage;
use serde::{Deserialize, Serialize};

pub const REV_A_NATIVE_WIDTH: u32 = 320;
pub const REV_A_NATIVE_HEIGHT: u32 = 480;

pub type DisplayFrame = RgbaImage;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    Url,
    LocalFile,
}

impl fmt::Display for SourceKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SourceKind::Url => write!(f, "URL"),
            SourceKind::LocalFile => write!(f, "Local file"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceBackend {
    RevA,
    Simulated,
}

impl fmt::Display for DeviceBackend {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DeviceBackend::RevA => write!(f, "Turing 3.5 rev-A (USB)"),
            DeviceBackend::Simulated => write!(f, "Simulated output"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DisplayOrientation {
    Portrait,
    Landscape,
    ReversePortrait,
    ReverseLandscape,
}

impl DisplayOrientation {
    pub fn protocol_value(self) -> u8 {
        match self {
            DisplayOrientation::Portrait => 0,
            DisplayOrientation::ReversePortrait => 1,
            DisplayOrientation::Landscape => 2,
            DisplayOrientation::ReverseLandscape => 3,
        }
    }

    pub fn rotated_size(self, base: DisplaySize) -> DisplaySize {
        match self {
            DisplayOrientation::Portrait | DisplayOrientation::ReversePortrait => base,
            DisplayOrientation::Landscape | DisplayOrientation::ReverseLandscape => DisplaySize {
                width: base.height,
                height: base.width,
            },
        }
    }
}

impl fmt::Display for DisplayOrientation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DisplayOrientation::Portrait => write!(f, "Portrait"),
            DisplayOrientation::Landscape => write!(f, "Landscape"),
            DisplayOrientation::ReversePortrait => write!(f, "Reverse portrait"),
            DisplayOrientation::ReverseLandscape => write!(f, "Reverse landscape"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DisplaySize {
    pub width: u32,
    pub height: u32,
}

impl DisplaySize {
    pub const fn rev_a_native() -> Self {
        Self {
            width: REV_A_NATIVE_WIDTH,
            height: REV_A_NATIVE_HEIGHT,
        }
    }
}

