use std::io::{Read, Write};
use std::thread;
use std::time::Duration;

use anyhow::{anyhow, Context, Result};
use image::imageops::FilterType;
use serialport::{available_ports, FlowControl, SerialPort, SerialPortType};
use tss_core::config::DeviceConfig;
use tss_core::model::{DisplayFrame, DisplayOrientation, DisplaySize};

use crate::device::DisplayDevice;

const BAUD_RATE: u32 = 115_200;
const HELLO_RESPONSE_BYTES: usize = 6;
const RESET_DELAY: Duration = Duration::from_secs(5);
const SERIAL_TIMEOUT: Duration = Duration::from_secs(1);
const USB_SERIAL_NUMBER: &str = "USB35INCHIPSV2";
const USB_VID: u16 = 0x1a86;
const USB_PID: u16 = 0x5722;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum RevACommand {
    Reset = 101,
    Clear = 102,
    ScreenOff = 108,
    ScreenOn = 109,
    SetBrightness = 110,
    Hello = 69,
    SetOrientation = 121,
    DisplayBitmap = 197,
}

pub struct RevADevice {
    port_name: String,
    port: Box<dyn SerialPort>,
    orientation: DisplayOrientation,
    base_size: DisplaySize,
}

impl RevADevice {
    pub fn open(config: &DeviceConfig) -> Result<Self> {
        let port_name = if config.serial_port.eq_ignore_ascii_case("AUTO") {
            auto_detect_port()?.ok_or_else(|| anyhow!("Failed to auto-detect USB screen as serial device"))?
        } else {
            config.serial_port.clone()
        };

        let port = open_serial(&port_name)?;
        Ok(Self {
            port_name,
            port,
            orientation: config.orientation,
            base_size: DisplaySize::rev_a_native(),
        })
    }

    fn hello(&mut self) -> Result<()> {
        let packet = [RevACommand::Hello as u8; 6];
        self.write_all(&packet)?;
        let mut response = [0_u8; HELLO_RESPONSE_BYTES];
        let _ = self.port.read(&mut response);
        self.flush_input()?;
        Ok(())
    }

    fn reset(&mut self) -> Result<()> {
        let packet = pack_command(RevACommand::Reset, 0, 0, 0, 0);
        self.write_all(&packet)?;
        self.port.flush().context("reset packet did not flush")?;
        thread::sleep(RESET_DELAY);
        self.port = open_serial(&self.port_name)?;
        Ok(())
    }

    fn screen_on(&mut self) -> Result<()> {
        let packet = pack_command(RevACommand::ScreenOn, 0, 0, 0, 0);
        self.write_all(&packet)
    }

    fn set_brightness(&mut self, percent: u8) -> Result<()> {
        if percent > 100 {
            return Err(anyhow!("Invalid brightness percentage: {}", percent));
        }

        let absolute = 255_u8.saturating_sub(((percent as f32 / 100.0) * 255.0).round() as u8);
        let packet = pack_command(RevACommand::SetBrightness, absolute as u16, 0, 0, 0);
        self.write_all(&packet)
    }

    fn set_orientation(&mut self, orientation: DisplayOrientation) -> Result<()> {
        self.orientation = orientation;
        let size = self.orientation.rotated_size(self.base_size);
        let packet = pack_orientation_packet(self.orientation, size.width as u16, size.height as u16);
        self.write_all(&packet)
    }

    fn display_size(&self) -> DisplaySize {
        self.orientation.rotated_size(self.base_size)
    }

    fn send_bitmap(&mut self, frame: &DisplayFrame) -> Result<()> {
        let size = self.display_size();
        let image = if frame.width() == size.width && frame.height() == size.height {
            frame.clone()
        } else {
            image::imageops::resize(frame, size.width, size.height, FilterType::Triangle)
        };

        let x1 = image.width().saturating_sub(1) as u16;
        let y1 = image.height().saturating_sub(1) as u16;
        let command = pack_command(RevACommand::DisplayBitmap, 0, 0, x1, y1);
        self.write_all(&command)?;

        let rgb565 = rgba_to_rgb565_le(&image);
        let chunk_size = size.width as usize * 8;
        for chunk in rgb565.chunks(chunk_size) {
            self.write_all(chunk)?;
        }
        Ok(())
    }

    fn write_all(&mut self, data: &[u8]) -> Result<()> {
        self.port
            .write_all(data)
            .with_context(|| format!("Failed writing {} bytes to port: {}", data.len(), self.port_name))
    }

    fn flush_input(&mut self) -> Result<()> {
        self.port
            .clear(serialport::ClearBuffer::Input)
            .context("Could not clear serial input buffer")
    }
}

impl DisplayDevice for RevADevice {
    fn initialize(&mut self, config: &DeviceConfig) -> Result<()> {
        if config.reset_on_startup {
            self.reset()?;
        }
        self.hello()?;
        self.screen_on()?;
        self.set_brightness(config.brightness_percent)?;
        self.set_orientation(config.orientation)?;
        Ok(())
    }

