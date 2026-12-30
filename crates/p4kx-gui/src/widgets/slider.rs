// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::emath::Numeric;
use egui::{Id, Key, Modifiers, Ui};
use flieder_egui::inputs::{Change, Scale, Slider};

/// Product shortcuts in seconds or fractions of full volume.
#[derive(Clone, Copy)]
pub(crate) struct Steps {
    pub(crate) step: f32,
    pub(crate) page: f32,
}

/// A focused timeline accepts time jumps independently of its pointer resolution.
pub(crate) fn focused(ui: &Ui, field: Id) -> bool {
    ui.memory(egui::Memory::focused)
        .and_then(|id| ui.ctx().read_response(id))
        .zip(ui.ctx().read_response(field))
        .is_some_and(|(focus, area)| {
            focus.enabled()
                && focus.layer_id == area.layer_id
                && area.rect.contains(focus.rect.center())
        })
}

impl Steps {
    pub(crate) fn jump(self, ui: &Ui, field: Id, position: f32) -> Option<f32> {
        if !ui.is_enabled() || !focused(ui, field) || ui.ctx().egui_is_using_pointer() {
            return None;
        }
        ui.input_mut(|input| {
            let mut take = |key| input.consume_key(Modifiers::NONE, key);
            let delta = if take(Key::PageUp) {
                self.page
            } else if take(Key::PageDown) {
                -self.page
            } else if take(Key::ArrowRight) || take(Key::ArrowUp) {
                self.step
            } else if take(Key::ArrowLeft) || take(Key::ArrowDown) {
                -self.step
            } else {
                return None;
            };
            Some((position + delta).clamp(0.0, 1.0))
        })
    }
}

/// A fractional seek with a provisional display and a single engine command on release.
pub(crate) fn seek(
    ui: &mut Ui,
    id: Id,
    label: &str,
    value: f32,
    steps: Steps,
    format: impl FnOnce(f64) -> String,
) -> Option<f32> {
    let jump = steps.jump(ui, id, value);
    let scale = Scale::try_new(0.0..=1.0, 0.001).ok()?;
    match Slider::new(id, label, scale)
        .seek_on_press()
        .show_phased(ui, f64::from(value), format)
    {
        Some(Change::Commit { value, .. }) => Some(f32::from_f64(value)),
        _ => jump,
    }
}
