//! Состояние приложения и обработка событий загрузки.

use crate::download::DlEvent;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Input,
    Downloading,
    Done,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Url,
    Quality,
    Path,
}

pub struct Quality {
    pub label: &'static str,
    pub audio: bool,
    pub height: u16,
}

pub const QUALITIES: [Quality; 5] = [
    Quality { label: "144", audio: false, height: 144 },
    Quality { label: "360", audio: false, height: 360 },
    Quality { label: "720", audio: false, height: 720 },
    Quality { label: "1080", audio: false, height: 1080 },
    Quality { label: "MP3", audio: true, height: 0 },
];

pub struct LogEntry {
    pub time: String,
    pub tag: String,
    pub text: String,
}

pub struct App {
    pub url: String,
    pub path: String,
    pub q_idx: usize,
    pub focus: Focus,
    pub mode: Mode,
    pub progress: f64,
    pub logs: Vec<LogEntry>,
    pub progress_log: Option<usize>,
    pub pick_folder: bool,
    pub quit: bool,
}

impl App {
    pub fn new() -> Self {
        Self {
            url: String::new(),
            path: String::new(),
            q_idx: 3,
            focus: Focus::Url,
            mode: Mode::Input,
            progress: 0.0,
            logs: Vec::new(),
            progress_log: None,
            pick_folder: false,
            quit: false,
        }
    }

    pub fn add_log(&mut self, tag: &str, text: impl Into<String>) {
        self.logs.push(LogEntry {
            time: now_hms(),
            tag: tag.to_string(),
            text: text.into(),
        });
        if self.logs.len() > 300 {
            let drop = self.logs.len() - 300;
            self.logs.drain(0..drop);
            self.progress_log = self.progress_log.and_then(|i| i.checked_sub(drop));
        }
    }

    pub fn status(&mut self, text: impl Into<String>) {
        self.add_log("info", text);
    }

    pub fn set_progress(&mut self, pct: f64, text: String) {
        self.progress = pct;
        if let Some(i) = self.progress_log {
            if i < self.logs.len() && self.logs[i].tag == "download" {
                self.logs[i].text = text;
                return;
            }
        }
        self.logs.push(LogEntry {
            time: now_hms(),
            tag: "download".into(),
            text,
        });
        self.progress_log = Some(self.logs.len() - 1);
    }

    pub fn handle(&mut self, ev: DlEvent) {
        match ev {
            DlEvent::Status(t) => self.status(t),
            DlEvent::Line { tag, text } => self.add_log(&tag, text),
            DlEvent::Progress(pct, text) => self.set_progress(pct, text),
            DlEvent::Finished { ok } => {
                self.focus = Focus::Url;
                if ok {
                    self.progress = 100.0;
                    self.mode = Mode::Done;
                } else {
                    self.add_log("error", "Скачивание не удалось");
                    self.mode = Mode::Input;
                }
            }
        }
    }

    pub fn mode_is_input(&self) -> bool {
        self.mode == Mode::Input
    }

    pub fn focus_is_url(&self) -> bool {
        self.focus == Focus::Url
    }

    pub fn focus_is_quality(&self) -> bool {
        self.focus == Focus::Quality
    }

    pub fn can_edit(&self) -> bool {
        self.mode == Mode::Input && matches!(self.focus, Focus::Url | Focus::Path)
    }

    pub fn push_char(&mut self, c: char) {
        if c.is_control() || self.mode != Mode::Input {
            return;
        }
        let target = match self.focus {
            Focus::Url => &mut self.url,
            Focus::Path => &mut self.path,
            Focus::Quality => return,
        };
        if target.chars().count() < 600 {
            target.push(c);
        }
    }

    pub fn push_text(&mut self, text: &str) {
        if self.mode != Mode::Input {
            return;
        }
        let clean = sanitize(text);
        if clean.is_empty() {
            return;
        }
        let target = match self.focus {
            Focus::Url => &mut self.url,
            Focus::Path => &mut self.path,
            Focus::Quality => return,
        };
        if target.chars().count() + clean.chars().count() <= 600 {
            target.push_str(&clean);
        }
    }

    pub fn backspace(&mut self) {
        if self.mode != Mode::Input {
            return;
        }
        match self.focus {
            Focus::Url => {
                self.url.pop();
            }
            Focus::Path => {
                self.path.pop();
            }
            Focus::Quality => {}
        }
    }

    pub fn reset(&mut self) {
        self.url.clear();
        self.progress = 0.0;
        self.progress_log = None;
        self.mode = Mode::Input;
        self.focus = Focus::Url;
    }
}

fn now_hms() -> String {
    chrono::Local::now().format("%H:%M:%S").to_string()
}

#[cfg(test)]
mod tests {
    use super::sanitize;

    #[test]
    fn strips_invisible_chars() {
        let s = sanitize("\u{FEFF}https://youtu.be/abc\u{200B}\r\n");
        assert_eq!(s, "https://youtu.be/abc");
    }
}

/// Убирает управляющие и невидимые символы, которые превращаются в «квадраты».
fn sanitize(text: &str) -> String {
    let out: String = text
        .chars()
        .filter_map(|c| {
            if c == '\r' || c == '\n' || c == '\t' {
                Some(' ')
            } else if c.is_control() {
                None
            } else if matches!(
                c,
                '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}' | '\u{FEFF}'
            ) {
                None
            } else {
                Some(c)
            }
        })
        .collect();
    out.trim().to_string()
}
