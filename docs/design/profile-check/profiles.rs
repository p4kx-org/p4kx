// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Flieder UI with P4KX typography, density and translated Archive notices.

use std::error::Error;

use egui::accesskit::{Live, Role};
use egui::{Color32, Context, Id, TextStyle};
use egui_kittest::Harness;
use flieder_egui::design::{Message, Mode, Palette, Preference, Rgb, Theme};
use flieder_egui::i18n::{Catalogue, FluentArgs, Options};
use flieder_egui::{Notice, Severity, appearance, mode_picker, theme_picker};
use p4kx_profile_check::theme::{self, desktop, palette, tokens};
use p4kx_profile_check::{Language, adapter};

const GERMAN: &str = include_str!("../../../crates/p4kx-gui/locales/de-DE/p4kx-gui.ftl");
const ENGLISH: &str = include_str!("../../../crates/p4kx-gui/locales/en-GB/p4kx-gui.ftl");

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
    appearance::install(context);
}

fn messages(language: Language) -> Result<Catalogue, Box<dyn Error>> {
    let source = match language {
        Language::German => GERMAN,
        Language::BritishEnglish => ENGLISH,
    };
    let options = Options {
        isolate: false,
        ..Options::default()
    };
    Ok(Catalogue::try_new_with_options(
        language.tag(),
        [source],
        options,
    )?)
}

fn check_profile(mode: Mode, choice: Theme, notices: &Notices) {
    use egui_kittest::kittest::{NodeT, Queryable};

    let colours = adapter::resolve(Some(Preference::Fixed(mode)), None, Some(choice));
    assert!(
        colours.accent_fill.contrast(colours.on_accent) >= mode.text_minimum(),
        "{mode:?} primary action label",
    );
    assert!(
        colours.accent.contrast(colours.canvas) >= mode.text_minimum(),
        "{mode:?} links on the workspace",
    );
    let expected = theme::style();
    let harness = Harness::builder()
        .with_context_setup(setup_context)
        .with_size(egui::vec2(320.0, 480.0))
        .with_pixels_per_point(1.5)
        .build_ui(|ui| {
            appearance::apply(ui.style_mut(), &colours);
            assert_eq!(ui.visuals().dark_mode, mode.is_dark(), "{mode:?} polarity");
            let surface = colours.canvas;
            assert_eq!(
                ui.visuals().panel_fill,
                Color32::from_rgb(surface.red, surface.green, surface.blue),
                "{mode:?} canvas",
            );
            assert_eq!(ui.style().text_styles, expected.text_styles, "Lato styles");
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
            for (id, severity, label) in [
                ("preview", Severity::Warning, &notices.warning),
                ("export", Severity::Error, &notices.error),
            ] {
                let style = adapter::notice_style(&colours, severity);
                assert_eq!(style.radius, tokens::CORNER_TILE, "{id} corners");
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
        let mut picker = pickers(&catalogue);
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
        let mut picker = pickers(&catalogue);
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
fn existing_settings_keep_orange_dark_until_the_user_chooses_system() {
    let [red, green, blue, _] = palette::PRIMARY.to_array();
    assert_eq!(
        Theme::Orange.accent(),
        Rgb::new(red, green, blue),
        "the shared orange seed matches the P4KX brand",
    );
    let system = Some(Mode::LightContrast);
    let inherited = adapter::resolve(None, system, None);
    assert_eq!(
        inherited,
        Palette::new(Mode::Dark, Rgb::ORANGE),
        "existing P4KX profile",
    );
    let automatic = adapter::resolve(Some(Preference::System), system, None);
    assert_eq!(
        automatic,
        Palette::new(Mode::LightContrast, Rgb::ORANGE),
        "system changes the mode and preserves the accent",
    );
}
