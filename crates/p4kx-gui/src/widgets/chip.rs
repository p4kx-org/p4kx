// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::{Align, Layout, Pos2, Rect, Ui, UiBuilder, pos2};
use flieder_egui::feedback::{Badge, Tone as Emphasis};

/// Status of a comparison or loadout item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tone {
    Success,
    Danger,
    Warning,
    Info,
    Muted,
}

pub(crate) const fn badge(label: &str, tone: Tone) -> Badge<'_> {
    let emphasis = match tone {
        Tone::Success | Tone::Info => Emphasis::Strong,
        Tone::Danger => Emphasis::Error,
        Tone::Warning => Emphasis::Warning,
        Tone::Muted => Emphasis::Normal,
    };
    Badge::new(label, emphasis)
}

/// Fits the passive status into a host-owned cell.
pub(crate) fn paint(ui: &mut Ui, at: Pos2, label: &str, tone: Tone) {
    let bounds = ui.max_rect();
    let cell = Rect::from_min_max(
        pos2(at.x, at.y - crate::theme::desktop::row_height() / 2.0),
        pos2(
            bounds.right(),
            at.y + crate::theme::desktop::row_height() / 2.0,
        ),
    );
    show(ui, cell, label, tone);
}

pub(crate) fn show(ui: &mut Ui, cell: Rect, label: &str, tone: Tone) {
    if !ui.is_rect_visible(cell) || !cell.is_positive() {
        return;
    }
    let mut row = ui.new_child(
        UiBuilder::new()
            .max_rect(cell)
            .layout(Layout::left_to_right(Align::Center)),
    );
    row.shrink_clip_rect(cell);
    badge(label, tone).show(&mut row, cell.width());
}
