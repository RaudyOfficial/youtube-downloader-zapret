//! Отрисовка TUI в стиле референса: логотип, поле ссылки, качество,
//! логи, прогресс-бар и подсказки.

use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::Paragraph;
use ratatui::Frame;

use crate::app::{App, Focus, Mode, QUALITIES};
use crate::theme::*;

/// Блочный шрифт YT-DLP (5 строк, 6 колонок на букву).
const GLYPHS: [[&str; 5]; 6] = [
    ["██  ██", "██  ██", " ████ ", "  ██  ", "  ██  "],
    ["██████", "  ██  ", "  ██  ", "  ██  ", "  ██  "],
    ["      ", "      ", "██████", "      ", "      "],
    ["█████ ", "██  ██", "██  ██", "██  ██", "█████ "],
    ["██    ", "██    ", "██    ", "██    ", "██████"],
    ["█████ ", "██  ██", "█████ ", "██    ", "██    "],
];

pub fn draw(f: &mut Frame, app: &App) -> Option<Rect> {
    let area = f.area();
    let w = area.width as usize;
    let h = area.height as usize;
    let mut lines: Vec<Line> = Vec::new();

    if w < 50 || h < 22 {
        lines.push(centered("Увеличьте окно терминала", w, FAINT));
        render(f, area, lines);
        return None;
    }

    let compact = w < 78;
    let log_lines = h.saturating_sub(24).clamp(3, 10);

    // ---- логотип ----
    if compact {
        lines.push(centered("YT-DLP", w, WHITE));
    } else {
        let pad = w.saturating_sub(46) / 2;
        for row in 0..5 {
            let mut spans = vec![Span::raw(" ".repeat(pad))];
            for (i, glyph) in GLYPHS.iter().enumerate() {
                let color = if i < 2 { LOGO_GRAY } else { WHITE };
                spans.push(Span::styled(glyph[row], Style::default().fg(color)));
                if i < GLYPHS.len() - 1 {
                    spans.push(Span::raw("  "));
                }
            }
            lines.push(Line::from(spans));
        }
    }
    lines.push(Line::from(""));

    // ---- поле ссылки ----
    let input_w = ((w * 68 / 100).clamp(30, 96)).min(w.saturating_sub(2));
    let inner = input_w.saturating_sub(1);
    let pad = w.saturating_sub(input_w) / 2;
    let url_focus = app.mode_is_input() && app.focus_is_url();
    let (shown, color) = if app.url.is_empty() {
        (
            truncate("Вставьте ссылку на видео с YouTube...", inner.saturating_sub(1)),
            DIM,
        )
    } else {
        let mut s = app.url.clone();
        if url_focus {
            s.push('▌');
        }
        (truncate_left(&s, inner.saturating_sub(1)), LIGHT)
    };
    let fill = inner.saturating_sub(1 + shown.chars().count());
    let bar_color = if url_focus { BLUE } else { TRACK };
    let blank_row = || {
        Line::from(vec![
            Span::raw(" ".repeat(pad)),
            Span::styled("▌", Style::default().fg(bar_color).bg(PANEL)),
            Span::styled(" ".repeat(inner), Style::default().bg(PANEL)),
        ])
    };
    lines.push(blank_row());
    lines.push(Line::from(vec![
        Span::raw(" ".repeat(pad)),
        Span::styled("▌", Style::default().fg(bar_color).bg(PANEL)),
        Span::styled(
            format!(" {}{}", shown, " ".repeat(fill)),
            Style::default().fg(color).bg(PANEL),
        ),
    ]));
    lines.push(blank_row());
    lines.push(Line::from(""));

    // ---- кнопки качества ----
    let sep = if w < 50 { "" } else { "  " };
    let plain = QUALITIES
        .iter()
        .map(|q| format!("[ {} ]", q.label))
        .collect::<Vec<_>>()
        .join(sep);
    let btn_pad = w.saturating_sub(plain.chars().count()) / 2;
    let quality_focus = app.mode_is_input() && app.focus_is_quality();
    let mut spans = vec![Span::raw(" ".repeat(btn_pad))];
    for (i, q) in QUALITIES.iter().enumerate() {
        let style = if i == app.q_idx {
            if quality_focus {
                Style::default().bg(WHITE).fg(BG)
            } else {
                Style::default().bg(SEL_BG).fg(WHITE)
            }
        } else {
            Style::default().fg(GRAY)
        };
        spans.push(Span::styled(format!("[ {} ]", q.label), style));
        if i < QUALITIES.len() - 1 {
            spans.push(Span::raw(sep));
        }
    }
    lines.push(Line::from(spans));
    lines.push(Line::from(""));

    // ---- папка загрузки ----
    let path_focus = app.mode_is_input() && app.focus == Focus::Path;
    let label = " Папка: ";
    let label_len = label.chars().count();
    let mut path_text = app.path.clone();
    if path_focus {
        path_text.push('▌');
    }
    let path_text = truncate_left(&path_text, inner.saturating_sub(label_len));
    let path_fill = inner.saturating_sub(label_len + path_text.chars().count());
    let path_bar = if path_focus { BLUE } else { TRACK };
    let (label_color, path_color) = if path_focus { (GRAY, LIGHT) } else { (FAINT, GRAY) };
    lines.push(Line::from(vec![
        Span::raw(" ".repeat(pad)),
        Span::styled("▌", Style::default().fg(path_bar).bg(PANEL)),
        Span::styled(label, Style::default().fg(label_color).bg(PANEL)),
        Span::styled(path_text, Style::default().fg(path_color).bg(PANEL)),
        Span::styled(" ".repeat(path_fill), Style::default().bg(PANEL)),
    ]));
    lines.push(Line::from(""));

    // ---- логи ----
    let log_w = w.saturating_sub(4);
    let start = app.logs.len().saturating_sub(log_lines);
    let visible = &app.logs[start..];
    for i in 0..log_lines {
        match visible.get(i) {
            Some(entry) => {
                let time = format!("[{}]", entry.time);
                let tag = format!("[{}]", entry.tag);
                let avail = log_w
                    .saturating_sub(time.chars().count() + 1 + tag.chars().count() + 1);
                let msg = truncate(&entry.text, avail);
                let (tag_color, msg_color) = match entry.tag.as_str() {
                    "download" => (BLUE, WHITE),
                    "error" => (RED, RED),
                    _ => (GRAY, LIGHT),
                };
                lines.push(Line::from(vec![
                    Span::raw("  "),
                    Span::styled(time, Style::default().fg(DIM)),
                    Span::raw(" "),
                    Span::styled(tag, Style::default().fg(tag_color)),
                    Span::raw(" "),
                    Span::styled(msg, Style::default().fg(msg_color)),
                ]));
            }
            None => lines.push(Line::from("")),
        }
    }
    lines.push(Line::from(""));

    // ---- прогресс ----
    let pct = app.progress.clamp(0.0, 100.0);
    let pct_str = format!("{pct:.1}%");
    let bar_w = w.saturating_sub(4 + 8).max(10);
    let filled = ((bar_w as f64 * pct / 100.0).round() as usize).min(bar_w);
    lines.push(Line::from(vec![
        Span::raw("  "),
        Span::styled("█".repeat(filled), Style::default().fg(BLUE)),
        Span::styled("█".repeat(bar_w - filled), Style::default().fg(TRACK)),
        Span::styled(format!("{pct_str:>8}"), Style::default().fg(WHITE)),
    ]));

    lines.push(Line::from(""));

    // ---- ссылка на папку ----
    let link_text = "Открыть папку";
    let link_pad = w.saturating_sub(link_text.chars().count()) / 2;
    let link_idx = lines.len();
    lines.push(Line::from(vec![
        Span::raw(" ".repeat(link_pad)),
        Span::styled(
            link_text,
            Style::default().fg(BLUE).add_modifier(Modifier::UNDERLINED),
        ),
    ]));
    lines.push(Line::from(""));

    // ---- подсказка ----
    let hint = match app.mode {
        Mode::Downloading => "Скачивание...  не закрывайте окно".to_string(),
        Mode::Done => "Вставьте новую ссылку или нажмите Enter     Esc — выход".to_string(),
        Mode::Input => {
            if w < 78 {
                match app.focus {
                    Focus::Quality => {
                        "← → качество   Tab — папка   Enter — скачать   Esc — выход".into()
                    }
                    Focus::Path => "Enter — выбрать папку   Tab — ссылка   Esc — выход".into(),
                    Focus::Url => "Tab — качество   Enter — скачать   Esc — выход".into(),
                }
            } else {
                match app.focus {
                    Focus::Quality => {
                        "← → качество   Tab — папка   Enter — скачать   Esc — выход".into()
                    }
                    Focus::Path => "Enter — выбрать папку   Tab — ссылка   Esc — выход".into(),
                    Focus::Url => {
                        "Tab — к выбору качества   Enter — скачать   Ctrl+V — вставить   Esc — выход"
                            .into()
                    }
                }
            }
        }
    };
    lines.push(centered(&hint, w, FAINT));

    // ---- вертикальное центрирование ----
    let total = lines.len();
    let top = h.saturating_sub(total) / 2;
    let link_y = top + link_idx;
    let link_rect = if link_y < h {
        Some(Rect::new(
            link_pad as u16,
            link_y as u16,
            link_text.chars().count() as u16,
            1,
        ))
    } else {
        None
    };

    let mut out: Vec<Line> = Vec::with_capacity(total + top);
    for _ in 0..top {
        out.push(Line::from(""));
    }
    out.extend(lines);
    render(f, area, out);
    link_rect
}

fn render(f: &mut Frame, area: Rect, lines: Vec<Line<'static>>) {
    let paragraph = Paragraph::new(Text::from(lines)).style(Style::default().bg(BG));
    f.render_widget(paragraph, area);
}

fn centered(text: &str, w: usize, color: Color) -> Line<'static> {
    let text = truncate(text, w.saturating_sub(2));
    let pad = w.saturating_sub(text.chars().count()) / 2;
    Line::from(vec![
        Span::raw(" ".repeat(pad)),
        Span::styled(text, Style::default().fg(color)),
    ])
}

fn truncate(s: &str, max: usize) -> String {
    let count = s.chars().count();
    if count <= max {
        return s.to_string();
    }
    if max == 0 {
        return String::new();
    }
    let mut out: String = s.chars().take(max - 1).collect();
    out.push('…');
    out
}

fn truncate_left(s: &str, max: usize) -> String {
    let count = s.chars().count();
    if count <= max {
        return s.to_string();
    }
    if max == 0 {
        return String::new();
    }
    let skip = count - (max - 1);
    let mut out = String::from("…");
    out.extend(s.chars().skip(skip));
    out
}
