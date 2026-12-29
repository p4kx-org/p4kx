// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Flieder UI with shared typography, P4KX density and translated Archive notices.

use std::error::Error;

use super::{Design, ink};
use crate::Language;
use crate::texts::catalogue as messages;
use crate::theme::{self, desktop, palette, tokens};
use egui::accesskit::{Live, Role};
use egui::{Color32, Context, Id, TextStyle};
use egui_kittest::Harness;
use flieder_egui::design::{Density, Message, Mode, Preference, Rgb, Theme};
use flieder_egui::i18n::{Catalogue, FluentArgs};
use flieder_egui::{Notice, Severity, appearance, mode_picker, theme_picker};

/// Exercises both contrast polarities in the same window.
pub(crate) fn switch_contrast(mut check: impl FnMut(&mut egui::Ui)) {
    let ctx = Context::default();
    theme::apply(&ctx);
    for mode in [Mode::DarkContrast, Mode::LightContrast, Mode::DarkContrast] {
        let profile = theme::Profile {
            mode: Preference::Fixed(mode),
            ..Default::default()
        };
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            theme::paint(ui, profile, theme::Platform::default(), |ui, _| check(ui));
        });
        output.textures_delta.clear();
    }
}

#[test]
fn the_selected_tab_stays_visible_when_the_label_widths_change() {
    use egui_kittest::kittest::Queryable;

    let labels = ["Archiv", "Vergleich", "Inhaltssuche", "Abfragen", "UI"].map(str::to_owned);
    let mut harness = Harness::builder()
        .with_context_setup(theme::apply)
        .with_size([220.0, 100.0])
        .build_ui_state(
            move |ui, design: &mut Design| {
                let profile = theme::Profile {
                    design: *design,
                    ..Default::default()
                };
                theme::paint(ui, profile, theme::Platform::default(), |ui, _| {
                    crate::widgets::tab::tab_bar(ui, &labels, labels.len() - 1);
                });
            },
            Design::Flieder,
        );
    for design in [Design::Flieder, Design::Krt, Design::Flieder] {
        *harness.state_mut() = design;
        harness.run_steps(3);
        let rect = harness.get_by_label("UI").rect();
        assert!(
            rect.width() >= 36.0 && rect.right() <= 220.0,
            "{design:?}: {rect:?}"
        );
    }
}

#[test]
fn hovering_a_krt_filter_keeps_the_count_legible() {
    use egui_kittest::kittest::Queryable;
    use flieder_egui::segmented::{self, Kind, Segment};

    let mut harness = Harness::builder()
        .with_context_setup(theme::apply)
        .with_size([260.0, 100.0])
        .build_ui(|ui| {
            let profile = theme::Profile {
                design: Design::Krt,
                ..Default::default()
            };
            theme::paint(ui, profile, theme::Platform::default(), |ui, _| {
                let item = Segment::new(1, "Entities").with_count("42");
                let _ = segmented::show(ui, Id::unique("filter"), "Filter", Kind::Text, 0, &[item]);
            });
        });
    harness.run_steps(3);
    harness.get_by_label("Entities (42)").hover();
    harness.run_steps(2);
    let count = harness
        .output()
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(text) if text.galley.text() == "Entities (42)" => {
                Some(text.fallback_color)
            }
            _ => None,
        });
    assert_eq!(count, Some(palette::GRAY_1));
}

struct Settings {
    theme: Theme,
    mode: Preference,
}

struct Notices {
    warning: String,
    error: String,
}

fn setup_context(context: &Context) {
    theme::apply(context);
}

fn check_typography(ui: &egui::Ui) {
    use egui::FontFamily;

    ui.fonts(|fonts| {
        let definitions = fonts.definitions();
        for (role, size, face) in [
            (TextStyle::Small, 12.0, "Noto Sans Regular"),
            (TextStyle::Body, 14.0, "Noto Sans Regular"),
            (TextStyle::Button, 14.0, "Noto Sans Regular"),
            (TextStyle::Heading, 20.0, "Noto Sans SemiBold"),
        ] {
            let font = role.resolve(ui.style());
            let first = definitions
                .families
                .get(&font.family)
                .and_then(|chain| chain.first());
            assert_eq!(first.map(String::as_str), Some(face), "{role:?} face");
            assert!(definitions.font_data.contains_key(face), "{face} installed");
            assert!((font.size - size).abs() < f32::EPSILON, "{role:?} size");
        }
        assert_eq!(
            TextStyle::Monospace.resolve(ui.style()).family,
            FontFamily::Monospace,
            "keep the fixed-width family"
        );
    });
}

