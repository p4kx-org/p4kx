// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::{Color32, Frame, Id, Margin, Panel, Rect, Response, Ui, vec2};
use flieder_egui::{Notice, NoticeStyle, Severity};

use crate::theme::desktop::NOTICE_ICON;
use crate::theme::ink;
use crate::theme::tokens::{CORNER_TILE, SPACE_3};
use crate::widgets::frames;
use crate::widgets::indicator::warning_icon;

pub(super) fn failure(ui: &mut Ui, id: &'static str, text: &str, foreground: Color32) {
    live(ui, id, text, Severity::Error, foreground);
}

pub(super) fn failure_response(ui: &mut Ui, id: Id, reason: &str) -> Response {
    ui.add(message(id, reason, Severity::Error, ink::error()))
}

pub(super) fn live(
    ui: &mut Ui,
    id: &'static str,
    text: &str,
    severity: Severity,
    foreground: Color32,
) -> Response {
    ui.add(message(Id::unique(id), text, severity, foreground))
}

pub(super) const fn message(
    id: Id,
    text: &str,
    severity: Severity,
    foreground: Color32,
) -> Notice<'_> {
    let style = NoticeStyle {
        background: Color32::TRANSPARENT,
        foreground,
        padding: Margin::ZERO,
        radius: CORNER_TILE,
    };
    Notice::new(text, severity, style).with_id(id)
}

pub(super) fn show(ui: &mut Ui, id: &'static str, notice: &str, detail: Option<&str>) {
    Panel::top(id)
        .frame(Frame::NONE.fill(ink::panel()))
        .show_separator_line(false)
        .show(ui, |ui| {
            frames::warning_alert(ui, |ui| {
                ui.spacing_mut().item_spacing.x = SPACE_3;
                ui.horizontal(|ui| {
                    let (icon, _) = ui
                        .allocate_exact_size(vec2(NOTICE_ICON, NOTICE_ICON), egui::Sense::hover());
                    warning_icon(
                        ui,
                        Rect::from_min_size(icon.min, icon.size()),
                        ink::warning(),
                    );
                    let label = live(ui, id, notice, Severity::Warning, ink::text());
                    if let Some(detail) = detail {
                        label.on_hover_text(detail);
                    }
                });
            });
        });
}
