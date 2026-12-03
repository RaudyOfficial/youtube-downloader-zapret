mod app;
mod config;
mod doh;
mod download;
mod platform;
mod proxy;
mod theme;
mod ui;
mod zapret;

use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Duration;

use crossterm::cursor::{Hide, Show};
use crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen, SetTitle,
};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;

use app::{App, Focus, Mode, QUALITIES};
use download::DlEvent;

struct Env {
    root: PathBuf,
    ytdlp: Option<PathBuf>,
    ffmpeg_ok: bool,
    ffmpeg_dir: Option<PathBuf>,
    zapret_bat: PathBuf,
    download_dir: PathBuf,
}

impl Env {
    fn new() -> Self {
        let root = platform::root_dir();
        let (ffmpeg_ok, ffmpeg_dir) = platform::ffmpeg_info(&root);
        let download_dir = config::load(&root).unwrap_or_else(platform::download_dir);
        Self {
            ytdlp: platform::find_ytdlp(&root),
            ffmpeg_ok,
            ffmpeg_dir,
            zapret_bat: root.join("zapret").join("general (ALT11).bat"),
            download_dir,
            root,
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();

    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("yt-dz {}", env!("CARGO_PKG_VERSION"));
        return;
    }

    let mut env = Env::new();
    if let Some(pos) = args.iter().position(|a| a == "--dir") {
        if let Some(value) = args.get(pos + 1) {
            if !value.trim().is_empty() {
                env.download_dir = PathBuf::from(value);
            }
        }
    }

    if args.iter().any(|a| a == "--check") {
        check(&env);
        return;
    }

    if let Some(pos) = args.iter().position(|a| a == "--snapshot") {
        let (w, h) = args
            .get(pos + 1)
            .and_then(|s| parse_size(s))
            .unwrap_or((100, 30));
        snapshot(w, h);
        return;
    }

    if !args.iter().any(|a| a == "--no-elevate") && !platform::is_admin() {
        if platform::elevate() {
            return;
        }
    }

    if let Err(e) = run(env) {
        eprintln!("Ошибка: {e}");
        std::process::exit(1);
    }
}

fn run(env: Env) -> io::Result<()> {
    config::ensure_file(&env.root);

    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = disable_raw_mode();
        let _ = execute!(
            io::stdout(),
            Show,
            LeaveAlternateScreen,
            DisableBracketedPaste,
            DisableMouseCapture
        );
        default_hook(info);
    }));

    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(
        stdout,
        EnterAlternateScreen,
        Hide,
        EnableBracketedPaste,
        EnableMouseCapture,
        SetTitle("YouTube Downloader")
    )?;

    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;
    let result = event_loop(&mut terminal, &env);

    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        Show,
        LeaveAlternateScreen,
        DisableBracketedPaste,
        DisableMouseCapture
    )?;
    terminal.show_cursor()?;
    result
}

