// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Render the desktop profiles and main tabs on a graphics adapter when available.
//! Set `P4KX_RENDER_DIR` to save the resulting PNG files.

use crate::rendering::{pixel, pixels, render_state};
use crate::waiting::RunQuiet;
use crate::{comparing, entity_picking, entity_sounds, sounding, tagging};

use std::error::Error;
use std::fs::File;
use std::io::BufWriter;
use std::path::PathBuf;

use egui::Rect;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use egui_kittest::wgpu::WgpuTestRenderer;
use p4kx_channels::SearchPaths;
use p4kx_gui::{ChannelList, ComparisonSide, ComparisonStatus, Language, Model, WorkTab, ui};
use p4kx_settings::{Accent, Appearance, ManualChannels};
use tempfile::TempDir;

fn krt() -> Appearance {
    Appearance {
        accent: Accent::Krt,
        ..Appearance::default()
    }
}

type TestResult = Result<(), Box<dyn Error>>;

const SIZE: [f32; 2] = [1280.0, 800.0];
const STRIPE_ON_PANEL: [u8; 3] = [0x1E, 0x23, 0x29];
const TILE_FILL: [u8; 3] = [0x20, 0x25, 0x2C];
const LANGUAGES: [(Language, &str); 2] = [
    (Language::BritishEnglish, "en-GB"),
    (Language::German, "de-DE"),
];

fn save(name: &str, width: u32, height: u32, image: &[u8]) -> TestResult {
    let Some(folder) = std::env::var_os("P4KX_RENDER_DIR").map(PathBuf::from) else {
        return Ok(());
    };
    std::fs::create_dir_all(&folder)?;
    let mut encoder = png::Encoder::new(
        BufWriter::new(File::create(folder.join(name))?),
        width,
        height,
    );
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(image)?;
    Ok(())
}

fn renderer() -> Option<WgpuTestRenderer> {
    render_state().map(WgpuTestRenderer::from_render_state)
}

struct Picture {
    width: u32,
    height: u32,
    data: Vec<u8>,
}

impl Picture {
    fn at(&self, column: u32, row: u32) -> [u8; 3] {
        pixel(&self.data, self.width, column, row)
    }

    /// Counts the pixels of the table stripe in the column just inside the left edge of `head`,
    /// below the head: the cell padding of the rows, where no text is drawn.
    fn stripe_rows(&self, head: Rect) -> usize {
        let [column, _, _, bottom] = pixels(head);
        (bottom..self.height)
            .filter(|&row| {
                self.at(column + 6, row)
                    .iter()
                    .zip(STRIPE_ON_PANEL)
                    .all(|(&got, want)| got.abs_diff(want) <= 2)
            })
            .count()
    }
}

fn picture<S>(harness: &mut Harness<'_, S>, name: &str) -> Result<Picture, Box<dyn Error>> {
    harness.run_steps(3);
    let image = harness.render()?;
    let (width, height) = (image.width(), image.height());
    let data = image.into_raw();
    save(name, width, height, &data)?;
    Ok(Picture {
        width,
        height,
        data,
    })
}

fn assert_striped(picture: &Picture, head: Rect, tab: &str) {
    let rows = picture.stripe_rows(head);
    assert!(
        rows >= 30,
        "{tab}: {rows} pixel rows of the stripe in the table"
    );
}

fn opened(
    language: Language,
    renderer: WgpuTestRenderer,
    tab: WorkTab,
) -> Result<(TempDir, Harness<'static, Model>), Box<dyn Error>> {
    let dir = tempfile::tempdir()?;
    let path = tagging::archive(dir.path(), entity_picking::entries())?;
    let mut harness = Harness::builder()
        .with_context_setup(p4kx_gui::theme::apply)
        .with_size(SIZE)
        .renderer(renderer)
        .build_ui_state(
            |ui, model: &mut Model| {
                ui::show(ui, model);
            },
            Model::new(language),
        );
    harness.state_mut().open(path, || {});
    tagging::wait_until(&mut harness, |model| model.browser().is_some())?;
    harness.state_mut().set_work_tab(tab);
    harness.run_steps(2);
    Ok((dir, harness))
}

