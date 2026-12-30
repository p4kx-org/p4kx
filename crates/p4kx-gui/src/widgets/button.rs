// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::{Align, Id, Layout, Rect, Response, Ui, UiBuilder};
use flieder_egui::{Action, symbol::Glyph};

use crate::theme::ink;

/// The command's role in its containing view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Cta,
    Outline,
    Ghost,
    QuietDanger,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Size {
    Normal,
    Compact,
}

fn action(id: Id, kind: Kind, size: Size, label: &str) -> Action<'_> {
    match kind {
        Kind::Cta => Action::primary(id, label, &ink::palette()),
        Kind::QuietDanger => Action::quiet_destructive(id, label),
        Kind::Ghost if size == Size::Compact => Action::toolbar(id, label),
        Kind::Ghost => Action::flat(id, label),
        Kind::Outline => Action::new(id, label),
    }
}

pub(crate) fn width(ui: &Ui, size: Size, label: &str) -> f32 {
    action(ui.next_auto_id(), Kind::Ghost, size, label).width(ui)
}

pub(crate) fn button(ui: &mut Ui, kind: Kind, size: Size, label: &str, enabled: bool) -> Response {
    ui.add_enabled(enabled, action(ui.next_auto_id(), kind, size, label))
}

pub(crate) fn symbol(ui: &mut Ui, glyph: Glyph, label: &str) -> Response {
    let id = ui.next_auto_id();
    glyph.show(ui, id, label).unwrap_or_else(|error| {
        log::error!("{error}");
        ui.allocate_response(egui::Vec2::ZERO, egui::Sense::hover())
    })
}

pub(crate) fn close_icon(ui: &mut Ui, rect: Rect, label: &str) -> Response {
    let mut slot = ui.new_child(
        UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    symbol(&mut slot, Glyph::Close, label)
}