fn event_loop(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    env: &Env,
) -> io::Result<()> {
    let mut app = App::new();
    app.path = env.download_dir.display().to_string();
    app.status("Проверка зависимостей");
    match &env.ytdlp {
        Some(p) => app.status(format!("yt-dlp: {}", p.display())),
        None => app.add_log("error", "yt-dlp.exe не найден в tools\\"),
    }
    if env.ffmpeg_ok {
        match &env.ffmpeg_dir {
            Some(d) => app.status(format!("ffmpeg: {}", d.display())),
            None => app.status("ffmpeg: PATH"),
        }
    } else {
        app.add_log("error", "ffmpeg не найден");
    }
    if env.zapret_bat.is_file() {
        app.status("zapret: готов");
    } else {
        app.add_log("error", "zapret: не найден general (ALT11).bat");
    }
    app.status(format!("Папка загрузки: {}", env.download_dir.display()));
    if !platform::is_admin() {
        app.add_log("warn", "Нет прав администратора — zapret может не запуститься");
    }
    app.status("Вставьте ссылку · Tab — качество · Enter — скачать");

    let mut download_rx: Option<Receiver<DlEvent>> = None;
    let mut link_rect: Option<ratatui::layout::Rect> = None;
    let mut dirty = true;

    loop {
        if dirty {
            terminal.draw(|f| {
                link_rect = ui::draw(f, &app);
            })?;
            dirty = false;
        }

        if event::poll(Duration::from_millis(100))? {
            match event::read()? {
                Event::Key(key) => {
                    handle_key(&mut app, key, env, &mut download_rx);
                    if app.pick_folder {
                        app.pick_folder = false;
                        pick_folder(terminal, &mut app, env)?;
                    }
                    dirty = true;
                }
                Event::Paste(text) => {
                    if app.mode == Mode::Done {
                        app.reset();
                    }
                    if app.can_edit() {
                        app.push_text(&text);
                    }
                    dirty = true;
                }
                Event::Resize(_, _) => dirty = true,
                Event::Mouse(mouse) => {
                    match mouse.kind {
                        MouseEventKind::Down(MouseButton::Left) => {
                            if let Some(rect) = link_rect {
                                if mouse.column >= rect.x
                                    && mouse.column < rect.x + rect.width
                                    && mouse.row >= rect.y
                                    && mouse.row < rect.y + rect.height
                                {
                                    let dir = current_download_dir(&app, env);
                                    open_folder(&dir);
                                }
                            }
                        }
                        MouseEventKind::Down(MouseButton::Right) => {
                            paste_from_clipboard(&mut app);
                        }
                        _ => {}
                    }
                    dirty = true;
                }
                _ => {}
            }
        }

        if let Some(rx) = &download_rx {
            loop {
                match rx.try_recv() {
                    Ok(ev) => {
                        app.handle(ev);
                        dirty = true;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        download_rx = None;
                        break;
                    }
                }
            }
        }

        if app.quit {
            break;
        }
    }

    Ok(())
}

fn handle_key(
    app: &mut App,
    key: KeyEvent,
    env: &Env,
    download_rx: &mut Option<Receiver<DlEvent>>,
) {
    if key.kind != KeyEventKind::Press {
        return;
    }
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let downloading = app.mode == Mode::Downloading;
    let paste_key = ctrl && matches!(key.code, KeyCode::Char('v' | 'V' | 'м' | 'М'));

    if paste_key {
        paste_from_clipboard(app);
        return;
    }

    match key.code {
        KeyCode::Esc => {
            if !downloading {
                app.quit = true;
            }
        }
        KeyCode::Char('c') if ctrl => {
            if !downloading {
                app.quit = true;
            }
        }
        KeyCode::Tab => {
            if app.mode_is_input() {
                app.focus = match app.focus {
                    Focus::Url => Focus::Quality,
                    Focus::Quality => Focus::Path,
                    Focus::Path => Focus::Url,
                };
            }
        }
        KeyCode::Enter => match app.mode {
            Mode::Input => {
                if app.focus == Focus::Path {
                    app.pick_folder = true;
                } else if let Some(rx) = start_download(app, env) {
                    *download_rx = Some(rx);
                }
            }
            Mode::Done => app.reset(),
            Mode::Downloading => {}
        },
        KeyCode::Backspace => {
            app.backspace();
        }
        KeyCode::Left => {
            if app.mode_is_input() && app.focus_is_quality() {
                app.q_idx = app.q_idx.saturating_sub(1);
            }
        }
        KeyCode::Right => {
            if app.mode_is_input() && app.focus_is_quality() {
                app.q_idx = (app.q_idx + 1).min(QUALITIES.len() - 1);
            }
        }
        KeyCode::Home => {
            if app.mode_is_input() && app.focus_is_quality() {
                app.q_idx = 0;
            }
        }
        KeyCode::End => {
            if app.mode_is_input() && app.focus_is_quality() {
                app.q_idx = QUALITIES.len() - 1;
            }
        }
        KeyCode::Char(c) => {
            if !ctrl {
                if app.mode == Mode::Done {
                    app.reset();
                }
                if app.can_edit() {
                    app.push_char(c);
                }
            }
        }
        _ => {}
    }
}

