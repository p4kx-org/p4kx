// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::{Id, Ui};
use flieder_egui::design::{DensityPreference, Message, Rgb, Theme};
use flieder_egui::{Action, density_picker, mode_picker, theme_picker};

use super::Requests;
use crate::theme::{self, Design, Profile, ink};
use crate::widgets::frames::{self, Tone};
use crate::widgets::placement;
use crate::{Model, Text, Texts};

pub(super) fn open(ui: &Ui, model: &mut Model, opener: Id) {
    ui.data_mut(|data| {
        data.insert_temp(frames::modal_id("appearance"), (opener, model.appearance))
    });
    model.set_appearance_shown(true);
}

pub(super) fn show(ui: &Ui, model: &mut Model, requests: &mut Requests) {
    if !model.appearance_shown() {
        restore_focus(ui);
        return;
    }
    let texts = model.texts();
    let mut profile = model.appearance;
    let dialog = frames::modal(frames::modal_id("appearance"), Tone::Normal);
    let shown = dialog.show(ui.ctx(), |ui| {
        placement::set_body_width(ui, frames::MODAL_WIDE_BODY_WIDTH);
        let closed = frames::head(
            ui,
            (texts.shared(Message::Mode), Tone::Normal),
            true,
            Some(&texts.get(Text::CloseDialog)),
        );
        frames::scrolling_body(ui, "appearance-choices", |ui| {
            choices(ui, texts, &mut profile);
        });
        frames::foot_rule(ui);
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(Action::new(
                    Id::unique("reset-appearance"),
                    texts.shared(Message::Reset),
                ))
                .clicked()
            {
                profile = Profile::default();
            }
            ui.add(Action::primary(
                Id::unique("close-appearance"),
                texts.shared(Message::Close),
                &ink::palette(),
            ))
            .clicked()
        })
        .inner
            || closed
    });
    frames::modal_decoration(
        ui.ctx(),
        shown.response.layer_id,
        shown.response.rect,
        Tone::Normal,
    );
    if profile != model.appearance {
        model.appearance = profile;
        ui.ctx().request_repaint();
    }
    if shown.inner || shown.should_close() {
        model.set_appearance_shown(false);
        let initial =
            ui.data(|data| data.get_temp::<(Id, Profile)>(frames::modal_id("appearance")));
        requests.settings_changed |= initial.is_none_or(|(_, previous)| profile != previous);
        ui.ctx().request_repaint();
    }
}

fn restore_focus(ui: &Ui) {
    let key = frames::modal_id("appearance");
    let Some((opener, _)) = ui.data(|data| data.get_temp::<(Id, Profile)>(key)) else {
        return;
    };
    // The modal keeps the keyboard until the end of its closing pass.
    let modal = ui.memory(egui::Memory::top_modal_layer);
    if modal.is_some_and(|layer| layer.id == key) {
        ui.ctx().request_repaint();
        return;
    }
    ui.data_mut(|data| data.remove::<(Id, Profile)>(key));
    if modal.is_none() {
        ui.memory_mut(|memory| memory.request_focus(opener));
    }
}

fn choices(ui: &mut Ui, texts: &Texts, profile: &mut Profile) {
    let label = |message| texts.shared(message);
    let current = profile.design;
    let personal = match current {
        Design::Personal(theme) => theme,
        _ => profile.custom.map_or(Theme::Orange, Theme::Custom),
    };
    ui.horizontal_wrapped(|ui| {
        for (text, design) in [
            (Text::DesignFlieder, Design::Flieder),
            (Text::DesignKrt, Design::Krt),
            (Text::DesignPersonal, Design::Personal(personal)),
        ] {
            let caption = texts.get(text);
            let action = Action::toggle(Id::unique(text), &caption, current == design);
            if ui.add(action).clicked() {
                profile.design = design;
            }
        }
    });
    if current != Design::Krt {
        mode_picker::show(ui, Id::unique("display-mode"), &mut profile.mode, label);
    }
    if let Design::Personal(theme) = &mut profile.design {
        accents(ui, texts, theme, &mut profile.custom);
    }
    let automatic = texts.get(Text::DensityAutomatic);
    let name = label(Message::Density);
    ui.label(name);
    if let Some(selected) = density_picker::show(
        ui,
        Id::unique("control-density"),
        name,
        profile.density,
        theme::capabilities(ui.ctx()),
        theme::DESKTOP_DENSITY,
        |choice| match choice {
            DensityPreference::Compact => label(Message::Compact),
            DensityPreference::Comfortable => label(Message::Comfortable),
            DensityPreference::Touch => label(Message::Touch),
            _ => &automatic,
        },
    ) {
        profile.density = selected;
    }
    crate::widgets::toggle::checkbox(ui, &mut profile.reduce_motion, label(Message::ReduceMotion));
}

fn accents(ui: &mut Ui, texts: &Texts, theme: &mut Theme, custom: &mut Option<Rgb>) {
    ui.label(texts.shared(Message::Accent));
    let seed = custom.unwrap_or_else(|| theme.accent());
    theme_picker::show(ui, Id::unique("accent"), theme, Some(seed), |key| {
        texts.shared(key)
    });
    if let Theme::Custom(seed) = *theme {
        let channels = |rgb: Rgb| [rgb.red, rgb.green, rgb.blue];
        let original = ui
            .data(|data| data.get_temp::<(Id, Profile)>(frames::modal_id("appearance")))
            .and_then(|(_, profile)| {
                profile.custom.or_else(|| match profile.design {
                    Design::Personal(theme) => Some(theme.accent()),
                    _ => None,
                })
            })
            .unwrap_or_else(|| Theme::Orange.accent());
        let names =
            [Text::AccentRed, Text::AccentGreen, Text::AccentBlue].map(|text| texts.get(text));
        let editor = flieder_egui::inputs::Channels::new(
            Id::unique("custom-accent"),
            names.each_ref().map(String::as_str),
        );
        let colour = editor
            .show(
                ui,
                channels(seed),
                channels(original),
                &texts.get(Text::AccentRestore),
            )
            .map_or(seed, |[red, green, blue]| Rgb::new(red, green, blue));
        *custom = Some(colour);
        *theme = Theme::Custom(colour);
    }
}

#[cfg(test)]
#[path = "appearance_tests.rs"]
mod tests;
