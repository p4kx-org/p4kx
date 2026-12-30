// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::Ui;
use flieder_egui::inputs::{Change, Number, NumberEvent, Scale, Slider};

use crate::{ExtractionText as T, Texts};

#[derive(Clone, Default)]
struct Draft {
    confirmed: u32,
    text: String,
    invalid: bool,
}

impl Draft {
    fn new(value: u32) -> Self {
        Self {
            confirmed: value,
            text: value.to_string(),
            invalid: false,
        }
    }
}

/// The scale and parser both restrict values to whole, positive mip levels.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "bounded integer mip levels are exactly representable"
)]
const fn level(value: f64) -> u32 {
    value as u32
}

fn parse(text: &str) -> Option<f64> {
    text.trim().parse::<u32>().ok().map(f64::from)
}

/// Returns whether the active mip draft is valid for export.
pub(crate) fn mip(
    ui: &mut Ui,
    texts: &Texts,
    value: &mut u32,
    maximum: u32,
    enabled: bool,
) -> bool {
    let id = ui.make_persistent_id("texture-mip");
    let Ok(scale) = Scale::try_new(1.0..=f64::from(maximum), 1.0) else {
        log::error!("Invalid mip level limit {maximum}");
        return false;
    };
    let mut draft = ui
        .data_mut(|data| data.remove_temp::<Draft>(id))
        .filter(|draft| {
            enabled
                && draft.confirmed == *value
                && ui.ctx().read_response(id.with("editor")).is_some()
        })
        .unwrap_or_else(|| Draft::new(*value));
    let label = texts.get(T::TextureMipLevel);
    let error = draft
        .invalid
        .then(|| texts.format(T::TextureMipInvalid, &[("max", maximum.into())]));
    ui.add_enabled_ui(enabled, |ui| {
        ui.columns(2, |parts| {
            let [field, track] = parts else { return };
            let editor = Number::new(id, &label, scale).error(error.as_deref());
            let event = editor.show(field, &mut draft.text, f64::from(*value), parse, |n| {
                level(n).to_string()
            });
            match event {
                Some(NumberEvent::Commit(next)) => {
                    *value = level(next);
                    draft = Draft::new(*value);
                }
                Some(NumberEvent::Invalid(_)) => {
                    draft.invalid = true;
                    field.ctx().request_repaint();
                }
                Some(NumberEvent::Revert) => draft.invalid = false,
                _ => {}
            }
            let slider = Slider::new(id.with("drag"), &label, scale.with_step_aligned_pages())
                .seek_on_press();
            if let Some(Change::Commit { value: next, .. }) =
                slider.show_phased(track, f64::from(*value), |n| level(n).to_string())
            {
                *value = level(next);
                draft = Draft::new(*value);
            }
        });
    });
    let accepted = !enabled || !draft.invalid;
    if enabled {
        ui.data_mut(|data| data.insert_temp(id, draft));
    }
    accepted
}

#[cfg(test)]
mod tests {
    #[test]
    fn mip_parser_accepts_only_whole_unsigned_levels() {
        for value in [0, 1, 15, u32::MAX] {
            assert_eq!(super::parse(&value.to_string()), Some(f64::from(value)));
        }
        for text in ["", "-1", "1.5", "1,5", "4294967296"] {
            assert_eq!(super::parse(text), None);
        }
    }
}