#[test]
fn appearance_changes_the_running_window_in_both_languages() -> TestResult {
    use flieder_egui::design::Message;

    for ((language, suffix), (help, size, scale)) in LANGUAGES.into_iter().zip([
        ("Help", [1280.0, 800.0], 1.0),
        ("Hilfe", [640.0, 400.0], 1.5),
    ]) {
        let Some(renderer) = renderer() else {
            return Ok(());
        };
        let mut harness = Harness::builder()
            .with_context_setup(p4kx_gui::theme::apply)
            .with_size(size)
            .with_pixels_per_point(scale)
            .renderer(renderer)
            .build_ui_state(
                |ui, model: &mut Model| {
                    ui::show(ui, model);
                },
                Model::new(language),
            );
        let label = |key: Message| key.resolve(language.tag(), None);
        harness.run_steps(3);
        harness.get_by_label(help).click();
        harness.run_steps(3);
        harness.get_by_label(label(Message::Mode)).click();
        harness.run_steps(4);
        branded_pictures(&mut harness, language, suffix)?;
        personal_pictures(&mut harness, language, suffix)?;
    }
    Ok(())
}

fn branded_pictures(
    harness: &mut Harness<'_, Model>,
    language: Language,
    suffix: &str,
) -> TestResult {
    use flieder_egui::design::{Message, Mode, Preference};

    let label = |key: Message| key.resolve(language.tag(), None);
    for mode in Mode::ALL {
        let key = Message::for_preference(Preference::Fixed(mode));
        harness.get_by_label(label(key)).click_accesskit();
        let name = format!("appearance-{suffix}-{mode:?}.png");
        let snapshot = picture(harness, &name)?;
        let colours = flieder_egui::design::Palette::brand(mode);
        for rgb in [colours.panel, colours.control, colours.accent] {
            assert!(
                snapshot
                    .data
                    .as_chunks::<4>()
                    .0
                    .contains(&[rgb.red, rgb.green, rgb.blue, 255]),
                "{name} {rgb:?}"
            );
        }
    }
    harness.get_by_label("KRT").click_accesskit();
    let krt = picture(harness, &format!("appearance-krt-{suffix}.png"))?;
    assert!(
        krt.data
            .as_chunks::<4>()
            .0
            .contains(&[0x1A, 0x1E, 0x24, 255]),
        "KRT panel {suffix}"
    );
    Ok(())
}

fn personal_pictures(
    harness: &mut Harness<'_, Model>,
    language: Language,
    suffix: &str,
) -> TestResult {
    use flieder_egui::design::{Message, Mode, Preference, Theme};

    let label = |key: Message| key.resolve(language.tag(), None);
    let personal = harness.state().texts().get(p4kx_gui::Text::DesignPersonal);
    harness.get_by_label(personal.as_str()).click_accesskit();
    harness.run_steps(3);
    for (mode, theme) in Mode::ALL.into_iter().zip(Theme::BUILT_INS) {
        for key in [
            Message::for_preference(Preference::Fixed(mode)),
            theme.label(),
        ] {
            harness.get_by_label(label(key)).click_accesskit();
            harness.run_steps(3);
        }
        let name = format!("personal-{suffix}-{mode:?}.png");
        let snapshot = picture(harness, &name)?;
        let visuals = &harness.ctx.style_of(harness.ctx.theme()).visuals;
        assert_eq!(visuals.dark_mode, mode.is_dark(), "{name}");
        let [r, g, b, _] = visuals.window_fill.to_array();
        assert!(
            snapshot.data.as_chunks::<4>().0.contains(&[r, g, b, 255]),
            "panel {name}"
        );
        if mode != Mode::Dark {
            let profile = theme.profile(flieder_egui::Density::Comfortable);
            assert_eq!(
                visuals.hyperlink_color,
                flieder_egui::appearance::colour(profile.palette(mode).accent),
                "accent {name}"
            );
        }
    }
    Ok(())
}

#[test]
fn the_archive_and_table_use_the_chosen_palette_after_a_switch() -> TestResult {
    use flieder_egui::design::{Mode, Palette, Rgb};
    use p4kx_settings::DisplayMode;

    let Some(renderer) = renderer() else {
        return Ok(());
    };
    let (_dir, mut harness) = opened(Language::BritishEnglish, renderer, WorkTab::Archive)?;
    let seed = Rgb::new(0, 69, 98);
    for (mode, choice) in [
        (Mode::Light, DisplayMode::Light),
        (Mode::DarkContrast, DisplayMode::DarkContrast),
        (Mode::LightContrast, DisplayMode::LightContrast),
    ] {
        harness.state_mut().set_appearance(Appearance {
            mode: choice,
            accent: Accent::Custom,
            custom: Some([seed.red, seed.green, seed.blue]),
            reduce_motion: true,
            ..Appearance::default()
        });
        let name = format!("archive-{mode:?}.png");
        let snapshot = picture(&mut harness, &name)?;
        let colours = Palette::new(mode, seed);
        for rgb in [
            colours.panel,
            colours.canvas,
            colours.accent,
            colours.control,
        ] {
            let rgba = [rgb.red, rgb.green, rgb.blue, 255];
            assert!(
                snapshot.data.as_chunks::<4>().0.contains(&rgba),
                "{name} {rgb:?}"
            );
        }
    }
    Ok(())
}