fn paste_from_clipboard(app: &mut App) {
    if app.mode == Mode::Done {
        app.reset();
    }
    if !app.can_edit() {
        return;
    }
    match arboard::Clipboard::new().and_then(|mut clipboard| clipboard.get_text()) {
        Ok(text) => app.push_text(&text),
        Err(_) => app.add_log("warn", "буфер обмена пуст или недоступен"),
    }
}

fn current_download_dir(app: &App, env: &Env) -> PathBuf {
    let raw = app.path.trim().trim_matches('"');
    if raw.is_empty() {
        return env.download_dir.clone();
    }
    let p = PathBuf::from(raw);
    if p.is_absolute() {
        p
    } else {
        env.root.join(p)
    }
}

fn open_folder(path: &Path) {
    let _ = std::fs::create_dir_all(path);
    let _ = std::process::Command::new("explorer").arg(path).spawn();
}

fn pick_folder(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    app: &mut App,
    env: &Env,
) -> io::Result<()> {
    let start = current_download_dir(app, env);

    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        Show,
        LeaveAlternateScreen,
        DisableBracketedPaste,
        DisableMouseCapture
    )?;

    let picked = rfd::FileDialog::new()
        .set_title("Куда сохранять видео")
        .set_directory(&start)
        .pick_folder();

    enable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        EnterAlternateScreen,
        Hide,
        EnableBracketedPaste,
        EnableMouseCapture
    )?;
    terminal.clear()?;

    if let Some(dir) = picked {
        app.path = dir.display().to_string();
    }
    Ok(())
}

fn start_download(app: &mut App, env: &Env) -> Option<Receiver<DlEvent>> {
    let url = match normalize_url(&app.url) {
        Some(u) => u,
        None => {
            app.add_log("error", "Это не похоже на ссылку YouTube");
            return None;
        }
    };
    let ytdlp = match &env.ytdlp {
        Some(p) => p.clone(),
        None => {
            app.add_log("error", "yt-dlp не найден — положите его в tools/");
            return None;
        }
    };
    if !env.ffmpeg_ok {
        app.add_log("error", "ffmpeg не найден — установите в C:\\ffmpeg\\bin или tools/ffmpeg");
        return None;
    }

    let raw_path = app.path.trim().trim_matches('"').to_string();
    let dir = if raw_path.is_empty() {
        env.download_dir.clone()
    } else {
        let p = PathBuf::from(&raw_path);
        if p.is_absolute() {
            p
        } else {
            env.root.join(p)
        }
    };
    if let Err(e) = std::fs::create_dir_all(&dir) {
        app.add_log("error", format!("Не удалось создать папку загрузки: {e}"));
        return None;
    }
    app.path = dir.display().to_string();

    let (label, audio, height) = {
        let q = &QUALITIES[app.q_idx];
        (q.label, q.audio, q.height)
    };

    app.url = url.clone();
    app.mode = Mode::Downloading;
    app.progress = 0.0;
    app.progress_log = None;
    app.add_log("info", format!("Качество: {label}"));

    let cfg = download::JobConfig {
        url,
        audio,
        height,
        ytdlp,
        ffmpeg_dir: env.ffmpeg_dir.clone(),
        download_dir: dir,
        zapret_bat: env.zapret_bat.clone(),
        use_zapret: env.zapret_bat.is_file(),
    };

    Some(download::spawn(cfg))
}

