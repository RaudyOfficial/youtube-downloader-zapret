//! Управление zapret (только Windows): запуск ALT11 и остановка winws2.exe.

use std::path::Path;
use std::time::{Duration, Instant};

pub fn supported() -> bool {
    cfg!(windows)
}

#[cfg(windows)]
pub fn is_running() -> bool {
    use std::os::windows::process::CommandExt;
    match std::process::Command::new("tasklist")
        .args(["/FI", "IMAGENAME eq winws2.exe", "/NH"])
        .creation_flags(0x0800_0000)
        .output()
    {
        Ok(out) => String::from_utf8_lossy(&out.stdout)
            .to_ascii_lowercase()
            .contains("winws2.exe"),
        Err(_) => false,
    }
}

#[cfg(not(windows))]
pub fn is_running() -> bool {
    false
}

#[cfg(windows)]
pub fn start(bat: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    std::process::Command::new("cmd")
        .arg("/C")
        .arg(bat)
        .creation_flags(0x0800_0000)
        .spawn()
        .map_err(|e| format!("не удалось запустить zapret: {e}"))?;

    let deadline = Instant::now() + Duration::from_secs(30);
    while Instant::now() < deadline {
        if is_running() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(400));
    }
    Err("не удалось дождаться winws2.exe".to_string())
}

#[cfg(not(windows))]
pub fn start(_bat: &Path) -> Result<(), String> {
    Err("zapret поддерживается только на Windows".to_string())
}

#[cfg(windows)]
pub fn stop() {
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new("taskkill")
        .args(["/IM", "winws2.exe", "/F"])
        .creation_flags(0x0800_0000)
        .output();
}

#[cfg(not(windows))]
pub fn stop() {}
