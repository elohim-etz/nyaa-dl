//! Keyboard dispatch. Priority: confirm → help → details → editor →
//! URL input screen → global shortcuts → screen-specific keys.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::app::input::TextInput;
use crate::core::models::{DownloadId, DownloadState};
use crate::downloads::manager::ManagerCommand;

use super::forms::FieldKind;
use super::{App, ConfirmAction, EditTarget, Editor, Level, Screen};

pub async fn handle_key(app: &mut App, key: KeyEvent) {
    // 1. Confirmation dialog
    if app.confirm.is_some() {
        match key.code {
            KeyCode::Char('y') | KeyCode::Enter => {
                if let Some(c) = app.confirm.take() {
                    execute_confirm(app, c.action).await;
                }
            }
            KeyCode::Char('n') | KeyCode::Esc => app.confirm = None,
            _ => {}
        }
        return;
    }
    // 2. Help overlay
    if app.help {
        if matches!(key.code, KeyCode::Esc | KeyCode::Char('?' | 'q') | KeyCode::Enter) {
            app.help = false;
        }
        return;
    }
    // 3. Details popup
    if app.details.is_some() {
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') | KeyCode::Enter => app.details = None,
            KeyCode::Char('j') | KeyCode::Down => {
                app.details_scroll = app.details_scroll.saturating_add(1);
            }
            KeyCode::Char('k') | KeyCode::Up => {
                app.details_scroll = app.details_scroll.saturating_sub(1);
            }
            _ => {}
        }
        return;
    }
    // 4. Inline editor bar
    if app.editor.is_some() {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Esc => app.editor = None,
            KeyCode::Enter => {
                if let Some(ed) = app.editor.take() {
                    let value = ed.input.value();
                    match ed.target {
                        EditTarget::FormatFilter => {
                            app.format_filter = value;
                            app.recompute_formats();
                        }
                        EditTarget::CustomExpr => {
                            let v = value.trim().to_string();
                            if v.is_empty() {
                                app.custom_expr = None;
                            } else {
                                app.custom_expr = Some(v);
                                app.sel_video = None;
                                app.sel_audio = None;
                            }
                        }
                        EditTarget::OptionField(i) => {
                            if let Some(form) = &mut app.options_form {
                                if let Some(f) = form.fields.get_mut(i) {
                                    f.value = value;
                                }
                            }
                        }
                        EditTarget::SettingsField(i) => {
                            if let Some(form) = &mut app.settings_form {
                                if let Some(f) = form.fields.get_mut(i) {
                                    f.value = value;
                                }
                            }
                        }
                    }
                }
            }
            KeyCode::Char('u') if ctrl => {
                if let Some(ed) = &mut app.editor {
                    ed.input.clear();
                }
            }
            KeyCode::Char(c) if !ctrl => {
                if let Some(ed) = &mut app.editor {
                    ed.input.insert(c);
                }
            }
            KeyCode::Backspace => {
                if let Some(ed) = &mut app.editor {
                    ed.input.backspace();
                }
            }
            KeyCode::Delete => {
                if let Some(ed) = &mut app.editor {
                    ed.input.delete();
                }
            }
            KeyCode::Left => {
                if let Some(ed) = &mut app.editor {
                    ed.input.left();
                }
            }
            KeyCode::Right => {
                if let Some(ed) = &mut app.editor {
                    ed.input.right();
                }
            }
            KeyCode::Home => {
                if let Some(ed) = &mut app.editor {
                    ed.input.home();
                }
            }
            KeyCode::End => {
                if let Some(ed) = &mut app.editor {
                    ed.input.end();
                }
            }
            _ => {}
        }
        return;
    }
    // 5. URL input screen consumes typing before global shortcuts
    if app.screen == Screen::Add {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Enter => app.submit_url(),
            KeyCode::Esc => app.goto(Screen::Dashboard),
            KeyCode::Tab => app.cycle_screen(true),
            KeyCode::Char('u') if ctrl => app.url_input.clear(),
            KeyCode::Char('c') if ctrl => app.initiate_quit(false),
            KeyCode::Char(c) if !ctrl => app.url_input.insert(c),
            KeyCode::Backspace => app.url_input.backspace(),
            KeyCode::Delete => app.url_input.delete(),
            KeyCode::Left => app.url_input.left(),
            KeyCode::Right => app.url_input.right(),
            KeyCode::Home => app.url_input.home(),
            KeyCode::End => app.url_input.end(),
            _ => {}
        }
        return;
    }
    // 6. Global shortcuts
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    match key.code {
        KeyCode::Char('c') if ctrl => {
            app.initiate_quit(false);
            return;
        }
        KeyCode::Char('?') => {
            app.help = true;
            return;
        }
        KeyCode::Char('q') => {
            app.initiate_quit(false);
            return;
        }
        KeyCode::Char('1') => {
            app.goto(Screen::Dashboard);
            return;
        }
        KeyCode::Char('2') => {
            app.goto(Screen::Add);
            return;
        }
        KeyCode::Char('3') => {
            app.goto(Screen::Queue);
            return;
        }
        KeyCode::Char('4') => {
            app.goto(Screen::History);
            return;
        }
        KeyCode::Char('5') => {
            app.goto(Screen::Settings);
            return;
        }
        KeyCode::Tab => {
            app.cycle_screen(true);
            return;
        }
        KeyCode::BackTab => {
            app.cycle_screen(false);
            return;
        }
        _ => {}
    }
    // 7. Screen-specific
    match app.screen {
        Screen::Dashboard => dashboard_keys(app, key),
        Screen::Info => info_keys(app, key),
        Screen::Formats => formats_keys(app, key),
        Screen::Options => options_keys(app, key),
        Screen::Queue => queue_keys(app, key),
        Screen::History => history_keys(app, key),
        Screen::Settings => settings_keys(app, key).await,
        Screen::Add => {}
    }
    if let Some(id) = app.pending_open.take() {
        app.open_dir_for(id).await;
    }
}

