use std::path::PathBuf;

use eframe::egui::{self, Align, Layout, RichText};
use tss_core::config::{config_path, AppConfig};
use tss_core::model::{DeviceBackend, DisplayOrientation, SourceKind};

fn main() -> eframe::Result {
    let config = AppConfig::load_or_create().unwrap_or_default();
    let native_options = eframe::NativeOptions::default();
    eframe::run_native(
        "Turing Smart Screen Settings",
        native_options,
        Box::new(move |_| Ok(Box::new(SettingsApp::from_config(config.clone())))),
    )
}

struct SettingsApp {
    config: AppConfig,
    browser_path_input: String,
    simulation_output_input: String,
    status_message: String,
}

impl SettingsApp {
    fn from_config(config: AppConfig) -> Self {
        Self {
            browser_path_input: config
                .render
                .browser_path
                .as_ref()
                .map(|path| path.display().to_string())
                .unwrap_or_default(),
            simulation_output_input: config.device.simulation_output_path.display().to_string(),
            config,
            status_message: "Changes will be picked up on next refresh.".to_owned(),
        }
    }

    fn reload(&mut self) {
        match AppConfig::load_or_create() {
            Ok(config) => *self = Self::from_config(config),
            Err(error) => {
                self.status_message = format!("Failed to reload config: {error:#}");
            }
        }
    }

    fn save(&mut self) {
        self.config.render.browser_path = normalized_optional_path(&self.browser_path_input);
        self.config.device.simulation_output_path = normalized_path_or_fallback(
            &self.simulation_output_input,
            self.config.device.simulation_output_path.clone(),
        );

        match self.config.save() {
            Ok(()) => {
                self.status_message = "Saved.".to_owned();
            }
            Err(error) => {
                self.status_message = format!("Failed to save config: {error:#}");
            }
        }
    }
}

impl eframe::App for SettingsApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("Turing Smart Screen");
            ui.label("Display Service settings.");
            if let Ok(path) = config_path() {
                ui.small(format!("Config file: {}", path.display()));
            }
            ui.separator();

            ui.heading("Source");
            egui::ComboBox::from_id_salt("source-kind")
                .selected_text(self.config.source.kind.to_string())
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.config.source.kind, SourceKind::Url, SourceKind::Url.to_string());
                    ui.selectable_value(
                        &mut self.config.source.kind,
                        SourceKind::LocalFile,
                        SourceKind::LocalFile.to_string(),
                    );
                });
            ui.label("URL or file://");
            ui.text_edit_singleline(&mut self.config.source.value);

            ui.separator();
            ui.heading("Rendering");
            ui.horizontal(|ui| {
                ui.label("Refresh interval (s)");
                ui.add(egui::DragValue::new(&mut self.config.render.refresh_interval_secs).range(1..=3600));
            });
            ui.horizontal(|ui| {
                ui.label("Page load delay (ms)");
                ui.add(egui::DragValue::new(&mut self.config.render.page_load_delay_ms).range(250..=30_000));
            });
            ui.label("Chromium executab;le path (optional)");
            ui.text_edit_singleline(&mut self.browser_path_input);

            ui.separator();
            ui.heading("Device");
            egui::ComboBox::from_id_salt("device-backend")
                .selected_text(self.config.device.backend.to_string())
                .show_ui(ui, |ui| {
                    ui.selectable_value(
                        &mut self.config.device.backend,
                        DeviceBackend::RevA,
                        DeviceBackend::RevA.to_string(),
                    );
                    ui.selectable_value(
                        &mut self.config.device.backend,
                        DeviceBackend::Simulated,
                        DeviceBackend::Simulated.to_string(),
                    );
                });

            ui.horizontal(|ui| {
                ui.label("Serial port");
                ui.text_edit_singleline(&mut self.config.device.serial_port);
            });
            ui.horizontal(|ui| {
                ui.label("Brightness (%)");
                ui.add(egui::Slider::new(
                    &mut self.config.device.brightness_percent,
                    0..=100,
                ));
            });
            ui.horizontal(|ui| {
                ui.label("Orientation");
                egui::ComboBox::from_id_salt("orientation")
                    .selected_text(self.config.device.orientation.to_string())
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut self.config.device.orientation,
                            DisplayOrientation::Portrait,
                            DisplayOrientation::Portrait.to_string(),
                        );
                        ui.selectable_value(
                            &mut self.config.device.orientation,
                            DisplayOrientation::Landscape,
                            DisplayOrientation::Landscape.to_string(),
                        );
                        ui.selectable_value(
                            &mut self.config.device.orientation,
                            DisplayOrientation::ReversePortrait,
                            DisplayOrientation::ReversePortrait.to_string(),
                        );
                        ui.selectable_value(
                            &mut self.config.device.orientation,
                            DisplayOrientation::ReverseLandscape,
                            DisplayOrientation::ReverseLandscape.to_string(),
                        );
                    });
            });
            ui.checkbox(&mut self.config.device.reset_on_startup, "Reset display on startup");

            if matches!(self.config.device.backend, DeviceBackend::Simulated) {
                ui.label("Simulation output image");
                ui.text_edit_singleline(&mut self.simulation_output_input);
            }

            ui.separator();
            ui.heading("Application");
            ui.checkbox(&mut self.config.app.start_on_login, "Start on login");

            ui.separator();
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                if ui.button("Save").clicked() {
                    self.save();
                }
                if ui.button("Reload").clicked() {
                    self.reload();
                }
            });

            ui.separator();
            ui.label(RichText::new(&self.status_message).strong());
        });
    }
}

fn normalized_optional_path(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(PathBuf::from(trimmed))
    }
}

fn normalized_path_or_fallback(raw: &str, fallback: PathBuf) -> PathBuf {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        fallback
    } else {
        PathBuf::from(trimmed)
    }
}