#[test]
fn the_browse_tab_stripes_its_rows_in_the_table_stripe() -> TestResult {
    for ((language, suffix), size) in LANGUAGES.into_iter().zip(["Size", "Größe"]) {
        let Some(renderer) = renderer() else {
            return Ok(());
        };
        let (_dir, mut harness) = opened(language, renderer, WorkTab::Archive)?;
        harness.state_mut().set_appearance(krt());
        let picture = picture(&mut harness, &format!("browse-{suffix}.png"))?;
        let head = harness
            .get_all_by_label(size)
            .last()
            .ok_or("no size head")?
            .rect();
        assert_striped(&picture, head, &format!("browse {suffix}"));
    }
    Ok(())
}

#[test]
fn the_entities_tab_is_only_rendered() -> TestResult {
    for (language, suffix) in LANGUAGES {
        let Some(renderer) = renderer() else {
            return Ok(());
        };
        let (_dir, mut harness) = opened(language, renderer, WorkTab::Entities)?;
        tagging::wait_until(&mut harness, entity_picking::listed)?;
        entity_picking::select(&mut harness, "TEST_Ship")?;
        picture(&mut harness, &format!("entities-{suffix}.png"))?;
    }
    Ok(())
}

#[test]
fn the_sounds_tab_stripes_its_rows_in_the_table_stripe() -> TestResult {
    for (language, suffix) in LANGUAGES {
        let Some(renderer) = renderer() else {
            return Ok(());
        };
        let (_dir, mut harness) = entity_sounds::opened_with(
            language,
            SIZE,
            &sounding::FakeOutput::default(),
            Some(renderer),
        )?;
        harness
            .state_mut()
            .sounds_mut()
            .set_entity_text("TEST_Ship");
        harness.state_mut().sounds_mut().show_entity_text();
        entity_sounds::select_trigger(&mut harness, 1)?;
        harness.run_steps(3);
        harness.state_mut().set_appearance(krt());
        let picture = picture(&mut harness, &format!("sounds-{suffix}.png"))?;
        let head = harness
            .get_by_role_and_label(Role::ColumnHeader, "Soundbank")
            .rect();
        assert_striped(&picture, head, &format!("sounds {suffix}"));
    }
    Ok(())
}

#[test]
fn the_comparison_tiles_use_their_own_surface_above_the_panel() -> TestResult {
    for (language, suffix, start, added) in [
        (Language::BritishEnglish, "en-GB", "Compare", "Added 1"),
        (Language::German, "de-DE", "Vergleichen", "Hinzugefügt 1"),
    ] {
        let Some(renderer) = renderer() else {
            return Ok(());
        };
        let pair = comparing::pair()?;
        let mut model = Model::new(language);
        model.set_appearance(krt());
        model.set_channels(ChannelList::new(
            SearchPaths {
                default_library: Some(pair.dir.path().to_path_buf()),
                ..SearchPaths::default()
            },
            ManualChannels::default(),
        ));
        model.set_work_tab(WorkTab::Comparison);
        let mut harness = Harness::builder()
            .with_context_setup(p4kx_gui::theme::apply)
            .with_size(SIZE)
            .renderer(renderer)
            .build_ui_state(
                |ui, model: &mut Model| {
                    ui::show(ui, model);
                },
                model,
            );
        let tab = harness.state_mut().comparison_mut();
        tab.set_archive(ComparisonSide::Old, pair.old.clone());
        tab.set_archive(ComparisonSide::New, pair.new);
        harness.run_quiet();
        harness.get_by_label(start).click();
        tagging::wait_until(
            &mut harness,
            |model| matches!(model.comparison().status(), ComparisonStatus::Finished(view) if !view.is_filtering()),
        )?;
        let tile = harness
            .get_all_by_role_and_label(Role::Label, added)
            .next()
            .ok_or("no tile")?
            .rect();
        let picture = picture(&mut harness, &format!("comparison-{suffix}.png"))?;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "the point is inside the window"
        )]
        let inside = picture.at((tile.right() - 8.0) as u32, tile.center().y as u32);
        assert_eq!(inside, TILE_FILL, "{suffix}: the fill of the tile");
    }
    Ok(())
}
