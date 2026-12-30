// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use super::{LANGUAGES, Picture, TestResult, opened, picture, renderer};
use crate::rendering::pixels;
use flieder_egui::design::{Mode, Palette, Rgb};
use p4kx_gui::{Language, WorkTab, ui};
use p4kx_settings::{Accent, Appearance, DisplayMode};

fn assert_contains(snapshot: &Picture, name: &str, rgb: Rgb) {
    let rgba = [rgb.red, rgb.green, rgb.blue, 255];
    assert!(
        snapshot.data.as_chunks::<4>().0.contains(&rgba),
        "{name} lacks {rgb:?}"
    );
}

#[test]
fn the_archive_and_table_use_the_chosen_palette_after_a_switch() -> TestResult {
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
            assert_contains(&snapshot, &name, rgb);
        }
    }
    Ok(())
}

#[test]
fn flieder_navigation_uses_the_active_palette() -> TestResult {
    for (language, suffix) in LANGUAGES {
        let Some(adapter) = renderer() else {
            return Ok(());
        };
        let (_dir, mut harness) = opened(language, adapter, WorkTab::Archive)?;
        for (mode, choice) in [
            (Mode::Dark, DisplayMode::Dark),
            (Mode::Light, DisplayMode::Light),
            (Mode::DarkContrast, DisplayMode::DarkContrast),
            (Mode::LightContrast, DisplayMode::LightContrast),
        ] {
            harness.state_mut().set_appearance(Appearance {
                mode: choice,
                accent: Accent::Flieder,
                reduce_motion: true,
                ..Appearance::default()
            });
            let name = format!("archive-{suffix}-{mode:?}.png");
            let snapshot = picture(&mut harness, &name)?;
            let colours = Palette::brand(mode);
            for rgb in [colours.panel, colours.canvas] {
                assert_contains(&snapshot, &name, rgb);
            }
            let tabs = ui::regions(&harness.ctx).tabs.ok_or("no workspace tabs")?;
            let [left, top, right, bottom] = pixels(tabs);
            let marker = colours.workspace().nav_marker;
            assert!(
                (top..bottom).any(|y| (left..right)
                    .any(|x| snapshot.at(x, y) == [marker.red, marker.green, marker.blue])),
                "{name} lacks the active marker in {tabs:?}"
            );
        }
    }
    Ok(())
}
