use ratatui::layout::{Constraint, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::Span;
use ratatui::widgets::{Cell, Paragraph, Row, Table, TableState};
use ratatui::Frame;

use crate::app::forms::{Field, FieldKind, Form};
use crate::app::App;

use super::titled_block;

pub fn render_form(f: &mut Frame, app: &App, form: &Form, area: Rect, title: &str) {
    let t = &app.theme;
    let rows: Vec<Row> = form
        .fields
        .iter()
        .map(|field: &Field| {
            let value_style = match field.kind {
                FieldKind::Bool => {
                    if field.value == "on" {
                        Style::default().fg(t.success)
                    } else {
                        t.muted_style()
                    }
                }
                FieldKind::Action => t.bold_accent(),
                FieldKind::ReadOnly => Style::default().fg(t.accent2),
                _ => Style::default().fg(t.text),
            };
            let label_style = if field.kind == FieldKind::Action {
                Style::default().fg(t.accent).add_modifier(Modifier::BOLD)
            } else {
                t.muted_style()
            };
            Row::new(vec![
                Cell::from(Span::styled(field.label, label_style)),
                Cell::from(Span::styled(field.value.clone(), value_style)),
            ])
        })
        .collect();
    let table = Table::new(rows, [Constraint::Length(28), Constraint::Min(10)])
        .column_spacing(2)
        .block(titled_block(title, t))
        .row_highlight_style(t.selection_style())
        .highlight_symbol("▶ ");
    let mut state = TableState::default();
    state.select(Some(form.sel.min(form.fields.len().saturating_sub(1))));
    f.render_stateful_widget(table, area, &mut state);
}

pub fn render(f: &mut Frame, app: &App, area: Rect) {
    let t = &app.theme;
    let Some(form) = &app.options_form else {
        f.render_widget(
            Paragraph::new("no pending download").block(titled_block("Options", t)),
            area,
        );
        return;
    };
    let title = app
        .pending_request
        .as_ref()
        .and_then(|r| r.title_hint.clone())
        .unwrap_or_else(|| "Download options".into());
    let title: String = title.chars().take(60).collect();
    render_form(f, app, form, area, &format!("{title} — Enter/Space edit · d start"));
}
