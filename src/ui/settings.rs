use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::Paragraph;
use ratatui::Frame;

use crate::app::App;

use super::options::render_form;
use super::titled_block;

pub fn render(f: &mut Frame, app: &App, area: Rect) {
    let t = &app.theme;
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(8), Constraint::Length(7)])
        .split(area);
    if let Some(form) = &app.settings_form {
        render_form(f, app, form, chunks[0], "Settings — s save & apply · r reload from disk");
    }
    let mut lines = vec![Line::from(vec![
        Span::styled("config file: ", t.muted_style()),
        Span::styled(app.cfg_path.display().to_string(), Style::default().fg(t.text)),
    ])];
    for p in app.providers.list() {
        let version =
            app.provider_versions.get(p.name()).cloned().unwrap_or_else(|| "unknown".into());
        let status = match p.availability() {
            Ok(()) => "ready".to_string(),
            Err(e) => e.to_string(),
        };
        let caps = p.capabilities();
        lines.push(Line::from(vec![
            Span::styled(format!("provider {} ", p.name()), t.bold_accent()),
            Span::styled(format!("v{version} — {status}"), Style::default().fg(t.text)),
        ]));
        lines.push(Line::styled(
            format!(
                "  capabilities: playlists={} formats={} subtitles={} pause={} merge={}",
                caps.playlists, caps.format_selection, caps.subtitles, caps.pause, caps.merge
            ),
            t.muted_style(),
        ));
    }
    lines.push(Line::styled(
        "Full configuration (codecs, subs, SponsorBlock, cookies, …): edit the TOML file, then press r.",
        t.muted_style(),
    ));
    f.render_widget(
        Paragraph::new(Text::from(lines)).block(titled_block("Providers & config", t)),
        chunks[1],
    );
}
