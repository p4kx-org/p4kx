// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::Ui;
use flieder_egui::inputs::{Change, Number, NumberEvent, Scale, Slider};

use crate::{ExtractionText as T, Texts};

#[derive(Clone, Default)]
struct Draft {
    confirmed: u32,
    text: String,
}

impl Draft {
    fn new(value: u32) -> Self {
        Self {
            confirmed: value,
            text: value.to_string(),
        }
    }

    fn valid(&self, maximum: u32) -> bool {
        parse(&self.text).is_some_and(|value| (1.0..=f64::from(maximum)).contains(&value))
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
                && ui
                    .ctx()
                    .read_response(crate::widgets::field::editor_id(id))
                    .is_some()
        })
        .unwrap_or_else(|| Draft::new(*value));
    let label = texts.get(T::TextureMipLevel);
    let error = (!draft.valid(maximum))
        .then(|| texts.format(T::TextureMipInvalid, &[("max", maximum.into())]));
    ui.add_enabled_ui(enabled, |ui| {
        ui.columns(2, |parts| {
            let [field, track] = parts else { return };
            let editor = Number::new(id, &label, scale).error(error.as_deref());
            let event = editor.show(field, &mut draft.text, f64::from(*value), parse, |n| {
                level(n).to_string()
            });
            if let Some(NumberEvent::Commit(next)) = event {
                *value = level(next);
                draft = Draft::new(*value);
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
    let accepted = !enabled || draft.valid(maximum);
    if enabled {
        ui.data_mut(|data| data.insert_temp(id, draft));
    }
    accepted
}

#[cfg(test)]
mod tests {
    use egui::{Key, Modifiers, accesskit::Role};
    use egui_kittest::{Harness, kittest::Queryable};

    #[test]
    fn returning_to_the_saved_mip_clears_the_validation_error() {
        let texts = crate::Texts::new(crate::Language::BritishEnglish);
        let mut host = Harness::builder().build_ui_state(
            |ui, state: &mut (u32, bool)| {
                state.1 = super::mip(ui, &texts, &mut state.0, 15, true);
            },
            (1, true),
        );
        for (text, expected) in [("16", (1, false)), ("1", (1, true)), ("15", (15, true))] {
            host.get_by_role(Role::SpinButton).focus();
            host.run_steps(2);
            host.key_press_modifiers(Modifiers::COMMAND, Key::A);
            host.get_by_role(Role::SpinButton).type_text(text);
            host.run_steps(2);
            host.key_press(Key::Enter);
            host.run_steps(3);
            assert_eq!(host.state(), &expected, "{text}");
        }
    }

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
