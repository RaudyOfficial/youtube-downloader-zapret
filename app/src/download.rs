//! Запуск yt-dlp, разбор его вывода и события для интерфейса.

use std::io::{BufRead, BufReader, Read};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread;
use std::time::{Duration, SystemTime};

use crate::proxy;
use crate::zapret;

#[derive(Debug)]
pub enum DlEvent {
    Status(String),
    Line { tag: String, text: String },
    Progress(f64, String),
    Finished { ok: bool },
}

pub struct JobConfig {
    pub url: String,
    pub audio: bool,
    pub height: u16,
    pub ytdlp: PathBuf,
    pub ffmpeg_dir: Option<PathBuf>,
    pub download_dir: PathBuf,
    pub zapret_bat: PathBuf,
    pub use_zapret: bool,
}

pub fn spawn(cfg: JobConfig) -> Receiver<DlEvent> {
    let (tx, rx) = channel();
    thread::spawn(move || run(cfg, tx));
    rx
}

fn run(cfg: JobConfig, tx: Sender<DlEvent>) {
    let mut zapret_started = false;

    if cfg.use_zapret {
        if zapret::is_running() {
            let _ = tx.send(DlEvent::Status("zapret уже запущен".into()));
        } else {
            let _ = tx.send(DlEvent::Status("Запуск zapret...".into()));
            match zapret::start(&cfg.zapret_bat) {
                Ok(()) => {
                    zapret_started = true;
                    let _ = tx.send(DlEvent::Status("zapret запущен".into()));
                }
                Err(e) => {
                    let _ = tx.send(DlEvent::Line { tag: "error".into(), text: e });
                    let _ = tx.send(DlEvent::Finished { ok: false });
                    return;
                }
            }
        }
    }

    let proxy_port = proxy::ensure_started();
    match proxy_port {
        Some(p) => {
            let _ = tx.send(DlEvent::Status(format!("DoH-прокси: 127.0.0.1:{p}")));
        }
        None => {
            let _ = tx.send(DlEvent::Line {
                tag: "warn".into(),
                text: "не удалось запустить DoH-прокси, работаю без него".into(),
            });
        }
    }

    let mut args: Vec<String> = Vec::new();
    if let Some(p) = proxy_port {
        args.push("--proxy".into());
        args.push(format!("http://127.0.0.1:{p}"));
    }
    args.extend([
        "--socket-timeout".into(),
        "30".into(),
        "--retries".into(),
        "5".into(),
        "--fragment-retries".into(),
        "10".into(),
        "--concurrent-fragments".into(),
        "4".into(),
        "--no-playlist".into(),
        "--no-mtime".into(),
        "--newline".into(),
        "--windows-filenames".into(),
    ]);

    let template = cfg.download_dir.join("%(title)s [%(id)s].%(ext)s");
    args.push("-o".into());
    args.push(template.to_string_lossy().into_owned());

    if let Some(dir) = &cfg.ffmpeg_dir {
        args.push("--ffmpeg-location".into());
        args.push(dir.to_string_lossy().into_owned());
    }

    if cfg.audio {
        args.extend([
            "-f".into(),
            "ba/b".into(),
            "-x".into(),
            "--audio-format".into(),
            "mp3".into(),
            "--audio-quality".into(),
            "0".into(),
        ]);
    } else {
        let h = cfg.height;
        let selector = format!(
            "bv*[height<={h}][ext=mp4][vcodec^=avc1]+ba[ext=m4a]/bv*[height<={h}]+ba/b[height<={h}]"
        );
        args.extend([
            "-f".into(),
            selector,
            "--merge-output-format".into(),
            "mp4".into(),
        ]);
    }
    args.push(cfg.url.clone());

    let started = SystemTime::now() - Duration::from_secs(2);
    let mut cmd = Command::new(&cfg.ytdlp);
    cmd.args(&args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(0x0800_0000);

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            let _ = tx.send(DlEvent::Line {
                tag: "error".into(),
                text: format!("не удалось запустить yt-dlp: {e}"),
            });
            if zapret_started {
                zapret::stop();
            }
            let _ = tx.send(DlEvent::Finished { ok: false });
            return;
        }
    };

    if let Some(out) = child.stdout.take() {
        let tx = tx.clone();
        thread::spawn(move || read_stream(out, tx));
    }
    if let Some(err) = child.stderr.take() {
        let tx = tx.clone();
        thread::spawn(move || read_stream(err, tx));
    }

    let status = child.wait();
    thread::sleep(Duration::from_millis(120));
    let ok = status.map(|s| s.success()).unwrap_or(false);

    if ok {
        let _ = tx.send(DlEvent::Status("Скачивание завершено".into()));
        for (name, size) in scan_new_files(&cfg.download_dir, started) {
            let _ = tx.send(DlEvent::Line {
                tag: "info".into(),
                text: format!("Сохранено: {name} ({:.1} МБ)", size as f64 / 1_048_576.0),
            });
        }
    }

    if zapret_started {
        zapret::stop();
        let _ = tx.send(DlEvent::Status("zapret остановлен".into()));
    }

    let _ = tx.send(DlEvent::Finished { ok });
}

