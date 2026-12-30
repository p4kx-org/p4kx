// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! The Tags tab drawn by wgpu, rendered headless by `egui_kittest`.
//!
//! The test needs a graphics adapter, a software one is enough, and returns early without one.
//! `P4KX_RENDER_DIR` names a folder the rendered windows are written to as PNG files.

use crate::tagging;

use crate::rendering::{count_colour, save};
use std::panic::catch_unwind;

use crate::software_wgpu::software_wgpu_setup;
use eframe::egui_wgpu::RendererOptions;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use egui_kittest::wgpu::{WgpuTestRenderer, create_render_state};
use p4kx_gui::theme::tags_metrics::TAGS_NAME_MIN_WIDTH;
use p4kx_gui::{Language, Model, WorkTab, ui};
use p4kx_testkit::TestEntry;
use tagging::{TestResult, archive, forge, forge_many, wait_until};

#[expect(
    clippy::print_stderr,
    reason = "tells the test run why a test checked nothing"
)]
fn renderer() -> Option<WgpuTestRenderer> {
    let state =
        catch_unwind(|| create_render_state(software_wgpu_setup(), RendererOptions::PREDICTABLE))
            .ok();
    if state.is_none() {
        eprintln!("no graphics adapter: the test checks nothing");
    }
    state.map(WgpuTestRenderer::from_render_state)
}

fn window(
    renderer: WgpuTestRenderer,
    language: Language,
    dir: &std::path::Path,
    (size, forge): ([f32; 2], Vec<u8>),
) -> Result<Harness<'static, Model>, Box<dyn std::error::Error>> {
    let path = archive(dir, vec![TestEntry::zstd("Data\\Game2.dcb", forge)])?;
    let mut harness = Harness::builder()
        .with_context_setup(p4kx_gui::theme::apply)
        .with_size(size)
        .renderer(renderer)
        .build_ui_state(
            |ui, model: &mut Model| {
                ui::show(ui, model);
            },
            Model::new(language),
        );
    harness.state_mut().open(path, || {});
    wait_until(&mut harness, |model| model.browser().is_some())?;
    harness.state_mut().set_work_tab(WorkTab::Tags);
    harness.run_steps(2);
    wait_until(&mut harness, tagging::read)?;
    Ok(harness)
}

fn assert_marker(data: &[u8], width: u32, harness: &Harness<'_, Model>, name: &str) -> TestResult {
    use flieder_egui::design::{Mode, Palette};

    let tabs = ui::regions(&harness.ctx).tabs.ok_or("missing navigation")?;
    let [_, top, _, bottom] = crate::rendering::pixels(tabs);
    let stride = usize::try_from(width)? * 4;
    let bar = data
        .get(usize::try_from(top)? * stride..usize::try_from(bottom)? * stride)
        .ok_or("navigation outside the rendered window")?;
    let marker = Palette::brand(Mode::Dark).workspace().nav_marker;
    let colour = egui::Color32::from_rgb(marker.red, marker.green, marker.blue);
    assert!(
        count_colour(bar, colour) > 0,
        "{name} lacks the active Tags marker"
    );
    Ok(())
}

#[test]
fn the_tag_tree_is_drawn_with_its_head_rows_and_chevrons() -> TestResult {
    for (language, name) in [
        (Language::BritishEnglish, "tags-en-GB.png"),
        (Language::German, "tags-de-DE.png"),
    ] {
        let Some(renderer) = renderer() else {
            return Ok(());
        };
        let dir = tempfile::tempdir()?;
        let mut harness = window(renderer, language, dir.path(), ([1100.0, 560.0], forge()))?;
        let expand = if language == Language::German {
            "Weapon aufklappen"
        } else {
            "Expand Weapon"
        };
        harness.get_by_role_and_label(Role::Button, expand).click();
        harness.run_steps(3);
        harness
            .get_by_role_and_label(Role::Button, "Weapon.Gun")
            .click();
        harness.run_steps(3);

        let image = harness.render()?;
        let (width, height) = (image.width(), image.height());
        let data = image.into_raw();
        save(name, width, height, &data)?;

        assert_marker(&data, width, &harness, name)?;
    }
    Ok(())
}

#[test]
fn the_tab_is_drawn_at_the_design_sizes_in_both_languages_with_and_without_a_search() -> TestResult
{
    for (language, tag) in [
        (Language::BritishEnglish, "en-GB"),
        (Language::German, "de-DE"),
    ] {
        for size in [[1280.0, 800.0], [640.0, 400.0]] {
            let Some(renderer) = renderer() else {
                return Ok(());
            };
            let dir = tempfile::tempdir()?;
            let mut harness = window(renderer, language, dir.path(), (size, forge()))?;
            let expand = if language == Language::German {
                "Weapon aufklappen"
            } else {
                "Expand Weapon"
            };
            harness.get_by_role_and_label(Role::Button, expand).click();
            harness.run_steps(3);
            harness
                .get_by_role_and_label(Role::Button, "Weapon.Gun")
                .click();
            harness.run_steps(3);
            for (searched, query) in [("", ""), ("-search", "gun")] {
                harness.state_mut().tags_mut().set_query(query);
                harness.run_steps(3);
                let image = harness.render()?;
                let name = format!("tags-{}x{}-{tag}{searched}.png", size[0], size[1]);
                let (width, height) = (image.width(), image.height());
                let data = image.into_raw();
                save(&name, width, height, &data)?;
                assert_marker(&data, width, &harness, &name)?;
            }
        }
    }
    Ok(())
}

#[test]
fn a_deep_tree_in_a_narrow_window_scrolls_sideways_instead_of_overlapping() -> TestResult {
    let Some(renderer) = renderer() else {
        return Ok(());
    };
    let dir = tempfile::tempdir()?;
    let mut harness = window(
        renderer,
        Language::BritishEnglish,
        dir.path(),
        ([640.0, 760.0], forge_many(100, 12)),
    )?;
    for position in 0..11 {
        harness.state_mut().tags_mut().toggle(position);
    }
    harness.run_steps(4);
    let point = harness
        .get_by_role_and_label(Role::Button, "Tag0.Tag1.Tag2")
        .rect()
        .center();
    harness.event(egui::Event::PointerMoved(point));
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: egui::vec2(0.0, -5.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run_steps(12);

    let image = harness.render()?;
    save(
        "tags-narrow-en-GB.png",
        image.width(),
        image.height(),
        &image.into_raw(),
    )?;
    let name = harness
        .get_by_role_and_label(
            Role::Button,
            "Tag0.Tag1.Tag2.Tag3.Tag4.Tag5.Tag6.Tag7.Tag8.Tag9.Tag10.Tag11",
        )
        .rect();
    assert!(
        name.width() >= TAGS_NAME_MIN_WIDTH - 0.5,
        "the tag column keeps its width: {name:?}"
    );
    Ok(())
}
