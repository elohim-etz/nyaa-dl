//! Built-in themes. "mocha" is Catppuccin Mocha.

use ratatui::style::{Color, Modifier, Style};

#[derive(Clone, Debug)]
pub struct Theme {
    pub name: &'static str,
    pub text: Color,
    pub muted: Color,
    pub accent: Color,
    pub accent2: Color,
    pub success: Color,
    pub warning: Color,
    pub error: Color,
    pub border: Color,
    pub selection_bg: Color,
    pub selection_fg: Color,
}

impl Theme {
    pub fn by_name(name: &str) -> Theme {
        match name {
            "mocha" => Theme {
                name: "mocha",
                text: Color::Rgb(205, 214, 244),
                muted: Color::Rgb(127, 132, 156),
                accent: Color::Rgb(137, 180, 250),
                accent2: Color::Rgb(203, 166, 247),
                success: Color::Rgb(166, 227, 161),
                warning: Color::Rgb(249, 226, 175),
                error: Color::Rgb(243, 139, 168),
                border: Color::Rgb(88, 91, 112),
                selection_bg: Color::Rgb(49, 50, 68),
                selection_fg: Color::Rgb(205, 214, 244),
            },
            _ => Theme {
                name: "default",
                text: Color::White,
                muted: Color::DarkGray,
                accent: Color::Cyan,
                accent2: Color::Magenta,
                success: Color::Green,
                warning: Color::Yellow,
                error: Color::Red,
                border: Color::DarkGray,
                selection_bg: Color::DarkGray,
                selection_fg: Color::White,
            },
        }
    }

    pub fn accent_style(&self) -> Style {
        Style::default().fg(self.accent)
    }

    pub fn bold_accent(&self) -> Style {
        Style::default().fg(self.accent).add_modifier(Modifier::BOLD)
    }

    pub fn muted_style(&self) -> Style {
        Style::default().fg(self.muted)
    }

    pub fn selection_style(&self) -> Style {
        Style::default().fg(self.selection_fg).bg(self.selection_bg).add_modifier(Modifier::BOLD)
    }

    pub fn state_color(&self, state: crate::core::models::DownloadState) -> Color {
        use crate::core::models::DownloadState as S;
        match state {
            S::Completed => self.success,
            S::Failed => self.error,
            S::Cancelled | S::Paused => self.warning,
            S::Downloading | S::Processing => self.accent,
            S::Pending => self.muted,
        }
    }
}