    fn render(&mut self, frame: &DisplayFrame) -> Result<()> {
        self.send_bitmap(frame)
    }
}

fn open_serial(port_name: &str) -> Result<Box<dyn SerialPort>> {
    serialport::new(port_name, BAUD_RATE)
        .timeout(SERIAL_TIMEOUT)
        .flow_control(FlowControl::Hardware)
        .open()
        .with_context(|| format!("Failed opening serial port {}", port_name))
}

fn auto_detect_port() -> Result<Option<String>> {
    let ports = available_ports().context("Failed  enumerating serial ports")?;
    for port in ports {
        let matches = match &port.port_type {
            SerialPortType::UsbPort(info) => {
                info.serial_number.as_deref() == Some(USB_SERIAL_NUMBER)
                    || (info.vid == USB_VID && info.pid == USB_PID)
            }
            _ => false,
        };

        if matches {
            return Ok(Some(port.port_name));
        }
    }

    Ok(None)
}

pub fn pack_command(command: RevACommand, x: u16, y: u16, ex: u16, ey: u16) -> [u8; 6] {
    let mut buffer = [0_u8; 6];
    buffer[0] = (x >> 2) as u8;
    buffer[1] = (((x & 0x0003) << 6) | (y >> 4)) as u8;
    buffer[2] = (((y & 0x000f) << 4) | (ex >> 6)) as u8;
    buffer[3] = (((ex & 0x003f) << 2) | (ey >> 8)) as u8;
    buffer[4] = (ey & 0x00ff) as u8;
    buffer[5] = command as u8;
    buffer
}

pub fn pack_orientation_packet(orientation: DisplayOrientation, width: u16, height: u16) -> [u8; 16] {
    let mut buffer = [0_u8; 16];
    buffer[5] = RevACommand::SetOrientation as u8;
    buffer[6] = orientation.protocol_value() + 100;
    buffer[7] = (width >> 8) as u8;
    buffer[8] = (width & 0x00ff) as u8;
    buffer[9] = (height >> 8) as u8;
    buffer[10] = (height & 0x00ff) as u8;
    buffer
}

fn rgba_to_rgb565_le(frame: &DisplayFrame) -> Vec<u8> {
    let mut out = Vec::with_capacity((frame.width() * frame.height() * 2) as usize);
    for pixel in frame.pixels() {
        let [r, g, b, _a] = pixel.0;
        let value = ((u16::from(r) >> 3) << 11) | ((u16::from(g) >> 2) << 5) | (u16::from(b) >> 3);
        out.extend_from_slice(&value.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use tss_core::model::{REV_A_NATIVE_HEIGHT, REV_A_NATIVE_WIDTH};

    #[test]
    fn brightness_cmd_encoding() {
        // 25% -> absolute level 191 (0xBF)
        let packet = pack_command(RevACommand::SetBrightness, 0x00bf, 0, 0, 0);
        assert_eq!(packet, [0x2f, 0xc0, 0x00, 0x00, 0x00, 0x6e]);
    }

    #[test]
    fn orientation_packet_landscape() {
        let packet = pack_orientation_packet(DisplayOrientation::Landscape, REV_A_NATIVE_HEIGHT as u16, REV_A_NATIVE_WIDTH as u16);
        assert_eq!(
            packet,
            [0x00, 0x00, 0x00, 0x00, 0x00, 0x79, 0x66, 0x01, 0xe0, 0x01, 0x40, 0x00, 0x00, 0x00, 0x00, 0x00]
        );
    }

    #[test]
    fn rgb565_pure_colors() {
        let cases: &[([u8; 4], [u8; 2])] = &[
            ([255, 0, 0, 255], [0x00, 0xF8]), // red
            ([0, 255, 0, 255], [0xE0, 0x07]), // green
            ([0, 0, 255, 255], [0x1F, 0x00]), // blue
            ([255, 255, 255, 255], [0xFF, 0xFF]), // white
            ([0, 0, 0, 255], [0x00, 0x00]), // black
        ];

        for &(rgba, expected) in cases {
            let img = image::RgbaImage::from_pixel(1, 1, image::Rgba(rgba));
            assert_eq!(rgba_to_rgb565_le(&img), expected, "rgba={rgba:?}");
        }
    }

    #[test]
    fn rgb565_alpha_channel_ignored() {
        let opaque = image::RgbaImage::from_pixel(1, 1, image::Rgba([255, 0, 0, 255]));
        let transparent = image::RgbaImage::from_pixel(1, 1, image::Rgba([255, 0, 0, 0]));
        assert_eq!(rgba_to_rgb565_le(&opaque), rgba_to_rgb565_le(&transparent));
    }

    #[test]
    fn rgb565_pixel_order_matches_raster_order() {
        let mut img = image::RgbaImage::new(2, 1);
        img.put_pixel(0, 0, image::Rgba([255, 0, 0, 255]));
        img.put_pixel(1, 0, image::Rgba([0, 0, 255, 255]));
        assert_eq!(rgba_to_rgb565_le(&img), [0x00, 0xF8, 0x1F, 0x00]);
    }
}
