//! Root rendering: layout, header, status bar, editor bar, and popups.

pub mod add;
pub mod dashboard;
pub mod formats;
pub mod help;
pub mod options;
pub mod queue;
pub mod settings;
pub mod theme;

use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Tabs, Wrap};
use ratatui::Frame;

use crate::app::{App, Level, Screen};
use crate::core::models::DownloadState;
use crate::utils;

pub fn draw(f: &mut Frame, app: &mut App) {
    let area = f.area();
    let constraints = if app.editor.is_some() {
        vec![
            Constraint::Length(1),
            Constraint::Min(0),
            Constraint::Length(1),
            Constraint::Length(1),
        ]
    } else {
        vec![Constraint::Length(1), Constraint::Min(0), Constraint::Length(1)]
    };
    let chunks =
        Layout::default().direction(Direction::Vertical).constraints(constraints).split(area);

    draw_header(f, app, chunks[0]);
    match app.screen {
        Screen::Dashboard => dashboard::render(f, app, chunks[1]),
        Screen::Add => add::render_input(f, app, chunks[1]),
        Screen::Info => add::render_info(f, app, chunks[1]),
        Screen::Formats => formats::render(f, app, chunks[1]),
        Screen::Options => options::render(f, app, chunks[1]),
        Screen::Queue => queue::render_queue(f, app, chunks[1]),
        Screen::History => queue::render_history(f, app, chunks[1]),
        Screen::Settings => settings::render(f, app, chunks[1]),
    }
    if app.editor.is_some() {
        draw_editor(f, app, chunks[2]);
        draw_status(f, app, chunks[3]);
    } else {
        draw_status(f, app, chunks[2]);
    }

    if app.details.is_some() {
        help::render_details(f, app);
    }
    if app.help {
        help::render_help(f, app);
    }
    if app.confirm.is_some() {
        draw_confirm(f, app);
    }
    draw_notifications(f, app);
}

fn draw_header(f: &mut Frame, app: &App, area: Rect) {
    let t = &app.theme;
    if let Some(idx) = app.screen.tab_index() {
        let tabs =
            Tabs::new(vec!["1 Dashboard", "2 Add URL", "3 Queue", "4 History", "5 Settings"])
                .select(idx)
                .style(t.muted_style())
                .highlight_style(t.bold_accent())
                .divider("│");
        f.render_widget(tabs, area);
    } else {
        let crumb = match app.screen {
            Screen::Info => "Add URL ▸ Media info",
            Screen::Formats => "Add URL ▸ Media info ▸ Formats",
            Screen::Options => "Add URL ▸ Download options",
            _ => app.screen.title(),
        };
        f.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled("tui-downloader", t.bold_accent()),
                Span::styled(format!("  {crumb}"), Style::default().fg(t.text)),
            ])),
            area,
        );
    }
}

fn draw_status(f: &mut Frame, app: &App, area: Rect) {
    let t = &app.theme;
    let (active, pending, done, failed) = app.counts();
    let right = format!("↓ {active} · … {pending} · ✓ {done} · ✗ {failed} ");
    let left = format!(" {} │ {}", app.screen.title(), app.screen.hint());
    let pad = (area.width as usize).saturating_sub(left.chars().count() + right.chars().count());
    let line = Line::from(vec![
        Span::styled(left, t.muted_style()),
        Span::raw(" ".repeat(pad)),
        Span::styled(right, t.accent_style()),
    ]);
    f.render_widget(Paragraph::new(line), area);
}

fn draw_editor(f: &mut Frame, app: &App, area: Rect) {
    let Some(ed) = &app.editor else { return };
    let t = &app.theme;
    let value = ed.input.value();
    let line = Line::from(vec![
        Span::styled(format!(" {}: ", ed.label), t.bold_accent()),
        Span::styled(value.clone(), Style::default().fg(t.text)),
        Span::styled(" ", Style::default().bg(t.accent)),
    ]);
    f.render_widget(Paragraph::new(line), area);
    let x = area.x + ed.label.chars().count() as u16 + 3 + ed.input.cursor as u16;
    f.set_cursor_position((x.min(area.x + area.width.saturating_sub(1)), area.y));
}

