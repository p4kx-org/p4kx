// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::epaint::Shadow;
use egui::{
    Align2, Color32, Rect, Response, Role, Sense, Stroke, StrokeKind, TextStyle, TextWrapMode, Ui,
    WidgetInfo, WidgetText, vec2,
};

use flieder_egui::design::ControlRole;
use flieder_egui::{Action, ControlLayout, Density};

use super::focus::focus_ring;
use super::text::caps;
use crate::theme::desktop::{
    ALERT_DANGER_FILL, BUTTON_HEIGHT, BUTTON_PADDING_X, BUTTON_TRACKING, BUTTON_XS_HEIGHT,
    BUTTON_XS_PADDING_X, BUTTON_XS_SIZE, DISABLED_OPACITY, FOCUS_OFFSET, FOCUS_WIDTH, GHOST_HOVER,
    OUTLINE_HOVER, QUIET_DANGER_HOVER,
};
use crate::theme::ink;
use crate::theme::tokens::{CORNER_CONTROL, FS_XS, GLOW_PRIMARY, GLOW_PRIMARY_LG, Weight};

/// A rung of the theme's action hierarchy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// `.btn--cta`, the one filled primary action of a context.
    Cta,
    /// `.btn-outline`, the emphasised secondary action.
    Outline,
    /// `.btn-ghost`, a routine action.
    Ghost,
    /// `.btn-quiet-danger`, a destructive action that only turns red on hover.
    QuietDanger,
    /// `.btn-danger`, the filled red action that confirms a destructive step in a danger modal.
    Danger,
}

/// The size of a button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Size {
    /// A standard action.
    Normal,
    /// A toolbar or table action.
    Compact,
}

/// The pointer state a button is painted in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Phase {
    Rest,
    Hover,
    Pressed,
}

/// The colours of a button in one phase.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Look {
    pub(crate) fill: Color32,
    pub(crate) tint: Color32,
    pub(crate) border: Color32,
    pub(crate) text: Color32,
    pub(crate) glow: Option<Shadow>,
}

/// Returns the colours of `kind` in `phase`, after the desktop spec.
pub(crate) fn look(kind: Kind, phase: Phase) -> Look {
    let none = Color32::TRANSPARENT;
    match (kind, phase) {
        (Kind::Cta, phase) => cta(phase),
        (Kind::Outline, Phase::Rest) => Look {
            fill: none,
            tint: none,
            border: ink::accent(),
            text: ink::accent(),
            glow: None,
        },
        (Kind::Outline, Phase::Hover) => Look {
            fill: none,
            tint: ink::tint(OUTLINE_HOVER, ink::accent()),
            border: ink::accent_hover(),
            text: ink::accent_hover(),
            glow: None,
        },
        (Kind::Ghost, Phase::Rest) => Look {
            fill: ink::control(),
            tint: none,
            border: ink::border(),
            text: ink::text(),
            glow: None,
        },
        (Kind::Ghost, Phase::Hover) => Look {
            fill: none,
            tint: ink::tint(GHOST_HOVER, ink::accent()),
            border: ink::accent(),
            text: ink::accent_hover(),
            glow: None,
        },
        (Kind::QuietDanger, phase) => quiet_danger(phase),
        (Kind::Danger, phase) => danger(phase),
        (Kind::Outline | Kind::Ghost, Phase::Pressed) => Look {
            fill: ink::control(),
            tint: ink::selected(),
            border: ink::accent(),
            text: ink::strong(),
            glow: None,
        },
    }
}

/// Returns the colours of a chosen button: the selected background, border and text of the
/// controls.
fn chosen_look() -> Look {
    Look {
        fill: ink::selected(),
        tint: Color32::TRANSPARENT,
        border: ink::accent(),
        text: ink::strong(),
        glow: None,
    }
}

/// Returns the colours of `.btn-cta` in `phase`.
fn cta(phase: Phase) -> Look {
    let (fill, glow) = match phase {
        Phase::Rest => (ink::accent_fill(), Some(ink::glow(GLOW_PRIMARY))),
        Phase::Hover => (ink::fill_highlight(0.25), Some(ink::glow(GLOW_PRIMARY_LG))),
        Phase::Pressed => (ink::fill_highlight(0.1), None),
    };
    Look {
        fill,
        tint: Color32::TRANSPARENT,
        border: ink::accent(),
        text: ink::on_accent(),
        glow,
    }
}

