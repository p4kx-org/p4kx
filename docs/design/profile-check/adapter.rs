// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! The P4KX profile over Flieder UI palette and notice roles.

use egui::Margin;
use flieder_egui::design::{Mode, Palette, Preference, Theme};
use flieder_egui::{NoticeStyle, Severity, appearance};

use crate::theme::{desktop, tokens};

/// Resolves absent settings to the installed dark orange profile.
#[must_use]
pub fn resolve(
    preference: Option<Preference>,
    system: Option<Mode>,
    theme: Option<Theme>,
) -> Palette {
    let choice = preference.unwrap_or(Preference::Fixed(Mode::Dark));
    let accent = theme.unwrap_or(Theme::Orange).accent();
    Palette::new(choice.resolve(system, Mode::Dark), accent)
}

/// Pairs the shared notice colours with the desktop tile and padding.
#[must_use]
pub fn notice_style(colours: &Palette, severity: Severity) -> NoticeStyle {
    let mut style = appearance::notice(colours, severity);
    style.radius = tokens::CORNER_TILE;
    style.padding = Margin::from(egui::vec2(tokens::SPACE_4, desktop::NOTICE_PADDING_Y));
    style
}
