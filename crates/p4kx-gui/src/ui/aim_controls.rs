// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use crate::theme::desktop::{AUDIO_CONTROL_GAP, SLIDER_HIT_HEIGHT};
use crate::theme::ink;
use crate::theme::tokens::{FS_XS, Weight};
use crate::widgets::slider::{Steps, slider};
use crate::widgets::text::{line, paint_left, plain};
use crate::widgets::toggle::checkbox;
use crate::{Control, ModelText, Playback, Texts};
use egui::{Sense, Ui, vec2};
use p4kx_extraction::model::{AimDirection, AimMotion, AimTarget};

const DEFAULT_TARGET: [f32; 3] = [0.0, 5.0, 1.6];
const METRES: f32 = 10.0;

/// Keep the list and the controls reachable on narrow work surfaces.
pub(super) fn with_room<R>(ui: &mut Ui, playback: &Playback, view: impl FnOnce(&mut Ui) -> R) -> R {
    use crate::theme::model_metrics::{
        MODEL_AIM_MIN_WIDTH, MODEL_ANIMATIONS_WIDTH, MODEL_OVERLAY_GAP,
    };
    use egui::scroll_area::{DragScroll, ScrollSource};

    let width = MODEL_AIM_MIN_WIDTH + MODEL_OVERLAY_GAP + MODEL_ANIMATIONS_WIDTH;
    if playback.choices() == playback.animations().len() || ui.available_width() >= width {
        return view(ui);
    }
    let height = (ui.available_height() - ui.spacing().scroll.allocated_width()).max(1.0);
    egui::ScrollArea::horizontal()
        .id_salt("aim-view")
        .auto_shrink(false)
        .scroll_source(ScrollSource {
            drag: DragScroll::Never,
            ..ScrollSource::default()
        })
        .show(ui, |ui| {
            ui.set_width(width);
            ui.set_height(height);
            view(ui)
        })
        .inner
}

pub(super) fn show(ui: &mut Ui, texts: &Texts, playback: &Playback) -> Option<Control> {
    ui.spacing_mut().item_spacing.x = AUDIO_CONTROL_GAP;
    let motion = playback.aim_motion()?;
    let mut tracking = motion.tracking().is_some();
    if playback.can_track()
        && checkbox(ui, &mut tracking, &texts.get(ModelText::TrackTarget)).changed()
    {
        return Some(if tracking {
            Control::Target(DEFAULT_TARGET, None)
        } else {
            Control::Aim(AimDirection::default())
        });
    }
    if let AimMotion::Angles(direction) = motion {
        return angles(ui, texts, direction);
    }
    if !playback.can_play()
        && let Some(control) = processing(ui, texts, playback)
    {
        return Some(control);
    }
    target(ui, texts, playback.can_play(), motion.tracking()?)
}

pub(super) fn processing(ui: &mut Ui, texts: &Texts, playback: &Playback) -> Option<Control> {
    const SMOOTH_MS: u16 = 200;
    let mut target = playback.aim_motion()?.tracking()?;
    if playback.can_correct()
        && checkbox(ui, &mut target.procedural, &texts.get(ModelText::AimIk)).changed()
    {
        return Some(Control::Track(target));
    }
    let mut smooth = target.smooth_ms > 0;
    if playback.can_play()
        && checkbox(ui, &mut smooth, &texts.get(ModelText::SmoothTarget)).changed()
    {
        target.smooth_ms = if smooth { SMOOTH_MS } else { 0 };
        return Some(Control::Track(target));
    }
    None
}

fn target(ui: &mut Ui, texts: &Texts, timed: bool, mut path: AimTarget) -> Option<Control> {
    let start = path.start;
    let end = path.end;
    let id = ui.scope_id().with("aim-end");
    let mut moving = end.is_some();
    if timed && checkbox(ui, &mut moving, &texts.get(ModelText::MoveTarget)).changed() {
        ui.data_mut(|data| data.insert_temp(id, moving));
        path.end = moving.then_some(start);
        return Some(Control::Track(path));
    }
    let mut edit_end = moving && ui.data(|data| data.get_temp::<bool>(id)).unwrap_or(true);
    if moving && checkbox(ui, &mut edit_end, &texts.get(ModelText::EndPoint)).changed() {
        ui.data_mut(|data| data.insert_temp(id, edit_end));
    }
    let mut point = if edit_end { end? } else { start };
    let width = ((-2.0_f32).mul_add(AUDIO_CONTROL_GAP, ui.available_width()) / 3.0).max(0.0);
    let mut changed = false;
    for (value, label) in point.iter_mut().zip(["X", "Y", "Z"]) {
        if let Some(new) = adjust(ui, texts, label, *value, Axis::Metres, width) {
            *value = new;
            changed = true;
        }
    }
    if edit_end {
        path.end = Some(point);
    } else {
        path.start = point;
    }
    changed.then_some(Control::Track(path))
}

fn angles(ui: &mut Ui, texts: &Texts, direction: AimDirection) -> Option<Control> {
    let [yaw, pitch] = direction.degrees();
    let width = ((ui.available_width() - AUDIO_CONTROL_GAP) / 2.0).max(0.0);
    let horizontal = adjust(ui, texts, &texts.get(ModelText::Yaw), yaw, Axis::Yaw, width);
    let vertical = adjust(
        ui,
        texts,
        &texts.get(ModelText::Pitch),
        pitch,
        Axis::Pitch,
        width,
    );
    if horizontal.is_none() && vertical.is_none() {
        return None;
    }
    AimDirection::new(horizontal.unwrap_or(yaw), vertical.unwrap_or(pitch)).map(Control::Aim)
}

#[derive(Clone, Copy)]
enum Axis {
    Metres,
    Yaw,
    Pitch,
}

fn adjust(
    ui: &mut Ui,
    texts: &Texts,
    label: &str,
    value: f32,
    axis: Axis,
    width: f32,
) -> Option<f32> {
    let (limit, unit, step) = match axis {
        Axis::Metres => (METRES, " m", 0.1),
        Axis::Yaw => (180.0, "°", 1.0),
        Axis::Pitch => (90.0, "°", 1.0),
    };
    let format = |v| {
        format!(
            "{label} {}{unit}",
            crate::format::decimal_pair(v, texts.language())
        )
    };
    let reserved = line(ui, plain(format(-limit), FS_XS, Weight::Regular), width)
        .size()
        .x
        .min(width / 2.0);
    let value_text = format(value);
    let galley = line(ui, plain(&value_text, FS_XS, Weight::Regular), reserved);
    let span = limit * 2.0;
    let steps = Steps {
        step: step / span,
        page: 10.0 * step / span,
    };
    let (rect, _) = ui.allocate_exact_size(
        vec2(reserved, ink::target(SLIDER_HIT_HEIGHT)),
        Sense::hover(),
    );
    paint_left(ui, rect, galley, ink::text());
    let (_, chosen) = slider(
        ui,
        (label, &value_text),
        (value + limit) / span,
        steps,
        (width - reserved - AUDIO_CONTROL_GAP).max(0.0),
    );
    chosen.map(|fraction| (fraction.mul_add(span, -limit) * 100.0).round() / 100.0)
}
