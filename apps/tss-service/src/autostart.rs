use std::env;
use std::fs;
use anyhow::{Context, Result};

pub fn sync_start_on_login(enabled: bool) -> Result<()> {
    #[cfg(target_os = "linux")]
    {
        sync_linux(enabled)?;
    }

    #[cfg(target_os = "windows")]
    {
        sync_windows(enabled)?;
    }

    Ok(())
}

#[cfg(target_os = "linux")]
fn sync_linux(enabled: bool) -> Result<()> {
    let autostart_dir = dirs::config_dir()
        .context("Linux config directory not found")?
        .join("autostart");
    fs::create_dir_all(&autostart_dir)
        .with_context(|| format!("Failed to create {}", autostart_dir.display()))?;

    let desktop_file = autostart_dir.join("turing-smartscreen-webview.desktop");
    if !enabled {
        if desktop_file.exists() {
            fs::remove_file(&desktop_file)
                .with_context(|| format!("Failed to remove {}", desktop_file.display()))?;
        }
        return Ok(());
    }

    let exe = env::current_exe().context("Failed to resolve service exe")?;
    let desktop_entry = format!(
        "[Desktop Entry]\nType=Application\nVersion=1.0\nName=Turing Smart Screen\nExec=\"{}\"\nX-GNOME-Autostart-enabled=true\nTerminal=false\n",
        exe.display()
    );

    fs::write(&desktop_file, desktop_entry)
        .with_context(|| format!("failed to write {}", desktop_file.display()))?;
    Ok(())
}

#[cfg(target_os = "windows")]
fn sync_windows(enabled: bool) -> Result<()> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    const KEY_PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const VALUE_NAME: &str = "TuringSmartScreenWebview";

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu
        .create_subkey(KEY_PATH)
        .with_context(|| format!("Couldn't open registry key {}", KEY_PATH))?;

    if enabled {
        let exe = env::current_exe().context("Couldn't find service exe")?;
        key.set_value(VALUE_NAME, &format!("\"{}\"", exe.display()))
            .context("Failed to create Run val in registry")?;
    } else {
        let _ = key.delete_value(VALUE_NAME);
    }

    Ok(())
}