/// Returns the colours of `.btn-danger` in `phase`: `color-danger` with white text, the hover fill
/// while hovered or pressed.
fn danger(phase: Phase) -> Look {
    let fill = match phase {
        Phase::Rest => ink::danger_fill(),
        Phase::Hover | Phase::Pressed => ink::danger_hover(),
    };
    Look {
        fill,
        tint: Color32::TRANSPARENT,
        border: ink::error(),
        text: Color32::WHITE,
        glow: None,
    }
}

/// Returns the colours of `.btn-quiet-danger` in `phase`.
fn quiet_danger(phase: Phase) -> Look {
    let none = Color32::TRANSPARENT;
    match phase {
        Phase::Rest => Look {
            fill: ink::control(),
            tint: none,
            border: ink::border(),
            text: ink::muted(),
            glow: None,
        },
        Phase::Hover => Look {
            fill: ink::control(),
            tint: ink::status_fill(QUIET_DANGER_HOVER, ink::error()),
            border: ink::error(),
            text: ink::error(),
            glow: None,
        },
        Phase::Pressed => Look {
            fill: ink::control(),
            tint: ink::status_fill(ALERT_DANGER_FILL, ink::error()),
            border: ink::error(),
            text: ink::error(),
            glow: None,
        },
    }
}

impl Look {
    fn blend(self, to: Self, t: f32) -> Self {
        let mix = |a: Color32, b: Color32| a.lerp_to_gamma(b, t);
        Self {
            fill: mix(self.fill, to.fill),
            tint: mix(self.tint, to.tint),
            border: mix(self.border, to.border),
            text: mix(self.text, to.text),
            glow: if t < 0.5 { self.glow } else { to.glow },
        }
    }

    fn dimmed(self) -> Self {
        let dim = |colour: Color32| colour.gamma_multiply(DISABLED_OPACITY);
        Self {
            fill: dim(self.fill),
            tint: dim(self.tint),
            border: dim(self.border),
            text: dim(self.text),
            glow: None,
        }
    }
}

const fn metrics(size: Size) -> (f32, f32, f32) {
    match size {
        Size::Normal => (BUTTON_HEIGHT, BUTTON_PADDING_X, FS_XS),
        Size::Compact => (BUTTON_XS_HEIGHT, BUTTON_XS_PADDING_X, BUTTON_XS_SIZE),
    }
}

fn shared_actions() -> bool {
    ink::branded() || ink::density() != Density::Comfortable
}

fn label_galley(ui: &Ui, size: Size, label: &str) -> std::sync::Arc<egui::Galley> {
    if shared_actions() {
        let layout = ControlLayout::new(ui, ControlRole::Action);
        return WidgetText::from(egui::RichText::new(label).font(layout.font)).into_galley(
            ui,
            Some(TextWrapMode::Extend),
            f32::INFINITY,
            TextStyle::Button,
        );
    }
    let (_, _, font_size) = metrics(size);
    WidgetText::from(caps(label, font_size, Weight::Bold, BUTTON_TRACKING)).into_galley(
        ui,
        Some(TextWrapMode::Extend),
        f32::INFINITY,
        TextStyle::Button,
    )
}

/// Returns the width of a button of `size` with `label`.
pub(crate) fn width(ui: &Ui, size: Size, label: &str) -> f32 {
    width_of(size, &label_galley(ui, size, label))
}

/// Maps a desktop command to its shared action role.
fn action(
    ui: &mut Ui,
    kind: Kind,
    size: Size,
    label: &str,
    enabled: bool,
    selected: Option<bool>,
) -> Response {
    let id = ui.next_auto_id();
    let action = match selected {
        Some(active) => Action::toggle(id, label, active),
        None if kind == Kind::Cta => Action::primary(id, label, &ink::palette()),
        None if matches!(kind, Kind::Danger | Kind::QuietDanger) => Action::destructive(id, label),
        None if size == Size::Compact => Action::toolbar(id, label),
        None => Action::new(id, label),
    };
    ui.add_enabled(enabled, action)
}

/// Shows a command with the accessible name `label`.
pub(crate) fn button(ui: &mut Ui, kind: Kind, size: Size, label: &str, enabled: bool) -> Response {
    if shared_actions() {
        return action(ui, kind, size, label, enabled, None);
    }
    let galley = label_galley(ui, size, label);
    button_laid(ui, (kind, size), (label, galley), enabled)
}

/// Returns the width of a button of `size` whose label is laid out as `galley`.
pub(crate) fn width_of(size: Size, galley: &egui::Galley) -> f32 {
    let (_, padding, _) = metrics(size);
    let padding = if shared_actions() {
        ink::gap()
    } else {
        padding
    };
    ink::target(padding.mul_add(2.0, galley.size().x))
}

