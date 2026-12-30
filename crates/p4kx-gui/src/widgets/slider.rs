// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::emath::Numeric;
use egui::{Id, Ui};
use flieder_egui::inputs::{Change, Scale, Slider};

/// Product shortcuts in seconds or fractions of full volume.
#[derive(Clone, Copy)]
pub(crate) struct Steps {
    pub(crate) step: f32,
    pub(crate) page: f32,
}

impl Steps {
    pub(crate) fn scale(self) -> Option<Scale> {
        Scale::try_with_steps(0.0..=1.0, 0.001, f64::from(self.step), f64::from(self.page))
            .map_err(|error| log::error!("Invalid playback increments: {error:?}"))
            .ok()
    }
}

#[derive(Default)]
pub(crate) struct Seek {
    pub(crate) focused: bool,
    pub(crate) value: Option<f32>,
}

/// A fractional seek with a provisional display and a single engine command on release.
pub(crate) fn seek(
    ui: &mut Ui,
    id: Id,
    label: &str,
    value: f32,
    steps: Steps,
    format: impl FnOnce(f64) -> String,
) -> Seek {
    let Some(scale) = steps.scale() else {
        return Seek::default();
    };
    let track = Slider::new(id, label, scale)
        .seek_on_press()
        .show_phased_with_response(ui, f64::from(value), format);
    Seek {
        focused: track.response.has_focus() && track.response.enabled(),
        value: match track.inner {
            Some(Change::Commit { value, .. }) => Some(f32::from_f64(value)),
            _ => None,
        },
    }
}