async fn execute_confirm(app: &mut App, action: ConfirmAction) {
    match action {
        ConfirmAction::Quit => app.initiate_quit(true),
        ConfirmAction::Start(req) => app.do_start(*req),
        ConfirmAction::Cancel(id) => app.manager.send(ManagerCommand::Cancel(id)),
        ConfirmAction::RemoveFromQueue(id) => app.manager.send(ManagerCommand::Remove(id)),
        ConfirmAction::DeleteRecord(id) => app.manager.send(ManagerCommand::Delete(id)),
        ConfirmAction::ClearCompleted => app.manager.send(ManagerCommand::ClearCompleted),
    }
}

fn dashboard_keys(app: &mut App, key: KeyEvent) {
    let active: Vec<DownloadId> = app
        .records
        .values()
        .filter(|r| r.state.is_active() || r.state == DownloadState::Pending)
        .map(|r| r.id)
        .collect();
    match key.code {
        KeyCode::Char('a') => app.goto(Screen::Add),
        KeyCode::Char('j') | KeyCode::Down => {
            app.dash_sel = (app.dash_sel + 1).min(active.len().saturating_sub(1));
        }
        KeyCode::Char('k') | KeyCode::Up => app.dash_sel = app.dash_sel.saturating_sub(1),
        KeyCode::Enter => app.goto(Screen::Queue),
        _ => {}
    }
}

fn info_keys(app: &mut App, key: KeyEvent) {
    let entries = app.metadata.as_ref().map(|m| m.entries.len()).unwrap_or(0);
    let is_playlist = app.metadata.as_ref().is_some_and(|m| m.is_playlist);
    match key.code {
        KeyCode::Char('j') | KeyCode::Down if is_playlist => {
            app.info_sel = (app.info_sel + 1).min(entries);
        }
        KeyCode::Char('k') | KeyCode::Up if is_playlist => {
            app.info_sel = app.info_sel.saturating_sub(1);
        }
        KeyCode::Char('f') => app.enter_formats(),
        KeyCode::Enter => {
            let entry = if is_playlist && app.info_sel > 0 { Some(app.info_sel) } else { None };
            app.enter_options(entry);
        }
        KeyCode::Esc => app.goto(Screen::Add),
        _ => {}
    }
}

fn selected_format_id(app: &App) -> Option<String> {
    let idx = app.format_table.selected()?;
    let &fi = app.format_view.get(idx)?;
    app.metadata.as_ref()?.formats.get(fi).map(|f| f.format_id.clone())
}