fn normalize_url(raw: &str) -> Option<String> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    let s = if s.starts_with("http://") || s.starts_with("https://") {
        s.to_string()
    } else {
        format!("https://{s}")
    };
    let rest = s
        .strip_prefix("https://")
        .or_else(|| s.strip_prefix("http://"))?;
    let host = rest.split('/').next()?.split(':').next()?.to_ascii_lowercase();
    let ok = matches!(
        host.as_str(),
        "youtu.be" | "youtube.com" | "www.youtube.com" | "m.youtube.com" | "music.youtube.com"
    );
    if ok {
        Some(s)
    } else {
        None
    }
}

fn check(env: &Env) {
    println!("yt-dz {}", env!("CARGO_PKG_VERSION"));
    println!("root:      {}", env.root.display());
    println!("downloads: {}", env.download_dir.display());
    match &env.ytdlp {
        Some(p) => println!("yt-dlp:    {}", p.display()),
        None => println!("yt-dlp:    НЕ НАЙДЕН"),
    }
    if env.ffmpeg_ok {
        match &env.ffmpeg_dir {
            Some(d) => println!("ffmpeg:    {}", d.display()),
            None => println!("ffmpeg:    PATH"),
        }
    } else {
        println!("ffmpeg:    НЕ НАЙДЕН");
    }
    println!(
        "zapret:    {}",
        if env.zapret_bat.is_file() {
            "готов"
        } else {
            "НЕ НАЙДЕН"
        }
    );
    println!("admin:     {}", platform::is_admin());
    match proxy::ensure_started() {
        Some(p) => println!("proxy:     127.0.0.1:{p}"),
        None => println!("proxy:     ОШИБКА"),
    }
    match doh::resolve("www.youtube.com") {
        Ok(ips) => println!("DoH:       {} адрес(ов), первый {:?}", ips.len(), ips.first()),
        Err(e) => println!("DoH:       ошибка: {e}"),
    }
}

fn snapshot(w: u16, h: u16) {
    use ratatui::backend::TestBackend;

    let mut app = App::new();
    app.url = "https://youtu.be/uvCxZ-Kv1q4".into();
    app.path = r"C:\Users\raudy\Downloads".into();
    app.progress = 10.7;
    app.add_log("info", "Вставьте ссылку · Tab — качество · Enter — скачать");
    app.add_log("info", "Extracting URL: https://www.youtube.com/watch?v=uvCxZ-Kv1q4");
    app.add_log("info", "Downloading webpage");
    app.add_log("info", "Obtaining video formats");
    app.add_log("info", "Downloading video (1080p)...");
    app.set_progress(10.7, "12.4 MiB / 115.6 MiB (10.7%) at 3.2 MiB/s".into());
    app.add_log("info", "Saving to: \"video.mp4\"");

    let backend = TestBackend::new(w, h);
    let mut terminal = match Terminal::new(backend) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("snapshot: {e}");
            return;
        }
    };
    if let Err(e) = terminal.draw(|f| {
        let _ = ui::draw(f, &app);
    }) {
        eprintln!("snapshot: {e}");
        return;
    }

    let buffer = terminal.backend().buffer();
    for y in 0..h {
        let mut line = String::new();
        for x in 0..w {
            line.push_str(buffer[(x, y)].symbol());
        }
        println!("{}", line.trim_end());
    }
}

fn parse_size(s: &str) -> Option<(u16, u16)> {
    let (w, h) = s.split_once(['x', 'X'])?;
    Some((w.parse().ok()?, h.parse().ok()?))
}

#[cfg(test)]
mod tests {
    use super::normalize_url;

    #[test]
    fn accepts_youtube() {
        assert!(normalize_url("https://www.youtube.com/watch?v=abc").is_some());
        assert!(normalize_url("https://youtu.be/abc").is_some());
        assert!(normalize_url("youtube.com/watch?v=abc").is_some());
        assert!(normalize_url("music.youtube.com/watch?v=abc").is_some());
    }

    #[test]
    fn rejects_other() {
        assert!(normalize_url("https://example.com/video").is_none());
        assert!(normalize_url("").is_none());
        assert!(normalize_url("not a url").is_none());
    }
}
