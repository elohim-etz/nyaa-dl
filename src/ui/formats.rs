use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Row, Table};
use ratatui::Frame;

use crate::app::App;
use crate::utils;

use super::titled_block;

pub fn render(f: &mut Frame, app: &mut App, area: Rect) {
    let t = app.theme.clone();
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Min(0), Constraint::Length(1)])
        .split(area);

    let sel = app.current_selection();
    f.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(" Selection: ", t.muted_style()),
            Span::styled(sel.summary(), t.bold_accent()),
            Span::styled("  — Enter to continue", t.muted_style()),
        ])),
        chunks[0],
    );

    let header = Row::new(vec![
        "ID", "EXT", "KIND", "RES", "FPS", "VCODEC", "ACODEC", "TBR", "SIZE", "PROTO", "NOTE",
    ])
    .style(t.bold_accent());
    let widths = [
        Constraint::Length(10),
        Constraint::Length(5),
        Constraint::Length(4),
        Constraint::Length(10),
        Constraint::Length(4),
        Constraint::Length(12),
        Constraint::Length(10),
        Constraint::Length(8),
        Constraint::Length(11),
        Constraint::Length(8),
        Constraint::Min(8),
    ];
    let mut rows = Vec::new();
    if let Some(m) = &app.metadata {
        for &fi in &app.format_view {
            let fmt = &m.formats[fi];
            let mark = match (app.sel_video.as_deref(), app.sel_audio.as_deref()) {
                (Some(v), Some(a)) if v == fmt.format_id && a == fmt.format_id => "VA",
                (Some(v), _) if v == fmt.format_id => "V",
                (_, Some(a)) if a == fmt.format_id => "A",
                _ => "",
            };
            let kind_color = match fmt.kind() {
                "v" => t.accent2,
                "a" => t.success,
                _ => t.accent,
            };
            let size = fmt
                .filesize
                .map(|s| {
                    format!("{}{}", if fmt.size_is_approx { "~" } else { "" }, utils::fmt_bytes(s))
                })
                .unwrap_or_default();
            let note = [fmt.note.clone(), fmt.language.clone(), fmt.dynamic_range.clone()]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" ");
            rows.push(
                Row::new(vec![
                    format!("{}{}", mark, fmt.format_id),
                    fmt.ext.clone().unwrap_or_default(),
                    fmt.kind().to_string(),
                    fmt.resolution(),
                    fmt.fps.map(|f| format!("{f:.0}")).unwrap_or_default(),
                    fmt.vcodec.clone().unwrap_or_default(),
                    fmt.acodec.clone().unwrap_or_default(),
                    fmt.tbr.map(|b| format!("{b:.0}k")).unwrap_or_default(),
                    size,
                    fmt.protocol.clone().unwrap_or_default(),
                    note,
                ])
                .style(Style::default().fg(kind_color)),
            );
        }
    }
    let table = Table::new(rows, widths)
        .header(header)
        .column_spacing(1)
        .block(titled_block("Formats — v video · a audio · b combined · x clear · m custom", &t))
        .row_highlight_style(t.selection_style())
        .highlight_symbol("▶ ");
    f.render_stateful_widget(table, chunks[1], &mut app.format_table);

    let dir = if app.format_reverse { "desc" } else { "asc" };
    f.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(format!(" filter: [{}]", app.format_filter), Style::default().fg(t.text)),
            Span::styled(format!("  sort: {} ({dir})", app.format_sort.label()), t.muted_style()),
            Span::styled("  / filter · s sort · r reverse · B/A/V presets", t.muted_style()),
        ])),
        chunks[2],
    );
}
