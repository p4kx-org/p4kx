// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use egui::{Galley, Rect, Role, Sense, Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2};

use crate::{Text, Texts};
use flieder_egui::design::ControlRole;
use flieder_egui::{Action, ControlLayout, feedback};

use super::chip::{self, Tone};
use super::frames::accent_edge;
use super::rows::chevron;
use super::text::{caps, line, paint_left, plain};
use crate::theme::desktop::{
    ACCENT_BAR, CHEVRON, FACT_KEY_GAP, FACT_KEY_SIZE, FACT_KEY_TRACKING, FACT_VALUE_MIN_CHARS,
    FACT_VALUE_SIZE, FACTS_GAP, FACTS_PADDING_X, FACTS_PADDING_Y, KPI_PADDING_X, KPI_PADDING_Y,
    KPI_VALUE_SIZE,
};
use crate::theme::ink;
use crate::theme::tokens::{CORNER_SM, CORNER_TILE, RADIUS_SM, SPACE_1, Weight};

/// One fact of a `.facts-bar`: an upper-case key and a value.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Fact<'a> {
    pub(crate) key: &'a str,
    pub(crate) value: &'a str,
}

/// Shows a `.facts-bar` with `old` and `new`, an accent chevron between them for the direction.
pub(crate) fn facts_bar(ui: &mut Ui, old: Fact<'_>, new: Fact<'_>) {
    let key = |text: &str| caps(text, FACT_KEY_SIZE, Weight::Bold, FACT_KEY_TRACKING);
    let value = |text: &str| plain(text, FACT_VALUE_SIZE, Weight::Bold);
    let galleys = [
        line(ui, key(old.key), f32::INFINITY),
        line(ui, value(old.value), f32::INFINITY),
        line(ui, key(new.key), f32::INFINITY),
        line(ui, value(new.value), f32::INFINITY),
    ];
    let tallest = galleys
        .iter()
        .map(|galley| galley.size().y)
        .fold(CHEVRON, f32::max);
    let height = 2.0f32.mul_add(FACTS_PADDING_Y, tallest);
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    response.widget_info(|| {
        let label = format!("{} {} {} {}", old.key, old.value, new.key, new.value);
        WidgetInfo::labeled(Role::Label, true, label)
    });
    paint_bar(ui, rect);
    let mut left = rect.left() + FACTS_PADDING_X;
    let [old_key, old_value, new_key, new_value] = galleys;
    for (index, (galley, colour)) in [
        (old_key, ink::muted()),
        (old_value, ink::strong()),
        (new_key, ink::muted()),
        (new_value, ink::strong()),
    ]
    .into_iter()
    .enumerate()
    {
        if index == 2 {
            let centre = pos2(left + CHEVRON / 2.0, rect.center().y);
            chevron(ui.painter(), centre, CHEVRON, false, ink::accent());
            left += CHEVRON + FACTS_GAP;
        }
        let width = galley.size().x;
        paint_left(ui, rect.with_min_x(left), galley, colour);
        left += width
            + if index % 2 == 0 {
                FACT_KEY_GAP
            } else {
                FACTS_GAP
            };
    }
}

/// Paints the `radius-sm` bar surface of a `.facts-bar` with its hairline under it, which ends
/// where the corners begin.
fn paint_bar(ui: &Ui, rect: Rect) {
    let painter = ui.painter();
    painter.rect_filled(rect, CORNER_SM, ink::bar());
    painter.hline(
        rect.x_range().shrink(RADIUS_SM),
        rect.bottom() - 0.5,
        Stroke::new(1.0, ink::rule()),
    );
}

/// The laid-out facts of a `.facts-bar` without a direction, kept across frames.
pub(crate) struct FactsStrip {
    facts: Vec<(Arc<Galley>, Arc<Galley>)>,
    label: String,
    height: f32,
}