fn check_geometry(ui: &egui::Ui, expected: &egui::Style) {
    assert!(ui.spacing().scroll.foreground_color);
    assert_eq!(
        ui.spacing().interact_size.y,
        desktop::ROW_HEIGHT,
        "P4KX desktop density",
    );
    assert_eq!(
        ui.visuals().window_corner_radius,
        tokens::CORNER_BOX,
        "P4KX window corners",
    );
    assert_eq!(
        ui.visuals().table.cell_margin,
        expected.visuals.table.cell_margin,
        "P4KX cell spacing",
    );
}

fn check_profile(mode: Mode, choice: Theme, notices: &Notices) {
    use egui_kittest::kittest::{NodeT, Queryable};

    let colours = ink::resolve(mode, choice);
    assert_eq!(colours.validate(), Ok(()), "{mode:?} {choice:?}");
    let expected = super::styled(Design::Krt, Mode::Dark, Density::Comfortable, false).0;
    let style = super::styled(Design::Personal(choice), mode, Density::Comfortable, false).0;
    assert_eq!(
        style.visuals.text_options, expected.visuals.text_options,
        "keep the font atlas valid for cached galleys in {mode:?}"
    );
    let harness = Harness::builder()
        .with_context_setup(setup_context)
        .with_size(egui::vec2(320.0, 480.0))
        .with_pixels_per_point(1.5)
        .build_ui(|ui| {
            ui.set_style(style.clone());
            assert_eq!(ui.visuals().dark_mode, mode.is_dark(), "{mode:?} polarity");
            let surface = colours.canvas;
            assert_eq!(
                ui.visuals().panel_fill,
                Color32::from_rgb(surface.red, surface.green, surface.blue),
                "{mode:?} canvas",
            );
            check_typography(ui);
            check_geometry(ui, &expected);
            for (id, severity, label) in [
                ("preview", Severity::Warning, &notices.warning),
                ("export", Severity::Error, &notices.error),
            ] {
                let style = appearance::notice(&colours, severity);
                let width = ui.available_width();
                let line = ui.text_style_height(&TextStyle::Body);
                let rect = ui
                    .add(Notice::new(label, severity, style).with_id(Id::unique(id)))
                    .rect;
                assert!(rect.width() <= width + 1.0, "{id} overflows at 150%");
                assert!(rect.height() > line + style.padding.sum().y, "{id} wraps");
            }
        });
    for (label, role, priority) in [
        (&notices.warning, Role::Status, Live::Polite),
        (&notices.error, Role::Alert, Live::Assertive),
    ] {
        let item = harness.get_by_label(label.as_str());
        assert_eq!(item.accesskit_node().role(), role, "{mode:?} {label}");
        assert_eq!(item.accesskit_node().live(), priority, "{mode:?} {label}");
    }
}

#[test]
fn archive_notices_keep_their_meaning_in_each_profile() -> Result<(), Box<dyn Error>> {
    for language in Language::ALL {
        let catalogue = messages(language)?;
        let notices = Notices {
            warning: catalogue
                .format("preview-archive-changed", None)?
                .into_owned(),
            error: catalogue
                .format("ui-export-archive-changed", None)?
                .into_owned(),
        };
        for mode in Mode::ALL {
            for choice in Theme::BUILT_INS {
                check_profile(mode, choice, &notices);
            }
        }
    }
    Ok(())
}

fn pickers(catalogue: &Catalogue) -> Harness<'_, Settings> {
    Harness::builder()
        .with_context_setup(setup_context)
        .build_ui_state(
            |ui, settings: &mut Settings| {
                theme_picker::show(ui, Id::unique("theme"), &mut settings.theme, None, |key| {
                    catalogue.label(key)
                });
                mode_picker::show(ui, Id::unique("mode"), &mut settings.mode, |key| {
                    catalogue.label(key)
                });
            },
            Settings {
                theme: Theme::Orange,
                mode: Preference::System,
            },
        )
}