fn formats_keys(app: &mut App, key: KeyEvent) {
    match key.code {
        KeyCode::Char('j') | KeyCode::Down => {
            let len = app.format_view.len();
            if len > 0 {
                let i = app.format_table.selected().unwrap_or(0);
                app.format_table.select(Some((i + 1).min(len - 1)));
            }
        }
        KeyCode::Char('k') | KeyCode::Up => {
            if app.format_view.is_empty() {
                return;
            }
            let i = app.format_table.selected().unwrap_or(0);
            app.format_table.select(Some(i.saturating_sub(1)));
        }
        KeyCode::Char('g') | KeyCode::Home => {
            if !app.format_view.is_empty() {
                app.format_table.select(Some(0));
            }
        }
        KeyCode::Char('G') | KeyCode::End => {
            if !app.format_view.is_empty() {
                app.format_table.select(Some(app.format_view.len() - 1));
            }
        }
        KeyCode::Char('s') => {
            app.format_sort = app.format_sort.next();
            app.recompute_formats();
        }
        KeyCode::Char('r') => {
            app.format_reverse = !app.format_reverse;
            app.recompute_formats();
        }
        KeyCode::Char('/') => {
            app.editor = Some(Editor {
                label: "filter".into(),
                input: TextInput::with_value(&app.format_filter),
                target: EditTarget::FormatFilter,
            });
        }
        KeyCode::Char('m') => {
            app.editor = Some(Editor {
                label: "custom format expression".into(),
                input: TextInput::with_value(app.custom_expr.as_deref().unwrap_or("")),
                target: EditTarget::CustomExpr,
            });
        }
        KeyCode::Char('v') | KeyCode::Char('a') | KeyCode::Char('b') => {
            let Some(id) = selected_format_id(app) else { return };
            // Copy the facts we need before mutating app (avoids borrow conflicts).
            let Some((has_video, has_audio)) = app.metadata.as_ref().and_then(|m| {
                m.formats
                    .iter()
                    .find(|f| f.format_id.as_str() == id.as_str())
                    .map(|f| (f.has_video(), f.has_audio()))
            }) else {
                return;
            };
            app.custom_expr = None;
            match key.code {
                KeyCode::Char('v') => {
                    if has_video {
                        app.sel_video = Some(id);
                        if has_audio {
                            app.sel_audio = None;
                        }
                    } else {
                        app.notify(Level::Warn, "this format has no video stream");
                    }
                }
                KeyCode::Char('a') => {
                    if has_audio {
                        if has_video && app.sel_video.as_deref() == Some(id.as_str()) {
                            app.sel_video = None;
                        }
                        app.sel_audio = Some(id);
                    } else {
                        app.notify(Level::Warn, "this format has no audio stream");
                    }
                }
                _ => {
                    if has_video && has_audio {
                        app.sel_video = Some(id);
                        app.sel_audio = None;
                    } else {
                        app.notify(
                            Level::Warn,
                            "b selects a combined format; use v/a for separate streams",
                        );
                    }
                }
            }
        }
        KeyCode::Char('x') => {
            app.sel_video = None;
            app.sel_audio = None;
            app.custom_expr = None;
        }
        KeyCode::Char('B') => {
            app.sel_video = None;
            app.sel_audio = None;
            app.custom_expr = None;
            app.notify(Level::Info, "preset: best video + best audio");
        }
        KeyCode::Char('A') => {
            app.sel_video = None;
            app.sel_audio = None;
            app.custom_expr = Some("bestaudio/best".into());
            app.notify(Level::Info, "preset: best audio only");
        }
        KeyCode::Char('V') => {
            app.sel_video = None;
            app.sel_audio = None;
            app.custom_expr = Some("bestvideo".into());
            app.notify(Level::Info, "preset: video only");
        }
        KeyCode::Enter => {
            let selection = app.current_selection();
            if let Some(req) = &mut app.pending_request {
                req.selection = selection;
            }
            app.enter_options(None);
        }
        KeyCode::Esc => app.goto(Screen::Info),
        _ => {}
    }
}

fn form_keys(app: &mut App, key: KeyEvent, is_settings: bool) -> Option<&'static str> {
    let form = if is_settings { app.settings_form.as_mut()? } else { app.options_form.as_mut()? };
    match key.code {
        KeyCode::Char('j') | KeyCode::Down => {
            form.down();
            None
        }
        KeyCode::Char('k') | KeyCode::Up => {
            form.up();
            None
        }
        KeyCode::Char(' ') => {
            form.toggle();
            None
        }
        KeyCode::Enter => {
            let f = form.selected().cloned()?;
            let idx = form.sel;
            match f.kind {
                FieldKind::Bool | FieldKind::Cycle(_) => {
                    form.toggle();
                    None
                }
                FieldKind::Text => {
                    app.editor = Some(Editor {
                        label: f.label.to_string(),
                        input: TextInput::with_value(&f.value),
                        target: if is_settings {
                            EditTarget::SettingsField(idx)
                        } else {
                            EditTarget::OptionField(idx)
                        },
                    });
                    None
                }
                FieldKind::Action => Some(f.key),
                FieldKind::ReadOnly => None,
            }
        }
        _ => Some(""),
    }
}