impl FactsStrip {
    /// Lays `facts` out as upper-case keys followed by their values.
    pub(crate) fn lay_out(ui: &Ui, facts: &[Fact<'_>]) -> Self {
        let laid: Vec<(Arc<Galley>, Arc<Galley>)> = facts
            .iter()
            .map(|fact| {
                let key = caps(fact.key, FACT_KEY_SIZE, Weight::Bold, FACT_KEY_TRACKING);
                let value = plain(fact.value, FACT_VALUE_SIZE, Weight::Bold);
                (line(ui, key, f32::INFINITY), line(ui, value, f32::INFINITY))
            })
            .collect();
        let tallest = laid
            .iter()
            .map(|(key, value)| key.size().y.max(value.size().y))
            .fold(0.0, f32::max);
        let label = facts
            .iter()
            .map(|fact| format!("{} {}", fact.key, fact.value))
            .collect::<Vec<_>>()
            .join(" ");
        Self {
            facts: laid,
            label,
            height: 2.0f32.mul_add(FACTS_PADDING_Y, tallest),
        }
    }

    /// Returns the width the facts take from the left edge of the bar to the end of the last.
    pub(crate) fn width(&self) -> f32 {
        let facts: f32 = self
            .facts
            .iter()
            .map(|(key, value)| key.size().x + FACT_KEY_GAP + value.size().x + FACTS_GAP)
            .sum();
        FACTS_PADDING_X + facts
    }

    pub(crate) fn show(&self, ui: &mut Ui, texts: &Texts) -> Rect {
        self.show_with(ui, texts, false, |_| {})
    }

    /// The detail action exposes hidden values and optional field origins without hovering.
    pub(crate) fn show_with(
        &self,
        ui: &mut Ui,
        texts: &Texts,
        sources: bool,
        details: impl FnOnce(&mut Ui),
    ) -> Rect {
        let width = ui.available_width();
        let overflow = sources || self.width() - FACTS_GAP + FACTS_PADDING_X > width;
        let height = if overflow {
            self.height.max(2.0f32.mul_add(
                SPACE_1,
                ControlLayout::new(ui, ControlRole::Toolbar).minimum.y,
            ))
        } else {
            self.height
        };
        let (id, rect) = ui.allocate_space(vec2(width, height));
        paint_bar(ui, rect);
        let mut limit = rect.right() - FACTS_PADDING_X;
        if overflow {
            let title = texts.get(Text::PreviewFacts);
            let action = Action::toolbar(id.with("all"), "…").accessible_name(&title);
            let inset = rect.shrink(SPACE_1);
            let start = (inset.right() - action.width(ui).ceil()).max(inset.left());
            let mut slot = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(inset.with_min_x(start))
                    .layout(egui::Layout::right_to_left(egui::Align::Center)),
            );
            let opener = slot.add(action);
            limit = opener.rect.left() - FACT_KEY_GAP;
            super::details::show(ui, texts, &opener, &title, |ui| {
                for (index, (key, value)) in self.facts.iter().enumerate() {
                    let property =
                        feedback::Property::new(id.with(index), key.text(), Some(value.text()), "");
                    let _ = property.show(ui);
                }
                if sources {
                    ui.strong(texts.get(Text::FieldSources));
                    details(ui);
                }
            });
        }
        let caption = rect.with_max_x(limit.max(rect.left()));
        ui.interact(caption, id, Sense::hover())
            .widget_info(|| WidgetInfo::labeled(Role::Label, true, &self.label));
        self.paint(ui, rect, limit);
        rect
    }

    fn paint(&self, ui: &Ui, rect: Rect, limit: f32) {
        let mut left = rect.left() + FACTS_PADDING_X;
        for (key, value) in &self.facts {
            let key_width = key.size().x;
            let after_key = left + key_width + FACT_KEY_GAP;
            let room = limit - after_key;
            if room < value.size().x.min(FACT_VALUE_SIZE * FACT_VALUE_MIN_CHARS) {
                break;
            }
            paint_left(ui, rect.with_min_x(left), Arc::clone(key), ink::muted());
            let value = if value.size().x > room {
                line(ui, plain(value.text(), FACT_VALUE_SIZE, Weight::Bold), room)
            } else {
                Arc::clone(value)
            };
            let value_width = value.size().x;
            paint_left(ui, rect.with_min_x(after_key), value, ink::strong());
            left = after_key + value_width + FACTS_GAP;
        }
    }
}

/// Shows a `.kpi-total` tile of `width` with the chip `label` in `tone` and the `value`.
pub(crate) fn kpi_tile(ui: &mut Ui, label: &str, value: &str, tone: Tone, width: f32) {
    let badge = chip::badge(label, tone);
    let value_galley = line(ui, plain(value, KPI_VALUE_SIZE, Weight::Bold), width);
    let chip_height = 2.0f32.mul_add(
        ui.spacing().button_padding.y,
        ui.text_style_height(&egui::TextStyle::Body),
    );
    let chip_width = badge.width(ui);
    let inline = ink::branded()
        && chip_width + value_galley.size().x + ink::gap() <= 2.0f32.mul_add(-KPI_PADDING_X, width);
    let content = if inline {
        chip_height.max(value_galley.size().y)
    } else {
        chip_height + value_galley.size().y + SPACE_1 / 2.0
    };
    let height = 2.0f32.mul_add(KPI_PADDING_Y, content);
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, format!("{label} {value}")));
    let painter = ui.painter();
    painter.rect(
        rect,
        CORNER_TILE,
        ink::card(),
        Stroke::new(1.0, ink::rule()),
        StrokeKind::Inside,
    );
    let bar = Rect::from_min_size(rect.min, vec2(ACCENT_BAR, rect.height()));
    accent_edge(painter, (rect, CORNER_TILE), bar, ink::accent());
    let inner = rect.shrink2(vec2(KPI_PADDING_X, KPI_PADDING_Y));
    chip::paint(
        ui,
        pos2(
            inner.left(),
            if inline {
                inner.center().y
            } else {
                inner.top() + chip_height / 2.0
            },
        ),
        label,
        tone,
    );
    ui.painter().galley(
        if inline {
            pos2(
                inner.right() - value_galley.size().x,
                inner.center().y - value_galley.size().y / 2.0,
            )
        } else {
            pos2(inner.left(), inner.top() + chip_height + SPACE_1 / 2.0)
        },
        value_galley,
        ink::strong(),
    );
}