#[test]
fn keyboard_reaches_every_localised_choice() -> Result<(), Box<dyn Error>> {
    use egui::Key;
    use egui_kittest::kittest::Queryable;

    for language in Language::ALL {
        let catalogue = messages(language)?;
        let mut picker = pickers(catalogue);
        let initial_mode = Preference::Fixed(Mode::Dark);
        picker.state_mut().mode = initial_mode;
        picker.run();
        let mut last_theme = picker.state().theme;
        let mut activate = |message, key| {
            let label = catalogue.label(message);
            picker.key_press(Key::Tab);
            picker.run();
            assert!(
                picker.get_by_label(label).is_focused(),
                "{label} receives Tab"
            );
            picker.key_press(key);
            picker.run();
            (picker.state().theme, picker.state().mode)
        };
        for theme in Theme::BUILT_INS {
            last_theme = theme;
            assert_eq!(
                activate(theme.label(), Key::Enter),
                (theme, initial_mode),
                "{theme:?}"
            );
        }
        let preferences =
            std::iter::once(Preference::System).chain(Mode::ALL.map(Preference::Fixed));
        for mode in preferences {
            assert_eq!(
                activate(Message::for_preference(mode), Key::Space),
                (last_theme, mode),
                "{mode:?}"
            );
        }
    }
    Ok(())
}

#[test]
fn shared_fluent_labels_drive_the_independent_pickers() -> Result<(), Box<dyn Error>> {
    use egui_kittest::kittest::Queryable;

    for language in Language::ALL {
        let catalogue = messages(language)?;
        for &message in Message::ALL {
            assert_eq!(
                catalogue.label(message),
                message.resolve(language.tag(), None),
                "{} {} fallback",
                language.tag(),
                message.id(),
            );
        }
        let mut picker = pickers(catalogue);
        picker
            .get_by_label(catalogue.label(Message::Violet))
            .click_accesskit();
        picker.run();
        assert_eq!(
            picker.state().mode,
            Preference::System,
            "accent preserves system preference"
        );
        picker
            .get_by_label(catalogue.label(Message::LightContrast))
            .click_accesskit();
        picker.run();
        assert_eq!(
            picker.state().mode,
            Preference::Fixed(Mode::LightContrast),
            "localised mode"
        );
        assert_eq!(
            picker.state().theme,
            Theme::Violet,
            "mode preserves the chosen theme"
        );
    }
    Ok(())
}

#[test]
fn archive_counts_preserve_the_local_plural_and_preformatted_number() -> Result<(), Box<dyn Error>>
{
    for (language, singular, plural, grouped, many) in [
        (
            Language::German,
            "1 Eintrag",
            "2 Einträge",
            "1.234",
            "1.234 Einträge",
        ),
        (
            Language::BritishEnglish,
            "1 Entry",
            "2 Entries",
            "1,234",
            "1,234 Entries",
        ),
    ] {
        let catalogue = messages(language)?;
        for (number, display, expected) in
            [(1, "1", singular), (2, "2", plural), (1234, grouped, many)]
        {
            let mut args = FluentArgs::new();
            args.set("count", number);
            args.set("number", display);
            assert_eq!(
                catalogue.format("status-entries", Some(&args))?,
                expected,
                "{}",
                language.tag()
            );
        }
    }
    Ok(())
}

#[test]
fn flieder_dark_is_fixed_by_default_and_the_krt_seed_matches() {
    let [red, green, blue, _] = palette::PRIMARY.to_array();
    assert_eq!(
        Theme::Orange.accent(),
        Rgb::new(red, green, blue),
        "the shared orange seed matches the P4KX brand",
    );
    let system = Some(Mode::LightContrast);
    let inherited = super::Profile::default();
    assert_eq!(inherited.design, Design::Flieder, "product accent");
    assert_eq!(
        inherited.mode.resolve(system, Mode::Dark),
        Mode::Dark,
        "stored mode"
    );
    assert_eq!(
        Preference::System.resolve(system, Mode::Dark),
        Mode::LightContrast,
        "system mode"
    );
}