pub fn centered_rect(percent_x: u16, percent_y: u16, area: Rect) -> Rect {
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(area);
    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(vertical[1])[1]
}

pub fn titled_block(title: &str, t: &theme::Theme) -> Block<'static> {
    Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(t.border))
        .title(Span::styled(format!(" {title} "), t.bold_accent()))
}

fn draw_confirm(f: &mut Frame, app: &App) {
    let Some(c) = &app.confirm else { return };
    let t = &app.theme;
    let area = centered_rect(56, 30, f.area());
    f.render_widget(Clear, area);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(t.warning))
        .title(Span::styled(
            " Confirm — y/n ",
            Style::default().fg(t.warning).add_modifier(Modifier::BOLD),
        ));
    f.render_widget(
        Paragraph::new(Text::from(c.message.clone())).block(block).wrap(Wrap { trim: true }),
        area,
    );
}

fn draw_notifications(f: &mut Frame, app: &App) {
    let t = &app.theme;
    let area = f.area();
    let width = 56.min(area.width.saturating_sub(2));
    if width < 10 {
        return;
    }
    let inner = (width - 2) as usize;
    let mut bottom = area.height.saturating_sub(2);
    for n in app.notifications.iter().rev().take(4) {
        let lines = wrap_lines(&n.msg, inner).min(4) as u16;
        let height = lines + 2;
        if bottom < height + 1 {
            break;
        }
        let y = bottom - height;
        let rect = Rect { x: area.width.saturating_sub(width + 1), y, width, height };
        let color = match n.level {
            Level::Info => t.accent,
            Level::Success => t.success,
            Level::Warn => t.warning,
            Level::Error => t.error,
        };
        f.render_widget(Clear, rect);
        let block = Block::default().borders(Borders::ALL).border_style(Style::default().fg(color));
        f.render_widget(
            Paragraph::new(n.msg.clone())
                .style(Style::default().fg(t.text))
                .block(block)
                .wrap(Wrap { trim: true }),
            rect,
        );
        bottom = y.saturating_sub(1);
    }
}

/// Greedy word-wrap line estimator so notification boxes grow to fit their
/// message (long words like URLs are split, matching ratatui's Wrap).
fn wrap_lines(msg: &str, width: usize) -> usize {
    if width == 0 {
        return 1;
    }
    let mut lines = 1usize;
    let mut cur = 0usize;
    for word in msg.split_whitespace() {
        let len = word.chars().count();
        if cur > 0 && cur + 1 + len > width {
            lines += 1;
            cur = 0;
        }
        if len > width {
            lines += (len - 1) / width;
            cur = len % width;
            if cur == 0 {
                cur = width;
            }
        } else {
            cur = if cur == 0 { len } else { cur + 1 + len };
        }
    }
    lines
}

/// Shared text progress bar for compact list rows.
pub fn text_bar(percent: Option<f64>, width: usize) -> String {
    let p = percent.unwrap_or(0.0).clamp(0.0, 1.0);
    let filled = (p * width as f64).round() as usize;
    format!("{}{}", "█".repeat(filled), "░".repeat(width.saturating_sub(filled)))
}

pub fn progress_label(r: &crate::core::models::DownloadRecord) -> String {
    match r.state {
        DownloadState::Completed => "100%".into(),
        DownloadState::Pending => "queued".into(),
        DownloadState::Paused => "paused".into(),
        DownloadState::Processing => r.stage.clone().unwrap_or_else(|| "processing".into()),
        _ => match &r.progress {
            Some(p) => match p.percent() {
                Some(pct) => format!("{:.0}%", pct * 100.0),
                None => utils::fmt_bytes(p.downloaded_bytes),
            },
            None => "…".into(),
        },
    }
}
