// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use egui::{
    Align, Color32, Galley, Layout, Pos2, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui,
    WidgetInfo, pos2, vec2,
};

use super::focus::focus_ring;
use crate::theme::desktop::{
    FOCUS_OFFSET, PAGE_BUTTON_PADDING_X, PAGE_CHEVRON, PAGE_DISABLED_OPACITY, PAGE_GAP,
    PAGE_STATUS_PADDING_X,
};
use crate::theme::ink;
use crate::theme::tokens::{CORNER_CONTROL, TOUCH_TARGET};

/// The accessible names of the page buttons and of the page status.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PageNames<'a> {
    pub(crate) first: &'a str,
    pub(crate) previous: &'a str,
    pub(crate) next: &'a str,
    pub(crate) last: &'a str,
    pub(crate) status: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    First,
    Previous,
    Next,
    Last,
}

/// Shows a `.pagination` for `page` of `pages`, counted from 0, with `status` as the laid-out
/// `.page-status`; returns the page a button asks for.
pub(crate) fn pagination(
    ui: &mut Ui,
    (page, pages): (usize, usize),
    status: Arc<Galley>,
    names: PageNames<'_>,
) -> Option<usize> {
    let last = pages.saturating_sub(1);
    let mut asked = None;
    let status_width = PAGE_STATUS_PADDING_X.mul_add(2.0, status.size().x);
    let buttons: f32 = [Step::First, Step::Previous, Step::Next, Step::Last]
        .into_iter()
        .map(button_width)
        .sum();
    let size = vec2(
        PAGE_GAP.mul_add(4.0, buttons + status_width),
        ink::target(TOUCH_TARGET),
    );
    let layout = Layout::left_to_right(Align::Center);
    ui.allocate_ui_with_layout(size, layout, |ui| {
        ui.spacing_mut().item_spacing.x = PAGE_GAP;
        for (step, name, enabled) in [
            (Step::First, names.first, page > 0),
            (Step::Previous, names.previous, page > 0),
        ] {
            if page_button(ui, step, name, enabled).clicked() {
                asked = Some(if step == Step::First { 0 } else { page - 1 });
            }
        }
        let (rect, response) = ui.allocate_exact_size(
            vec2(status_width, ink::target(TOUCH_TARGET)),
            Sense::hover(),
        );
        response.widget_info(|| WidgetInfo::labeled(Role::Label, true, names.status));
        let at = pos2(
            rect.left() + PAGE_STATUS_PADDING_X,
            rect.center().y - status.size().y / 2.0,
        );
        ui.painter().galley(at, status, ink::text());
        for (step, name, enabled) in [
            (Step::Next, names.next, page < last),
            (Step::Last, names.last, page < last),
        ] {
            if page_button(ui, step, name, enabled).clicked() {
                asked = Some(if step == Step::Last { last } else { page + 1 });
            }
        }
    });
    asked
}

/// The overlap of the two chevrons of the first and last page buttons, `margin-left: -6px`.
const DOUBLE_OVERLAP: f32 = 6.0;

#[test]
fn disabled_pages_have_a_distinct_mark_in_both_contrast_modes() {
    use crate::theme::{self, Profile};
    use egui_kittest::Harness;
    use flieder_egui::design::{Mode, Preference};

    let mut harness = Harness::builder()
        .with_context_setup(theme::apply)
        .with_size([110.0, 70.0])
        .build_ui_state(
            |ui, state: &mut (Mode, bool)| {
                let profile = Profile {
                    mode: Preference::Fixed(state.0),
                    ..Default::default()
                };
                theme::paint(ui, profile, theme::Platform::default(), |ui, _| {
                    page_button(ui, Step::First, "First page", state.1);
                });
            },
            (Mode::Dark, true),
        );
    for mode in Mode::ALL {
        let mut lines = |enabled| {
            *harness.state_mut() = (mode, enabled);
            harness.run_steps(3);
            harness
                .output()
                .shapes
                .iter()
                .filter(|s| matches!(s.shape, egui::Shape::LineSegment { .. }))
                .count()
        };
        assert!(lines(false) > lines(true), "{mode:?}");
    }
}

/// Returns the width of the icon of `step`: one chevron, or two overlapping ones.
fn icon_width(step: Step) -> f32 {
    if matches!(step, Step::First | Step::Last) {
        2.0f32.mul_add(PAGE_CHEVRON, -DOUBLE_OVERLAP)
    } else {
        PAGE_CHEVRON
    }
}

fn button_width(step: Step) -> f32 {
    PAGE_BUTTON_PADDING_X
        .mul_add(2.0, icon_width(step))
        .max(ink::target(TOUCH_TARGET))
}

fn page_button(ui: &mut Ui, step: Step, name: &str, enabled: bool) -> Response {
    let double = matches!(step, Step::First | Step::Last);
    let width = button_width(step);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(vec2(width, ink::target(TOUCH_TARGET)), sense);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, name));
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let hover = ui.ctx().animate_bool_with_time(
        response.id,
        enabled && response.hovered(),
        ui.style().animation_time,
    );
    let dim = |colour: Color32| {
        if enabled {
            colour
        } else {
            ink::disabled(colour, PAGE_DISABLED_OPACITY)
        }
    };
    let border = dim(ink::border().lerp_to_gamma(ink::accent(), hover));
    let colour = dim(ink::text().lerp_to_gamma(ink::accent(), hover));
    let painter = ui.painter();
    painter.rect_filled(rect, CORNER_CONTROL, dim(ink::control()));
    painter.rect_stroke(
        rect,
        CORNER_CONTROL,
        Stroke::new(ink::edge(), border),
        StrokeKind::Inside,
    );
    let left = matches!(step, Step::First | Step::Previous);
    let icon = Rect::from_center_size(rect.center(), vec2(icon_width(step), PAGE_CHEVRON));
    chevron(ui, icon.min, left, colour);
    if double {
        let second = pos2(icon.min.x + PAGE_CHEVRON - DOUBLE_OVERLAP, icon.min.y);
        chevron(ui, second, left, colour);
    }
    if !enabled {
        super::indicator::unavailable(ui, rect);
    } else if response.has_focus() {
        focus_ring(ui, rect, ink::accent(), FOCUS_OFFSET);
    }
    response
}

/// Paints the theme's chevron icon, `M15 6l-6 6 6 6` or its mirror on a 24 grid
/// stroked 2, at the icon size with its top left at `at`.
pub(crate) fn chevron(ui: &Ui, at: Pos2, left: bool, colour: Color32) {
    let unit = PAGE_CHEVRON / 24.0;
    let point = |x: f32, y: f32| pos2(x.mul_add(unit, at.x), y.mul_add(unit, at.y));
    let (outer, tip) = if left { (15.0, 9.0) } else { (9.0, 15.0) };
    let stroke = Stroke::new(2.0 * unit, colour);
    let middle = point(tip, 12.0);
    ui.painter()
        .line_segment([point(outer, 6.0), middle], stroke);
    ui.painter()
        .line_segment([middle, point(outer, 18.0)], stroke);
}
