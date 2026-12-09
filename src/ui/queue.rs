//! Queue and history screens (shared record rendering).

use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Gauge, Paragraph, Row, Table, TableState, Wrap};
use ratatui::Frame;

use crate::app::App;
use crate::utils;

use super::{progress_label, titled_block};

fn record_row(r: &crate::core::models::DownloadRecord, t: &super::theme::Theme) -> Row<'static> {
    let p = r.progress.as_ref();
    let title: String = r.title().chars().take(64).collect();
    Row::new(vec![
        format!("{} {}", r.state.icon(), r.state.label()),
        title,
        progress_label(r),
        p.and_then(|p| p.speed_bps).map(utils::fmt_speed).unwrap_or_default(),
        p.and_then(|p| p.eta_secs).map(utils::fmt_eta).unwrap_or_default(),
        p.map(|p| {
            let total = p.total_bytes.map(utils::fmt_bytes).unwrap_or_else(|| "?".into());
            format!("{}/{total}", utils::fmt_bytes(p.downloaded_bytes))
        })
        .unwrap_or_default(),
        r.request.provider.clone().unwrap_or_default(),
    ])
    .style(Style::default().fg(t.state_color(r.state)))
}

pub fn render_queue(f: &mut Frame, app: &mut App, area: Rect) {
    let t = app.theme.clone();
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(5), Constraint::Length(8)])
        .split(area);
    let view = app.visible_queue();
    app.queue_sel = app.queue_sel.min(view.len().saturating_sub(1));
    let rows: Vec<Row> =
        view.iter().filter_map(|id| app.records.get(id)).map(|r| record_row(r, &t)).collect();
    let header = Row::new(vec!["STATE", "TITLE", "PROGRESS", "SPEED", "ETA", "SIZE", "PROVIDER"])
        .style(t.bold_accent());
    let widths = [
        Constraint::Length(14),
        Constraint::Min(20),
        Constraint::Length(12),
        Constraint::Length(12),
        Constraint::Length(8),
        Constraint::Length(18),
        Constraint::Length(8),
    ];
    let table = Table::new(rows, widths)
        .header(header)
        .column_spacing(1)
        .block(titled_block("Queue — p pause · c cancel · r retry · x remove · o dir", &t))
        .row_highlight_style(t.selection_style())
        .highlight_symbol("▶ ");
    let mut state = TableState::default();
    if !view.is_empty() {
        state.select(Some(app.queue_sel));
    }
    f.render_stateful_widget(table, chunks[0], &mut state);
    render_detail(f, app, view.get(app.queue_sel).copied(), chunks[1]);
}

pub fn render_history(f: &mut Frame, app: &mut App, area: Rect) {
    let t = app.theme.clone();
    let view = app.visible_history();
    app.history_sel = app.history_sel.min(view.len().saturating_sub(1));
    let rows: Vec<Row> = view
        .iter()
        .filter_map(|id| app.records.get(id))
        .map(|r| {
            let title: String = r.title().chars().take(50).collect();
            Row::new(vec![
                format!("{} {}", r.state.icon(), r.state.label()),
                title,
                r.finished_at.map(utils::fmt_epoch).unwrap_or_default(),
                r.output_path.clone().unwrap_or_else(|| r.error.clone().unwrap_or_default()),
            ])
            .style(Style::default().fg(t.state_color(r.state)))
        })
        .collect();
    let header =
        Row::new(vec!["STATE", "TITLE", "FINISHED (UTC)", "OUTPUT / ERROR"]).style(t.bold_accent());
    let widths = [
        Constraint::Length(14),
        Constraint::Min(20),
        Constraint::Length(18),
        Constraint::Percentage(40),
    ];
    let table = Table::new(rows, widths)
        .header(header)
        .column_spacing(1)
        .block(titled_block("History — r retry · x delete · o dir · Enter details", &t))
        .row_highlight_style(t.selection_style())
        .highlight_symbol("▶ ");
    let mut state = TableState::default();
    if !view.is_empty() {
        state.select(Some(app.history_sel));
    }
    f.render_stateful_widget(table, area, &mut state);
}

fn render_detail(f: &mut Frame, app: &App, id: Option<u64>, area: Rect) {
    let t = &app.theme;
    let Some(r) = id.and_then(|id| app.records.get(&id)) else {
        f.render_widget(
            Paragraph::new(Line::styled("queue is empty — press 2 to add a URL", t.muted_style()))
                .block(titled_block("Details", t)),
            area,
        );
        return;
    };
    let inner = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Min(0)])
        .split(area);
    let pct = r.progress.as_ref().and_then(|p| p.percent()).unwrap_or(0.0);
    let gauge = Gauge::default()
        .ratio(pct.clamp(0.0, 1.0))
        .label(format!("{} {}", progress_label(r), r.stage.as_deref().unwrap_or("")))
        .gauge_style(Style::default().fg(t.state_color(r.state)));
    f.render_widget(gauge, inner[0]);
    let mut lines = vec![
        Line::from(vec![
            Span::styled("url: ", t.muted_style()),
            Span::styled(r.request.url.clone(), Style::default().fg(t.text)),
        ]),
        Line::from(vec![
            Span::styled("selection: ", t.muted_style()),
            Span::styled(r.request.selection.expression(), Style::default().fg(t.accent2)),
            Span::styled("   → ", t.muted_style()),
            Span::styled(
                r.output_path.clone().unwrap_or_else(|| {
                    utils::expand_tilde(&r.request.output_dir).display().to_string()
                }),
                Style::default().fg(t.text),
            ),
        ]),
    ];
    if let Some(p) = &r.progress {
        if let (Some(fi), Some(fc)) = (p.fragment_index, p.fragment_count) {
            lines.push(Line::styled(format!("fragments: {fi}/{fc}"), t.muted_style()));
        }
    }
    if let Some(e) = &r.error {
        lines.push(Line::styled(format!("error: {e}"), Style::default().fg(t.error)));
    }
    f.render_widget(
        Paragraph::new(Text::from(lines))
            .block(titled_block("Details", t))
            .wrap(Wrap { trim: true }),
        inner[1],
    );
}