fn read_stream<R: Read>(stream: R, tx: Sender<DlEvent>) {
    let reader = BufReader::new(stream);
    for line in reader.lines().map_while(Result::ok) {
        let line = line.trim_end();
        if line.is_empty() {
            continue;
        }
        if let Some((pct, text)) = parse_progress(line) {
            let _ = tx.send(DlEvent::Progress(pct, text));
            continue;
        }
        let (tag, text) = classify(line);
        if !text.is_empty() {
            let _ = tx.send(DlEvent::Line { tag, text });
        }
    }
}

/// Разбирает строку прогресса вида
/// `[download]  12.4% of  115.56MiB at    3.21MiB/s ETA 00:30`.
pub fn parse_progress(line: &str) -> Option<(f64, String)> {
    let rest = line.strip_prefix("[download]")?.trim();
    let pct_end = rest.find('%')?;
    let pct: f64 = rest[..pct_end].trim().parse().ok()?;
    if !rest.contains(" of ") {
        return None;
    }
    let after_of = rest[rest.find("of ")? + 3..].trim_start();
    let after_of = after_of.strip_prefix('~').unwrap_or(after_of).trim_start();
    let size_token = after_of.split_whitespace().next()?;
    let (size, unit) = split_num_unit(size_token)?;

    let speed = rest
        .find(" at ")
        .and_then(|i| rest[i + 4..].split_whitespace().next())
        .and_then(split_num_unit);

    let down = size * pct / 100.0;
    let mut text = format!("{down:.1} {unit} / {size:.1} {unit} ({pct:.1}%)");
    if let Some((s, su)) = speed {
        text.push_str(&format!(" at {s:.1} {su}"));
    }
    Some((pct.clamp(0.0, 100.0), text))
}

fn split_num_unit(token: &str) -> Option<(f64, &str)> {
    let idx = token
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(token.len());
    if idx == 0 {
        return None;
    }
    let (num, unit) = token.split_at(idx);
    Some((num.parse().ok()?, unit))
}

pub fn classify(line: &str) -> (String, String) {
    if let Some(rest) = line.strip_prefix("[download]") {
        let rest = rest.trim();
        if let Some(dest) = rest.strip_prefix("Destination:") {
            let dest = dest.trim();
            let name = dest.rsplit(['\\', '/']).next().unwrap_or(dest);
            return ("info".into(), format!("Saving to: \"{name}\""));
        }
        return ("download".into(), rest.to_string());
    }

    if let Some(rest) = line.strip_prefix('[') {
        if let Some(end) = rest.find(']') {
            let tag = &rest[..end];
            let text = rest[end + 1..].trim();
            let tag = match tag {
                "youtube" | "generic" | "extractor" | "webpage" | "info" => "info",
                other => other,
            };
            return (tag.to_string(), text.to_string());
        }
    }

    if let Some(rest) = line.strip_prefix("ERROR:") {
        return ("error".into(), rest.trim().to_string());
    }
    if let Some(rest) = line.strip_prefix("WARNING:") {
        return ("warn".into(), rest.trim().to_string());
    }
    ("info".into(), line.trim().to_string())
}

fn scan_new_files(dir: &std::path::Path, since: SystemTime) -> Vec<(String, u64)> {
    let mut out = Vec::new();
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if !matches!(ext.as_str(), "mp4" | "mkv" | "webm" | "mp3" | "m4a") {
                continue;
            }
            if let Ok(md) = entry.metadata() {
                if let Ok(modified) = md.modified() {
                    if modified >= since {
                        out.push((
                            path.file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_default(),
                            md.len(),
                        ));
                    }
                }
            }
        }
    }
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_line() {
        let (pct, text) =
            parse_progress("[download]  10.7% of  115.56MiB at    3.21MiB/s ETA 00:30").unwrap();
        assert!((pct - 10.7).abs() < 0.01);
        assert!(text.starts_with("12.4 MiB / 115.6 MiB (10.7%)"));
        assert!(text.ends_with("at 3.2 MiB/s"));
    }

    #[test]
    fn progress_100() {
        let (pct, _) = parse_progress("[download] 100% of    1.23MiB in 00:00").unwrap();
        assert!((pct - 100.0).abs() < 0.01);
    }

    #[test]
    fn progress_estimated_size() {
        let (pct, text) =
            parse_progress("[download]  10.7% of ~ 115.56MiB at 3.21MiB/s").unwrap();
        assert!((pct - 10.7).abs() < 0.01);
        assert!(text.contains("115.6 MiB"));
    }

    #[test]
    fn destination() {
        let (tag, text) =
            classify(r#"[download] Destination: C:\Users\me\Downloads\Video [abc].f137.mp4"#);
        assert_eq!(tag, "info");
        assert_eq!(text, r#"Saving to: "Video [abc].f137.mp4""#);
    }

    #[test]
    fn error_line() {
        let (tag, text) = classify("ERROR: unable to download: HTTP Error 403");
        assert_eq!(tag, "error");
        assert!(text.contains("403"));
    }
}