/// Lays out `label` as a button of `size` sets it, for [`button_laid`].
pub(crate) fn laid_label(ui: &Ui, size: Size, label: &str) -> std::sync::Arc<egui::Galley> {
    label_galley(ui, size, label)
}

/// Shows a button as [`button`] does with the label laid out before by [`laid_label`].
pub(crate) fn button_laid(
    ui: &mut Ui,
    (kind, size): (Kind, Size),
    (label, galley): (&str, std::sync::Arc<egui::Galley>),
    enabled: bool,
) -> Response {
    button_state(ui, (kind, size), (label, galley), (enabled, None))
}

/// Shows a button as [`button_laid`] does; with `selected` it is a choice that says whether it is
/// chosen: in the selected colours of the controls and as selected for assistive technology.
pub(super) fn button_state(
    ui: &mut Ui,
    (kind, size): (Kind, Size),
    (label, galley): (&str, std::sync::Arc<egui::Galley>),
    (enabled, selected): (bool, Option<bool>),
) -> Response {
    if shared_actions() {
        return action(ui, kind, size, label, enabled, selected);
    }
    let (height, _, _) = metrics(size);
    let desired = vec2(width_of(size, &galley), ink::target(height));
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(desired, sense);
    response.widget_info(|| {
        selected.map_or_else(
            || WidgetInfo::labeled(Role::Button, enabled, label),
            |active| WidgetInfo::selected(Role::Button, enabled, active, label),
        )
    });
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let hover = ui.ctx().animate_bool_with_time(
        response.id,
        enabled && response.hovered(),
        ui.style().animation_time,
    );
    let mut colours = if enabled && response.is_pointer_button_down_on() {
        look(kind, Phase::Pressed)
    } else if selected == Some(true) {
        chosen_look()
    } else {
        look(kind, Phase::Rest).blend(look(kind, Phase::Hover), hover)
    };
    if !enabled {
        colours = colours.dimmed();
    }
    paint(ui, rect, colours);
    let text_at = Align2::CENTER_CENTER
        .align_size_within_rect(galley.size(), rect)
        .min;
    ui.painter().galley(text_at, galley, colours.text);
    if response.has_focus() {
        let ring = if matches!(kind, Kind::Cta | Kind::Danger) {
            ink::strong()
        } else {
            ink::accent()
        };
        focus_ring(ui, rect, ring, FOCUS_OFFSET);
    }
    response
}

/// Shows the ghost `.btn-xs.btn-icon` close cross at `rect`, named `label` for assistive
/// technology.
pub(crate) fn close_icon(ui: &Ui, rect: Rect, label: &str) -> Response {
    let response = ui.interact(rect, ui.scope_id().with("close"), Sense::click());
    ghost_icon(ui, &response, label, |colour| {
        let cross = rect.shrink(rect.width() / 2.0 - FS_XS / 2.0);
        let stroke = Stroke::new(FOCUS_WIDTH, colour);
        ui.painter()
            .line_segment([cross.left_top(), cross.right_bottom()], stroke);
        ui.painter()
            .line_segment([cross.right_top(), cross.left_bottom()], stroke);
    });
    response
}

/// Paints the ghost `.btn-xs.btn-icon` of `response`, named `label` for assistive technology,
/// and calls `icon` with the colour of its glyph.
pub(crate) fn ghost_icon(ui: &Ui, response: &Response, label: &str, icon: impl FnOnce(Color32)) {
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    let phase = if response.is_pointer_button_down_on() {
        Phase::Pressed
    } else if response.hovered() {
        Phase::Hover
    } else {
        Phase::Rest
    };
    let colours = look(Kind::Ghost, phase);
    paint(ui, response.rect, colours);
    icon(colours.text);
    if response.has_focus() {
        focus_ring(ui, response.rect, ink::accent(), FOCUS_OFFSET);
    }
}
/// Paints the fill, tint, border and glow of `look` over `rect` with the control radius.
pub(crate) fn paint(ui: &Ui, rect: Rect, look: Look) {
    let painter = ui.painter();
    if let Some(glow) = look.glow {
        painter.add(glow.as_shape(rect, CORNER_CONTROL));
    }
    painter.rect_filled(rect, CORNER_CONTROL, look.fill);
    painter.rect_filled(rect, CORNER_CONTROL, look.tint);
    painter.rect_stroke(
        rect,
        CORNER_CONTROL,
        Stroke::new(ink::edge(), look.border),
        StrokeKind::Inside,
    );
}
