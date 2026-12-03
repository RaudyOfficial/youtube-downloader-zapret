//! Платформенные вещи Windows: корень проекта, папка загрузок,
//! поиск yt-dlp/ffmpeg и запрос прав администратора.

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

pub fn find_ytdlp(root: &Path) -> Option<PathBuf> {
    let local = root.join("tools").join("yt-dlp.exe");
    if local.is_file() {
        return Some(local);
    }
    if command_works("yt-dlp", "--version") {
        return Some(PathBuf::from("yt-dlp"));
    }
    None
}

/// Возвращает (найден, каталог для --ffmpeg-location).
pub fn ffmpeg_info(root: &Path) -> (bool, Option<PathBuf>) {
    let system = PathBuf::from(r"C:\ffmpeg\bin");
    if system.join("ffmpeg.exe").is_file() {
        return (true, Some(system));
    }
    let local = root.join("tools").join("ffmpeg");
    if local.join("ffmpeg.exe").is_file() {
        return (true, Some(local));
    }
    if command_works("ffmpeg", "-version") {
        return (true, None);
    }
    (false, None)
}

fn command_works(name: &str, version_arg: &str) -> bool {
    Command::new(name)
        .arg(version_arg)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

pub fn is_admin() -> bool {
    unsafe { windows_sys::Win32::UI::Shell::IsUserAnAdmin() != 0 }
}

/// Перезапускает текущий exe с правами администратора, сохраняя аргументы.
/// true — новый процесс запущен (текущему нужно выйти).
/// Если пользователь отклонил UAC, возвращает false — приложение продолжит работу.
pub fn elevate() -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SHELLEXECUTEINFOW};

    let exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(_) => return false,
    };
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));

    let args: Vec<String> = std::env::args().skip(1).collect();
    let params = args
        .iter()
        .map(|a| quote_arg(a))
        .collect::<Vec<_>>()
        .join(" ");

    let verb: Vec<u16> = "runas\0".encode_utf16().collect();
    let file: Vec<u16> = exe.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let dir: Vec<u16> = cwd.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let params_wide: Vec<u16> = params.encode_utf16().chain(std::iter::once(0)).collect();

    let params_ptr = if params.is_empty() {
        std::ptr::null()
    } else {
        params_wide.as_ptr()
    };

    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = 0x0000_0040; // SEE_MASK_NOCLOSEPROCESS
    info.lpVerb = verb.as_ptr();
    info.lpFile = file.as_ptr();
    info.lpParameters = params_ptr;
    info.lpDirectory = dir.as_ptr();
    info.nShow = 1;

    let ok = unsafe { ShellExecuteExW(&mut info) } != 0;
    if !info.hProcess.is_null() {
        unsafe {
            CloseHandle(info.hProcess);
        }
    }
    ok
}

fn quote_arg(arg: &str) -> String {
    if arg.is_empty() {
        return "\"\"".to_string();
    }
    if !arg.contains([' ', '\t', '"']) {
        return arg.to_string();
    }

    let mut out = String::from("\"");
    let mut backslashes = 0;
    for c in arg.chars() {
        match c {
            '\\' => {
                backslashes += 1;
                out.push('\\');
            }
            '"' => {
                for _ in 0..=backslashes {
                    out.push('\\');
                }
                out.push('"');
                backslashes = 0;
            }
            _ => {
                backslashes = 0;
                out.push(c);
            }
        }
    }
    for _ in 0..backslashes {
        out.push('\\');
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::quote_arg;

    #[test]
    fn simple_arg_unchanged() {
        assert_eq!(quote_arg("--dir"), "--dir");
    }

    #[test]
    fn path_with_spaces_is_quoted() {
        assert_eq!(quote_arg(r"D:\My Videos"), "\"D:\\My Videos\"");
    }
}
