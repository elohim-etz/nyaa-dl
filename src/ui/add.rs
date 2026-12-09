//! URL input screen and media info screen.

use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{List, ListItem, ListState, Paragraph, Wrap};
use ratatui::Frame;

use crate::app::App;
use crate::utils;

use super::titled_block;

const SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

pub fn render_input(f: &mut Frame, app: &App, area: Rect) {
    let t = &app.theme;
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(0)])
        .split(area);
    let value = app.url_input.value();
    f.render_widget(
        Paragraph::new(value.clone())
            .style(Style::default().fg(t.text))
            .block(titled_block("URL — Enter to fetch metadata, Esc to go back", t)),
        chunks[0],
    );
    let x = chunks[0].x + 1 + app.url_input.cursor as u16;
    f.set_cursor_position((
        x.min(chunks[0].x + chunks[0].width.saturating_sub(2)),
        chunks[0].y + 1,
    ));

    let mut lines = Vec::new();
    if let Some(url) = &app.extracting {
        let s = SPINNER[app.spinner as usize % SPINNER.len()];
        lines
            .push(Line::styled(format!("{s} Extracting metadata…"), Style::default().fg(t.accent)));
        lines.push(Line::styled(url.clone(), Style::default().fg(t.text)));
        lines.push(Line::from(""));
        lines.push(Line::styled(
            "Running in the background — the UI stays responsive.",
            t.muted_style(),
        ));
        lines.push(Line::styled(
            "Playlists can take a few seconds; you'll jump to the info screen automatically.",
            t.muted_style(),
        ));
        for w in &app.provider_warnings {
            lines.push(Line::styled(format!("⚠ {w}"), Style::default().fg(t.warning)));
        }
    } else {
        lines.push(Line::styled(
            "Paste a video, audio, or playlist URL and press Enter.",
            t.muted_style(),
        ));
        lines.push(Line::from(""));
        lines.push(Line::styled("Registered providers:", Style::default().fg(t.text)));
        for p in app.providers.list() {
            let caps = p.capabilities();
            let version =
                app.provider_versions.get(p.name()).cloned().unwrap_or_else(|| "…".into());
            let ok = p.availability().is_ok();
            lines.push(Line::from(vec![
                Span::styled(format!("  {} ", p.name()), t.bold_accent()),
                Span::styled(format!("v{version} "), t.muted_style()),
                Span::styled(
                    if ok { "ready" } else { "unavailable" },
                    Style::default().fg(if ok { t.success } else { t.error }),
                ),
                Span::styled(
                    format!(
                        "  [{}{}{}{}]",
                        if caps.playlists { "playlists " } else { "" },
                        if caps.format_selection { "formats " } else { "" },
                        if caps.pause { "pause " } else { "" },
                        if caps.merge { "merge" } else { "" },
                    ),
                    t.muted_style(),
                ),
            ]));
        }
        for w in &app.provider_warnings {
            lines.push(Line::styled(format!("⚠ {w}"), Style::default().fg(t.warning)));
        }
    }
    f.render_widget(
        Paragraph::new(Text::from(lines))
            .block(titled_block("Status", t))
            .wrap(Wrap { trim: true }),
        chunks[1],
    );
}

pub fn render_info(f: &mut Frame, app: &mut App, area: Rect) {
    let t = app.theme.clone();
    let Some(m) = &app.metadata else {
        f.render_widget(Paragraph::new("no metadata").block(titled_block("Media info", &t)), area);
        return;
    };
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(10), Constraint::Min(0)])
        .split(area);

    let mut lines = vec![
        Line::styled(m.title.clone(), t.bold_accent()),
        Line::from(vec![
            Span::styled("uploader: ", t.muted_style()),
            Span::styled(
                m.uploader.clone().unwrap_or_else(|| "unknown".into()),
                Style::default().fg(t.text),
            ),
            Span::styled("   duration: ", t.muted_style()),
            Span::styled(
                m.duration.map(utils::fmt_duration).unwrap_or_else(|| "?".into()),
                Style::default().fg(t.text),
            ),
            Span::styled("   date: ", t.muted_style()),
            Span::styled(
                m.upload_date.clone().unwrap_or_else(|| "?".into()),
                Style::default().fg(t.text),
            ),
        ]),
        Line::from(vec![
            Span::styled("extractor: ", t.muted_style()),
            Span::styled(m.extractor.clone().unwrap_or_default(), Style::default().fg(t.text)),
            Span::styled("   formats: ", t.muted_style()),
            Span::styled(m.formats.len().to_string(), Style::default().fg(t.text)),
            Span::styled("   subs: ", t.muted_style()),
            Span::styled(
                if m.subtitle_langs.is_empty() {
                    "none".to_string()
                } else {
                    m.subtitle_langs.join(",")
                },
                Style::default().fg(t.text),
            ),
            Span::styled("   auto-subs: ", t.muted_style()),
            Span::styled(
                if m.auto_subtitle_langs.is_empty() {
                    "none".into()
                } else {
                    format!("{} langs", m.auto_subtitle_langs.len())
                },
                Style::default().fg(t.text),
            ),
        ]),
    ];
    if let Some(d) = &m.description {
        lines.push(Line::from(""));
        for l in d.lines().take(4) {
            lines.push(Line::styled(l.to_string(), t.muted_style()));
        }
    }
    f.render_widget(
        Paragraph::new(Text::from(lines))
            .block(titled_block("Media info", &t))
            .wrap(Wrap { trim: true }),
        chunks[0],
    );

    if m.is_playlist {
        let mut items =
            vec![ListItem::new(format!("▶ Entire playlist ({} items)", m.entries.len()))];
        for e in &m.entries {
            let dur = e.duration.map(utils::fmt_duration).unwrap_or_default();
            items.push(ListItem::new(format!("{:02}. {}  {dur}", e.index, e.title)));
        }
        let mut state = ListState::default();
        state.select(Some(app.info_sel.min(items.len().saturating_sub(1))));
        let list = List::new(items)
            .block(titled_block("Playlist — Enter downloads selection", &t))
            .highlight_style(t.selection_style())
            .highlight_symbol("▶ ");
        f.render_stateful_widget(list, chunks[1], &mut state);
    } else {
        let sel = app.pending_request.as_ref().map(|r| r.selection.summary()).unwrap_or_default();
        let body = Text::from(vec![
            Line::styled(
                "f  → open the format table (sort, filter, pick video/audio independently)",
                Style::default().fg(t.text),
            ),
            Line::styled("Enter → configure and start the download", Style::default().fg(t.text)),
            Line::from(""),
            Line::from(vec![
                Span::styled("current selection: ", t.muted_style()),
                Span::styled(sel, Style::default().fg(t.accent2)),
            ]),
        ]);
        f.render_widget(Paragraph::new(body).block(titled_block("Next", &t)), chunks[1]);
    }
}
