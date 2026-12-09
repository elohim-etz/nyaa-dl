use ratatui::style::Style;
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Wrap};
use ratatui::Frame;

use crate::app::App;
use crate::utils;

use super::centered_rect;

pub fn render_help(f: &mut Frame, app: &App) {
    let t = &app.theme;
    let area = centered_rect(72, 84, f.area());
    f.render_widget(Clear, area);
    let text = Text::from(vec![
        Line::styled("Global", t.bold_accent()),
        Line::raw("  1..5 / Tab      switch screens          ?  help        q / Ctrl+C  quit"),
        Line::raw("  j/k or ↑/↓      move                    Esc            back / close"),
        Line::raw(""),
        Line::styled("Add URL", t.bold_accent()),
        Line::raw("  type/paste URL, Enter fetch metadata, Ctrl+U clear"),
        Line::raw(""),
        Line::styled("Media info", t.bold_accent()),
        Line::raw("  f formats · Enter download (playlist: select item or header for all)"),
        Line::raw(""),
        Line::styled("Formats", t.bold_accent()),
        Line::raw("  v pick video · a pick audio · b combined · x clear selection"),
        Line::raw("  B best A/V · A best audio · V video-only · m custom yt-dlp expression"),
        Line::raw("  / filter · s cycle sort · r reverse · g/G top/bottom · Enter continue"),
        Line::raw(""),
        Line::styled("Download options", t.bold_accent()),
        Line::raw("  Enter/Space edit field · d start download · f back to formats"),
        Line::raw("  Advanced yt-dlp args field accepts raw flags (quote-aware)."),
        Line::raw(""),
        Line::styled("Queue / History", t.bold_accent()),
        Line::raw("  p pause/resume · c cancel · r retry · x remove/delete · o open dir"),
        Line::raw("  Enter details · C clear finished (queue)"),
        Line::raw(""),
        Line::styled("Settings", t.bold_accent()),
        Line::raw("  s save & apply · r reload config from disk"),
        Line::raw(""),
        Line::styled("Pause caveat", t.bold_accent()),
        Line::styled(
            "  Pause freezes the yt-dlp process group (SIGSTOP). Long pauses may cause",
            t.muted_style(),
        ),
        Line::styled(
            "  server-side timeouts; yt-dlp then retries/resumes automatically.",
            t.muted_style(),
        ),
        Line::styled("  Press ? / Esc / q to close", t.muted_style()),
    ]);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(t.accent))
        .title(Span::styled(" Help ", t.bold_accent()));
    f.render_widget(Paragraph::new(text).block(block).wrap(Wrap { trim: false }), area);
}

pub fn render_details(f: &mut Frame, app: &App) {
    let t = &app.theme;
    let Some(r) = app.details.and_then(|id| app.records.get(&id)) else { return };
    let area = centered_rect(72, 72, f.area());
    f.render_widget(Clear, area);
    let p = r.progress.as_ref();
    let mut lines = vec![
        Line::styled(r.title().to_string(), t.bold_accent()),
        Line::raw(""),
        Line::raw(format!("url:        {}", r.request.url)),
        Line::raw(format!("provider:   {}", r.request.provider.as_deref().unwrap_or("?"))),
        Line::raw(format!("state:      {}", r.state.label())),
        Line::raw(format!("selection:  {}", r.request.selection.expression())),
        Line::raw(format!("output dir: {}", r.request.output_dir)),
        Line::raw(format!("template:   {}", r.request.filename_template)),
        Line::raw(format!("file:       {}", r.output_path.as_deref().unwrap_or("—"))),
        Line::raw(format!("created:    {} UTC", utils::fmt_epoch(r.created_at))),
        Line::raw(format!(
            "finished:   {}",
            r.finished_at
                .map(|s| format!("{} UTC", utils::fmt_epoch(s)))
                .unwrap_or_else(|| "—".into())
        )),
    ];
    if let Some(p) = p {
        lines.push(Line::raw(format!(
            "progress:   {} / {}  speed {}  eta {}",
            utils::fmt_bytes(p.downloaded_bytes),
            p.total_bytes.map(utils::fmt_bytes).unwrap_or_else(|| "?".into()),
            p.speed_bps.map(utils::fmt_speed).unwrap_or_else(|| "?".into()),
            p.eta_secs.map(utils::fmt_eta).unwrap_or_else(|| "?".into()),
        )));
    }
    if let Some(stage) = &r.stage {
        lines.push(Line::raw(format!("stage:      {stage}")));
    }
    let o = &r.request.options;
    lines.push(Line::raw(format!(
        "options:    merge={} audio={} subs={}/{} embeds(meta/thumb/chap)={}/{}/{}",
        o.merge_container.as_deref().unwrap_or("auto"),
        o.extract_audio.as_deref().unwrap_or("off"),
        o.write_subtitles,
        o.write_auto_subtitles,
        o.embed_metadata,
        o.embed_thumbnail,
        o.embed_chapters
    )));
    if !o.extra_args.is_empty() {
        lines.push(Line::raw(format!("extra args: {}", o.extra_args.join(" "))));
    }
    if let Some(e) = &r.error {
        lines.push(Line::raw(""));
        lines.push(Line::styled(format!("error: {e}"), Style::default().fg(t.error)));
    }
    lines.push(Line::raw(""));
    lines.push(Line::styled("j/k scroll · Esc close", t.muted_style()));
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(t.accent))
        .title(Span::styled(" Download details ", t.bold_accent()));
    f.render_widget(
        Paragraph::new(Text::from(lines))
            .block(block)
            .wrap(Wrap { trim: false })
            .scroll((app.details_scroll, 0)),
        area,
    );
}
