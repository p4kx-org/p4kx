// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use egui::{
    Galley, Painter, Rect, Response, Role, Sense, Stroke, TextStyle, TextWrapMode, Ui, WidgetInfo,
    WidgetText, pos2, vec2,
};

use super::focus::focus_ring_square;
use super::text::caps;
use crate::theme::desktop::{
    ACTIVE_BAR, FOCUS_WIDTH, TAB_BAR_PADDING_LEFT, TAB_COUNT_GAP, TAB_PADDING_X, TAB_SIZE,
    TAB_TRACKING,
};
use crate::theme::ink;
use crate::theme::tokens::{CORNER_NONE, TOUCH_TARGET, Weight};

/// One tab of a `.tab-nav` laid out once: its label and an optional `.tab-count`.
#[derive(Clone)]
pub(crate) struct TabLabel {
    name: String,
    label: Arc<Galley>,
    count: Option<Arc<Galley>>,
}

impl TabLabel {
    /// Lays out the tab `name` with `count` after it, if any.
    pub(crate) fn new(ui: &Ui, name: &str, count: Option<&str>) -> Self {
        let caps_galley = |text: &str| {
            WidgetText::from(caps(text, TAB_SIZE, Weight::Bold, TAB_TRACKING)).into_galley(
                ui,
                Some(TextWrapMode::Extend),
                f32::INFINITY,
                TextStyle::Button,
            )
        };
        Self {
            name: name.to_owned(),
            label: caps_galley(name),
            count: count.map(caps_galley),
        }
    }

    fn width(&self) -> f32 {
        let count = self
            .count
            .as_ref()
            .map_or(0.0, |count| TAB_COUNT_GAP + count.size().x);
        TAB_PADDING_X.mul_add(2.0, self.label.size().x + count)
    }
}

/// Shows a `.tab-nav` with `labels`, `current` the selected index; returns the clicked index.
pub(crate) fn tab_bar(ui: &mut Ui, labels: &[String], current: usize) -> Option<usize> {
    tab_bar_reserving(ui, labels, current, 0.0)
}

/// Shows a `.tab-nav` like [`tab_bar`] that leaves `reserve` at its right end to other controls.
pub(crate) fn tab_bar_reserving(
    ui: &mut Ui,
    labels: &[String],
    current: usize,
    reserve: f32,
) -> Option<usize> {
    let laid: Vec<TabLabel> = labels
        .iter()
        .map(|label| TabLabel::new(ui, label, None))
        .collect();
    tabs_reserving(ui, &laid, current, reserve)
}

/// Shows a `.tab-nav` with the tabs laid out already, `current` the selected index; returns the
/// clicked index.
pub(crate) fn tabs(ui: &mut Ui, labels: &[TabLabel], current: usize) -> Option<usize> {
    tabs_reserving(ui, labels, current, 0.0)
}

/// Shows a `.tab-nav` like [`tabs`] that leaves `reserve` at its right end to other controls; tabs
/// that do not fit scroll sideways with the wheel, and the selected tab is scrolled into view.
pub(crate) fn tabs_reserving(
    ui: &mut Ui,
    labels: &[TabLabel],
    current: usize,
    reserve: f32,
) -> Option<usize> {
    let width = ui.available_width();
    let (bar, _) = ui.allocate_exact_size(vec2(width, ink::target(TOUCH_TARGET)), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(bar, CORNER_NONE, ink::bar());
    painter.hline(
        bar.x_range(),
        bar.bottom() - 0.5,
        Stroke::new(1.0, ink::rule()),
    );
    let strip = Rect::from_min_max(
        bar.min,
        pos2((bar.right() - reserve).max(bar.left()), bar.bottom()),
    );
    let painter = ui.painter().with_clip_rect(strip);
    let mut left = strip.left() + TAB_BAR_PADDING_LEFT - scrolled(ui, strip, labels, current);
    let mut clicked = None;
    for (index, tab) in labels.iter().enumerate() {
        let rect = Rect::from_min_size(pos2(left, bar.top()), vec2(tab.width(), bar.height()));
        left = rect.right();
        if !rect.intersects(strip) {
            continue;
        }
        let id = ui.scope_id().with(("tab", index));
        let response = ui.interact(rect.intersect(strip), id, Sense::click());
        let active = index == current;
        response.widget_info(|| WidgetInfo::selected(Role::Tab, true, active, &tab.name));
        paint_tab(ui, &painter, tab, (rect, strip), (active, &response));
        if response.clicked() {
            clicked = Some(index);
        }
    }
    clicked
}

/// Paints `tab` in `rect`, clipped to `strip`; `active` tells the selected tab, `response` its state.
fn paint_tab(
    ui: &Ui,
    painter: &Painter,
    tab: &TabLabel,
    (rect, strip): (Rect, Rect),
    (active, response): (bool, &Response),
) {
    let colour = if active {
        ink::strong()
    } else if response.hovered() {
        ink::text()
    } else {
        ink::muted()
    };
    let label_left = rect.left() + TAB_PADDING_X;
    let centre = |galley: &Galley| rect.center().y - galley.size().y / 2.0;
    painter.galley(
        pos2(label_left, centre(&tab.label)),
        Arc::clone(&tab.label),
        colour,
    );
    if let Some(count) = &tab.count {
        let count_colour = if active {
            ink::accent_hover()
        } else {
            ink::text()
        };
        let at = pos2(
            label_left + tab.label.size().x + TAB_COUNT_GAP,
            centre(count),
        );
        painter.galley(at, Arc::clone(count), count_colour);
    }
    if active {
        let underline = Rect::from_min_max(pos2(rect.left(), rect.bottom() - ACTIVE_BAR), rect.max);
        painter.rect_filled(underline, CORNER_NONE, ink::accent());
    }
    if response.has_focus() {
        focus_ring_square(ui, rect.intersect(strip), ink::accent(), -FOCUS_WIDTH);
    }
}

/// Preserves wheel scrolling until the selection or its position in the strip changes.
fn scrolled(ui: &Ui, strip: Rect, labels: &[TabLabel], current: usize) -> f32 {
    let before: f32 = labels.iter().take(current).map(TabLabel::width).sum();
    let after = before + labels.get(current).map_or(0.0, TabLabel::width);
    let total = TAB_BAR_PADDING_LEFT + labels.iter().map(TabLabel::width).sum::<f32>();
    let most = (total - strip.width()).max(0.0);
    let id = ui.scope_id().with("tab-scroll");
    let geometry = id.with((
        current,
        strip.width().to_bits(),
        before.to_bits(),
        after.to_bits(),
    ));
    let (mut offset, previous) = ui
        .data(|data| data.get_temp::<(f32, egui::Id)>(id))
        .unwrap_or((0.0, egui::Id::NULL));
    if most > 0.0 {
        if previous != geometry {
            offset = offset
                .max(after + TAB_BAR_PADDING_LEFT - strip.width())
                .min(before);
        }
        if ui.rect_contains_pointer(strip) {
            let delta = ui.input(|input| input.smooth_scroll_delta);
            offset -= delta.x + delta.y;
        }
    }
    let offset = offset.clamp(0.0, most);
    ui.data_mut(|data| data.insert_temp(id, (offset, geometry)));
    offset
}
