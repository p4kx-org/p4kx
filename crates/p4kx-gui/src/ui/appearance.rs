// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::{Id, Ui};
use flieder_egui::design::{Message, Rgb, Theme};
use flieder_egui::{Action, mode_picker, theme_picker};

use super::Requests;
use crate::theme::tokens::{SPACE_4, SPACE_8};
use crate::theme::{Profile, desktop};
use crate::widgets::frames::{self, Tone};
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
    let title = texts.shared(Message::Mode);
    let close = texts.get(Text::CloseDialog);
    let dialog = frames::modal(frames::modal_id("appearance"), Tone::Normal);
    let shown = dialog.show(ui.ctx(), |ui| {
        let available = ui.ctx().content_rect().size();
        let padding = 2.0 * (SPACE_8 + SPACE_4);
        ui.set_width(frames::MODAL_WIDE_BODY_WIDTH.min(available.x - padding));
        let closed = frames::head(ui, (title, Tone::Normal), true, Some(&close));
        frames::scrolling_body(ui, "appearance-choices", |ui| {
            ui.spacing_mut().interact_size.y = desktop::SEGMENT_HEIGHT;
            choices(ui, texts, &mut profile);
        });
        frames::foot_rule(ui);
        ui.horizontal(|ui| {
            ui.spacing_mut().interact_size.y = desktop::BUTTON_HEIGHT;
            if ui
                .add(Action::new(
                    Id::unique("reset-appearance"),
                    texts.shared(Message::Reset),
                ))
                .clicked()
            {
                profile = Profile::default();
            }
            ui.add(Action::new(
                Id::unique("close-appearance"),
                texts.shared(Message::Close),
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
    mode_picker::show(ui, Id::unique("display-mode"), &mut profile.mode, label);
    ui.label(label(Message::Accent));
    let custom = profile.custom.unwrap_or_else(|| profile.theme.accent());
    theme_picker::show(
        ui,
        Id::unique("accent"),
        &mut profile.theme,
        Some(custom),
        label,
    );
    if let Theme::Custom(seed) = profile.theme {
        let mut channels = [seed.red, seed.green, seed.blue];
        ui.horizontal_wrapped(|ui| {
            ui.style_mut().explanation_tooltips = false;
            let names = [Text::AccentRed, Text::AccentGreen, Text::AccentBlue];
            ui.style_mut().override_font_id = Some(egui::TextStyle::Body.resolve(ui.style()));
            for (name, value) in names.into_iter().zip(&mut channels) {
                let caption = ui.label(texts.get(name));
                ui.add(egui::DragValue::new(value)).labelled_by(caption.id);
            }
        });
        let [red, green, blue] = channels;
        let colour = Rgb::new(red, green, blue);
        profile.custom = Some(colour);
        profile.theme = Theme::Custom(colour);
    }
    ui.checkbox(&mut profile.reduce_motion, label(Message::ReduceMotion));
}

#[cfg(test)]
mod tests {
    use egui::{Key, Theme};
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};
    use flieder_egui::design::{Preference, Rgb, Theme as Accent};

    use crate::{Language, Model, theme, ui};

    fn opened(language: Language, help: &str, dialog: &str) -> Harness<'static, (Model, bool)> {
        let mut harness = Harness::builder()
            .with_context_setup(theme::apply)
            .with_size([640.0, 400.0])
            .build_ui_state(
                |ui, state: &mut (Model, bool)| {
                    state.1 |= ui::show(ui, &mut state.0).settings_changed;
                },
                (Model::new(language), false),
            );
        harness.run_steps(3);
        harness.get_by_label(help).click();
        harness.run_steps(3);
        harness.get_by_label(dialog).click();
        harness.run_steps(4);
        harness
    }

    #[test]
    fn editing_channels_preserves_the_original_srgb_after_switching_presets() {
        let mut harness = opened(Language::German, "Hilfe", "Darstellung");
        harness.get_by_label("Benutzerdefiniert").click_accesskit();
        harness.run_steps(3);
        let seed = Rgb::new(1, 23, 45);
        for (name, value) in [("Rot", seed.red), ("Grün", seed.green), ("Blau", seed.blue)] {
            harness
                .get_by_role_and_label(egui::accesskit::Role::SpinButton, name)
                .set_value_accesskit(f64::from(value));
            harness.run_steps(3);
        }
        let custom = Accent::Custom(seed);
        assert_eq!(harness.state().0.appearance.theme, custom, "edited");
        for choice in ["Hell mit hohem Kontrast", "Petrol", "Benutzerdefiniert"] {
            harness.get_by_label(choice).click_accesskit();
            harness.run_steps(3);
        }
        assert_eq!(harness.state().0.appearance.theme, custom, "restored");
        assert_eq!(
            harness.state().0.appearance.custom,
            Some(seed),
            "unadjusted"
        );
        assert!(!harness.state().1, "no writes between channel changes");
        harness.key_press(Key::Escape);
        harness.run_steps(3);
        assert!(harness.state().1, "save on dismissal");
        assert!(harness.get_by_label("Hilfe").accesskit_node().is_focused());
    }

    #[test]
    fn preferences_follow_the_desktop_and_reset_without_restarting() {
        let mut harness = opened(Language::BritishEnglish, "Help", "Appearance");
        harness.input_mut().system_theme = Some(Theme::Light);
        harness.run_steps(4);
        assert_eq!(harness.ctx.theme(), Theme::Dark, "fixed default");

        harness.get_by_label("Follow system").focus();
        harness.key_press(Key::Space);
        harness.run_steps(4);
        assert!(!harness.state().1, "defer writes while editing");
        assert_eq!(
            harness.state().0.appearance.mode,
            Preference::System,
            "system"
        );
        assert_eq!(harness.ctx.theme(), Theme::Light, "light desktop");
        harness.get_by_label("Custom").click_accesskit();
        harness.run_steps(3);
        assert_eq!(
            harness.state().0.appearance.theme,
            Accent::Custom(Rgb::ORANGE),
            "original seed"
        );
        harness.get_by_label("Reduce motion").click_accesskit();
        harness.input_mut().system_theme = Some(Theme::Dark);
        harness.run_steps(4);
        assert_eq!(harness.ctx.theme(), Theme::Dark, "updated desktop");
        assert!(
            harness.ctx.style_of(Theme::Dark).animation_time.abs() < f32::EPSILON,
            "no animation"
        );

        harness.get_by_label("Teal").click_accesskit();
        harness.run_steps(3);
        assert_eq!(
            harness.state().0.appearance.custom,
            Some(Rgb::ORANGE),
            "custom seed survives"
        );
        let reset = harness.get_by_label("Reset");
        assert!(reset.rect().height() >= theme::desktop::BUTTON_HEIGHT);
        reset.click_accesskit();
        harness.run_steps(3);
        assert_eq!(
            harness.state().0.appearance,
            theme::Profile::default(),
            "reset"
        );
        harness.key_press(Key::Escape);
        harness.run_steps(3);
        assert!(!harness.state().0.appearance_shown(), "closed");
    }
}
