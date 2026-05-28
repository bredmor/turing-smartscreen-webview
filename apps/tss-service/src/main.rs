mod autostart;

use std::fs::{self, OpenOptions};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use crossbeam_channel::{unbounded, Receiver, RecvTimeoutError};
use fs2::FileExt;
use tao::event::Event;
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};
use tss_core::config::{config_dir, AppConfig};
use tss_device::{create_device, DisplayDevice};
use tss_render::ChromiumRenderer;

#[derive(Debug, Clone)]
enum UserEvent {
    Menu(MenuEvent),
}

#[derive(Debug, Clone, Copy)]
enum WorkerCommand {
    RefreshNow,
    Exit,
}

struct Controller {
    renderer: ChromiumRenderer,
    device: Box<dyn DisplayDevice>,
    config: AppConfig,
}

impl Controller {
    fn build(config: AppConfig) -> Result<Self> {
        let renderer = ChromiumRenderer::discover(&config.render)?;
        let mut device = create_device(&config.device)?;
        device.initialize(&config.device)?;
        Ok(Self {
            renderer,
            device,
            config,
        })
    }

    fn tick(&mut self) -> Result<()> {
        let frame = self.renderer.render(&self.config)?;
        self.device.render(&frame)?;
        Ok(())
    }
}

struct SingleInstanceGuard {
    _file: fs::File,
}

impl SingleInstanceGuard {
    fn acquire() -> Result<Self> {
        let dir = config_dir()?;
        fs::create_dir_all(&dir)
            .with_context(|| format!("Failed to create config dir {}", dir.display()))?;
        let lock_path = dir.join("service.lock");
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .open(&lock_path)
            .with_context(|| format!("Failed to open lock file {}", lock_path.display()))?;

        file.try_lock_exclusive()
            .with_context(|| format!("Service instance already running, could not acquire lock ({})", lock_path.display()))?;

        Ok(Self { _file: file })
    }
}

struct TrayState {
    _tray: TrayIcon,
    settings_id: MenuId,
    refresh_id: MenuId,
    quit_id: MenuId,
}

fn main() -> Result<()> {
    let _instance = SingleInstanceGuard::acquire()?;
    let (worker_tx, worker_rx) = unbounded();
    thread::spawn(move || {
        if let Err(error) = worker_loop(worker_rx) {
            eprintln!("Background worker exited. Error: {error:#}");
        }
    });

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    MenuEvent::set_event_handler(Some(move |event| {
        let _ = proxy.send_event(UserEvent::Menu(event));
    }));

    let tray = build_tray()?;

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;

        match event {
            Event::UserEvent(UserEvent::Menu(menu_event)) => {
                if menu_event.id == tray.settings_id {
                    if let Err(error) = open_settings_app() {
                        eprintln!("Failed to open settings app: {error:#}");
                    }
                } else if menu_event.id == tray.refresh_id {
                    let _ = worker_tx.send(WorkerCommand::RefreshNow);
                } else if menu_event.id == tray.quit_id {
                    let _ = worker_tx.send(WorkerCommand::Exit);
                    *control_flow = ControlFlow::Exit;
                }
            }
            _ => {}
        }
    });
}

fn worker_loop(worker_rx: Receiver<WorkerCommand>) -> Result<()> {
    let mut current_config: Option<AppConfig> = None;
    let mut controller: Option<Controller> = None;
    let mut next_tick = Instant::now();
    let mut shutting_down = false;

    while !shutting_down {
        match worker_rx.recv_timeout(Duration::from_millis(250)) {
            Ok(WorkerCommand::RefreshNow) => {
                next_tick = Instant::now();
            }
            Ok(WorkerCommand::Exit) => {
                shutting_down = true;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                shutting_down = true;
            }
        }

        let config = match AppConfig::load_or_create() {
            Ok(config) => config,
            Err(error) => {
                eprintln!("Failed to load config: {error:#}");
                continue;
            }
        };

        if current_config.as_ref() != Some(&config) {
            if let Err(error) = autostart::sync_start_on_login(config.app.start_on_login) {
                eprintln!("Failed to sync start-on-login: {error:#}");
            }

            drop(controller.take());

            match Controller::build(config.clone()) {
                Ok(new_controller) => {
                    controller = Some(new_controller);
                }
                Err(error) => {
                    eprintln!("Failed to rebuild controller: {error:#}");
                }
            }

            current_config = Some(config);
            next_tick = Instant::now();
        }

        let interval_secs = current_config
            .as_ref()
            .map(|config| config.render.refresh_interval_secs.max(1))
            .unwrap_or(15);

        if Instant::now() >= next_tick {
            if controller.is_none() {
                if let Some(config) = current_config.clone() {
                    match Controller::build(config) {
                        Ok(new_controller) => controller = Some(new_controller),
                        Err(error) => eprintln!("Controller retry failed: {error:#}"),
                    }
                }
            }

            let tick_failed = if let Some(ctrl) = controller.as_mut() {
                if let Err(error) = ctrl.tick() {
                    eprintln!("Render tick failed: {error:#}");
                    true
                } else {
                    false
                }
            } else {
                false
            };
            if tick_failed {
                controller = None;
            }

            next_tick = Instant::now() + Duration::from_secs(interval_secs);
        }
    }

    Ok(())
}

fn build_tray() -> Result<TrayState> {
    let menu = Menu::new();
    let settings_item = MenuItem::new("Settings", true, None);
    let refresh_item = MenuItem::new("Refresh now", true, None);
    let quit_item = MenuItem::new("Exit", true, None);
    menu.append_items(&[&settings_item, &refresh_item, &quit_item])
        .context("Failed to append tray menu items")?;

    let tray_icon = TrayIconBuilder::new()
        .with_tooltip("Turing Smart Screen")
        .with_menu(Box::new(menu))
        .with_icon(app_icon()?)
        .build()
        .context("Failed to build tray icon")?;

    Ok(TrayState {
        _tray: tray_icon,
        settings_id: settings_item.id().clone(),
        refresh_id: refresh_item.id().clone(),
        quit_id: quit_item.id().clone(),
    })
}

fn app_icon() -> Result<Icon> {
    let width = 32_u32;
    let height = 32_u32;
    let rgba = vec![0xff_u8; (width * height * 4) as usize];

    Icon::from_rgba(rgba, width, height)
        .map_err(|error| anyhow::anyhow!("Failed to create tray icon bitmap: {error}"))
}

fn open_settings_app() -> Result<()> {
    let current_exe = std::env::current_exe().context("Failed to resolve executable path")?;
    let executable_dir = current_exe
        .parent()
        .context("Couldn't find executable containment dir")?;
    let executable_name = if cfg!(windows) {
        "tss-settings.exe"
    } else {
        "tss-settings"
    };

    let settings_path = executable_dir.join(executable_name);
    std::process::Command::new(&settings_path)
        .spawn()
        .with_context(|| format!("Failed to launch {}", settings_path.display()))?;
    Ok(())
}
