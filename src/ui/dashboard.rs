use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::Paragraph;
use ratatui::Frame;

use crate::app::App;
use crate::core::models::DownloadState;
use crate::utils;

use super::{progress_label, text_bar, titled_block};

pub fn render(f: &mut Frame, app: &App, area: Rect) {
    let t = &app.theme;
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(5), Constraint::Length(8)])
        .split(area);

    let (active, pending, done, failed) = app.counts();
    let session_bytes: u64 =
        app.records.values().filter_map(|r| r.progress.as_ref().map(|p| p.downloaded_bytes)).sum();
    let stats = Line::from(vec![
        Span::styled(format!(" ↓ {active} active "), Style::default().fg(t.accent)),
        Span::styled(format!(" … {pending} queued "), t.muted_style()),
        Span::styled(format!(" ✓ {done} done "), Style::default().fg(t.success)),
        Span::styled(format!(" ✗ {failed} failed "), Style::default().fg(t.error)),
        Span::styled(
            format!(" Σ {} ", utils::fmt_bytes(session_bytes)),
            Style::default().fg(t.accent2),
        ),
        Span::styled(" press a to add a URL", t.muted_style()),
    ]);
    f.render_widget(Paragraph::new(stats).block(titled_block("Overview", t)), chunks[0]);

    let mut rows: Vec<Line> = Vec::new();
    let mut items: Vec<_> = app
        .records
        .values()
        .filter(|r| r.state.is_active() || r.state == DownloadState::Pending)
        .collect();
    items.sort_by_key(|r| r.id);
    if items.is_empty() {
        rows.push(Line::styled(
            "No active downloads. Press a to add a URL, or ? for help.",
            t.muted_style(),
        ));
    }
    for (i, r) in items.iter().enumerate() {
        let pct = r.progress.as_ref().and_then(|p| p.percent());
        let speed =
            r.progress.as_ref().and_then(|p| p.speed_bps).map(utils::fmt_speed).unwrap_or_default();
        let style =
            if i == app.dash_sel { t.selection_style() } else { Style::default().fg(t.text) };
        let title: String = r.title().chars().take(40).collect();
        rows.push(Line::from(vec![
            Span::styled(
                format!(" {} ", r.state.icon()),
                Style::default().fg(t.state_color(r.state)),
            ),
            Span::styled(format!("{title:<40} "), style),
            Span::styled(text_bar(pct, 16), Style::default().fg(t.accent)),
            Span::styled(format!(" {:>6} {:>12}", progress_label(r), speed), t.muted_style()),
        ]));
    }
    if !app.provider_warnings.is_empty() {
        rows.push(Line::from(""));
        for w in &app.provider_warnings {
            rows.push(Line::styled(format!("⚠ {w}"), Style::default().fg(t.warning)));
        }
    }
    f.render_widget(Paragraph::new(Text::from(rows)).block(titled_block("Active", t)), chunks[1]);

    let mut recent: Vec<_> = app.records.values().filter(|r| r.state.is_terminal()).collect();
    recent.sort_by_key(|r| std::cmp::Reverse(r.finished_at.unwrap_or(0)));
    let mut lines = Vec::new();
    if recent.is_empty() {
        lines.push(Line::styled("Nothing downloaded yet.", t.muted_style()));
    }
    for r in recent.iter().take(5) {
        let color = t.state_color(r.state);
        let title: String = r.title().chars().take(60).collect();
        lines.push(Line::from(vec![
            Span::styled(format!("{} ", r.state.icon()), Style::default().fg(color)),
            Span::styled(title, Style::default().fg(t.text)),
            Span::styled(
                r.output_path.as_deref().map(|p| format!("  → {p}")).unwrap_or_default(),
                t.muted_style(),
            ),
        ]));
    }
    f.render_widget(Paragraph::new(Text::from(lines)).block(titled_block("Recent", t)), chunks[2]);
}