fn options_keys(app: &mut App, key: KeyEvent) {
    if key.code == KeyCode::Char('d') {
        app.start_download_flow();
        return;
    }
    if key.code == KeyCode::Char('f') {
        app.enter_formats();
        return;
    }
    if key.code == KeyCode::Esc {
        if app.metadata.as_ref().is_some_and(|m| !m.is_playlist) {
            app.goto(Screen::Formats);
        } else {
            app.goto(Screen::Info);
        }
        return;
    }
    if let Some(action) = form_keys(app, key, false) {
        if action == "start" {
            app.start_download_flow();
        }
    }
}

fn queue_keys(app: &mut App, key: KeyEvent) {
    let view = app.visible_queue();
    let id = view.get(app.queue_sel).copied();
    match key.code {
        KeyCode::Char('j') | KeyCode::Down => {
            app.queue_sel = (app.queue_sel + 1).min(view.len().saturating_sub(1));
        }
        KeyCode::Char('k') | KeyCode::Up => app.queue_sel = app.queue_sel.saturating_sub(1),
        KeyCode::Enter => {
            if let Some(id) = id {
                app.details = Some(id);
                app.details_scroll = 0;
            }
        }
        KeyCode::Char('p') => {
            if let Some(id) = id {
                let state = app.records.get(&id).map(|r| r.state);
                match state {
                    Some(DownloadState::Paused) => app.manager.send(ManagerCommand::Resume(id)),
                    Some(s) if s == DownloadState::Pending || s.is_active() => {
                        app.manager.send(ManagerCommand::Pause(id));
                    }
                    _ => app.notify(Level::Warn, "only active or queued downloads can be paused"),
                }
            }
        }
        KeyCode::Char('c') => {
            if let Some(id) = id {
                if app.records.get(&id).is_some_and(|r| !r.state.is_terminal()) {
                    app.confirm = Some(super::Confirm {
                        message: "Cancel this download? Partial files are kept for resume.".into(),
                        action: ConfirmAction::Cancel(id),
                    });
                }
            }
        }
        KeyCode::Char('r') => {
            if let Some(id) = id {
                if app.records.get(&id).is_some_and(|r| r.state.is_terminal()) {
                    app.manager.send(ManagerCommand::Retry(id));
                }
            }
        }
        KeyCode::Char('x') => {
            if let Some(id) = id {
                app.confirm = Some(super::Confirm {
                    message: "Remove from queue? (history is kept; active downloads are cancelled)"
                        .into(),
                    action: ConfirmAction::RemoveFromQueue(id),
                });
            }
        }
        KeyCode::Char('C') => {
            app.confirm = Some(super::Confirm {
                message: "Clear all finished entries from queue and history?".into(),
                action: ConfirmAction::ClearCompleted,
            });
        }
        KeyCode::Char('o') => {
            if let Some(id) = id {
                app.pending_open = Some(id);
            }
        }
        _ => {}
    }
}

fn history_keys(app: &mut App, key: KeyEvent) {
    let view = app.visible_history();
    let id = view.get(app.history_sel).copied();
    match key.code {
        KeyCode::Char('j') | KeyCode::Down => {
            app.history_sel = (app.history_sel + 1).min(view.len().saturating_sub(1));
        }
        KeyCode::Char('k') | KeyCode::Up => app.history_sel = app.history_sel.saturating_sub(1),
        KeyCode::Enter => {
            if let Some(id) = id {
                app.details = Some(id);
                app.details_scroll = 0;
            }
        }
        KeyCode::Char('r') => {
            if let Some(id) = id {
                app.manager.send(ManagerCommand::Retry(id));
                app.notify(Level::Info, "retry queued");
            }
        }
        KeyCode::Char('x') => {
            if let Some(id) = id {
                app.confirm = Some(super::Confirm {
                    message: "Delete this history record permanently?".into(),
                    action: ConfirmAction::DeleteRecord(id),
                });
            }
        }
        KeyCode::Char('o') => {
            if let Some(id) = id {
                app.pending_open = Some(id);
            }
        }
        _ => {}
    }
}

async fn settings_keys(app: &mut App, key: KeyEvent) {
    match key.code {
        KeyCode::Char('s') => {
            app.save_settings().await;
            return;
        }
        KeyCode::Char('r') => {
            app.reload_settings();
            return;
        }
        KeyCode::Esc => {
            app.goto(Screen::Dashboard);
            return;
        }
        _ => {}
    }
    if let Some(action) = form_keys(app, key, true) {
        match action {
            "save" => app.save_settings().await,
            "reload" => app.reload_settings(),
            _ => {}
        }
    }
}
