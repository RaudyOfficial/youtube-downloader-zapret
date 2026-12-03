//! Платформенные вещи: корень проекта, папка загрузок, поиск yt-dlp/ffmpeg,
//! запрос прав администратора (Windows).

use std::path::{Path, PathBuf};
use std::process::Command;

pub fn root_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            if dir.join("zapret").exists() || dir.join("tools").exists() || dir.join("Cargo.toml").exists() {
                return dir.to_path_buf();
            }
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn download_dir() -> PathBuf {
    if let Some(d) = dirs::download_dir() {
        return d;
    }
    dirs::home_dir()
        .map(|h| h.join("Downloads"))
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn ytdlp_name() -> &'static str {
    if cfg!(windows) {
        "yt-dlp.exe"
    } else {
        "yt-dlp"
    }
}

pub fn find_ytdlp(root: &Path) -> Option<PathBuf> {
    let local = root.join("tools").join(ytdlp_name());
    if local.is_file() {
        return Some(local);
    }
    if command_works("yt-dlp") {
        return Some(PathBuf::from("yt-dlp"));
    }
    None
}

/// Возвращает (найден, каталог для --ffmpeg-location).
pub fn ffmpeg_info(root: &Path) -> (bool, Option<PathBuf>) {
    if cfg!(windows) {
        let system = PathBuf::from(r"C:\ffmpeg\bin");
        if system.join("ffmpeg.exe").is_file() {
            return (true, Some(system));
        }
        let local = root.join("tools").join("ffmpeg");
        if local.join("ffmpeg.exe").is_file() {
            return (true, Some(local));
        }
    } else {
        let local = root.join("tools").join("ffmpeg");
        if local.join("ffmpeg").is_file() {
            return (true, Some(local));
        }
    }
    if command_works("ffmpeg") {
        return (true, None);
    }
    (false, None)
}

fn command_works(name: &str) -> bool {
    Command::new(name)
        .arg("-version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[cfg(windows)]
pub fn is_admin() -> bool {
    unsafe { windows_sys::Win32::UI::Shell::IsUserAnAdmin() != 0 }
}

#[cfg(not(windows))]
pub fn is_admin() -> bool {
    true
}

/// Перезапускает текущий exe с правами администратора.
/// true — новый процесс запущен (текущему нужно выйти).
#[cfg(windows)]
pub fn elevate() -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;

    let exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(_) => return false,
    };
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));

    let verb: Vec<u16> = "runas\0".encode_utf16().collect();
    let file: Vec<u16> = exe.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let dir: Vec<u16> = cwd.as_os_str().encode_wide().chain(std::iter::once(0)).collect();

    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            dir.as_ptr(),
            1,
        )
    };
    (result as isize) > 32
}

#[cfg(not(windows))]
pub fn elevate() -> bool {
    false
}
