// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! The Browse tab in states that stress its layout, and the sidebar behind its rail.

use std::error::Error;

use egui::accesskit::Role;
use egui::{Id, Key, Memory};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use p4kx_gui::theme::desktop::SIDEBAR_MIN_WIDTH;
use p4kx_gui::theme::window_metrics::{SIDEBAR_RAIL_WIDTH, WORK_MIN_WIDTH};
use p4kx_gui::ui::Regions;
use p4kx_gui::{Model, PreviewTab, WorkTab, ui};

use super::{DEFAULT, LANGUAGES, MID, MIN, entity_entries, opened, problems, renderer, shot};
use crate::entity_picking::TestResult;
use crate::tagging::{archive, harness_sized, wait_until};
use crate::waiting::{RunQuiet, reveal, wait_for_model};

fn search_model(harness: &mut Harness<'_, Model>) -> TestResult {
    let browser = harness.state_mut().browser_mut().ok_or("no Archive")?;
    browser.search("gun.cgf", || {});
    wait_for_model(harness, "the search", |model| {
        model
            .browser()
            .is_some_and(|browser| !browser.is_searching())
    })?;
    harness.run_quiet();
    Ok(())
}

fn open_model(harness: &mut Harness<'_, Model>) -> Result<Id, Box<dyn Error>> {
    harness.get_by_label("gun.cgf").click();
    harness.step();
    let clicked = harness
        .ctx
        .interaction_snapshot(|snapshot| snapshot.clicked)
        .ok_or("no clicked Entry cell")?;
    wait_for_model(harness, "the model preview", |model| {
        model.preview_tab() == PreviewTab::Model
    })?;
    harness.run_quiet();
    Ok(clicked)
}

#[test]
fn the_model_preview_keeps_the_list_reachable() -> TestResult {
    let mut found = Vec::new();
    for size in [MIN, MID, DEFAULT] {
        for (language, suffix, _, _) in LANGUAGES {
            let Some(renderer) = renderer() else {
                return Ok(());
            };
            let (_dir, mut harness) = opened(WorkTab::Archive, language, size, renderer)?;
            search_model(&mut harness)?;
            let initial = harness.get_by_label("gun.cgf").rect().center().y;
            reveal(&mut harness, "gun.cgf");
            harness.run_quiet();
            let scrolled = harness.get_by_label("gun.cgf").rect().center().y;
            let clicked = open_model(&mut harness)?;
            if size == MIN {
                assert!(scrolled < initial, "scroll to the Entry before opening");
                check_return(&mut harness, language, scrolled, clicked)?;
            } else if size == DEFAULT {
                let regions = ui::regions(&harness.ctx);
                assert!(
                    regions.list.is_some() && regions.preview.is_some(),
                    "room for both panes"
                );
            }
            let name = format!("browse-model-{}x{}-{suffix}", size[0], size[1]);
            shot(&mut harness, &name)?;
            found.extend(problems(&harness, &name));
        }
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
    Ok(())
}

fn check_return(
    harness: &mut Harness<'_, Model>,
    language: p4kx_gui::Language,
    scrolled: f32,
    clicked: Id,
) -> TestResult {
    let (back, details) = if language == p4kx_gui::Language::German {
        ("Zurück zur Liste", "Details anzeigen")
    } else {
        ("Back to list", "Show details")
    };
    let before = harness
        .state()
        .browser()
        .ok_or("Archive")?
        .selected_entry()
        .ok_or("Entry")?;
    let regions = ui::regions(&harness.ctx);
    assert!(
        regions.list.is_none() && regions.preview.is_some(),
        "dedicated preview"
    );
    let button = harness.get_by_role_and_label(Role::Button, back);
    assert!(
        regions
            .work
            .ok_or("work area")?
            .contains_rect(button.rect()),
        "visible return action at {:?}",
        button.rect()
    );
    assert!(button.is_focused(), "focus reaches the return action");
    harness.key_press(Key::Enter);
    harness.run_quiet();
    let regions = ui::regions(&harness.ctx);
    assert!(
        regions.list.is_some() && regions.preview.is_none(),
        "dedicated list"
    );
    let browser = harness.state().browser().ok_or("Archive")?;
    assert_eq!(browser.selected_entry(), Some(before), "retain selection");
    assert_eq!(browser.search_text(), "gun.cgf", "retain search");
    assert!(
        harness
            .query_by_role_and_label(Role::Button, details)
            .is_some(),
        "open the retained selection"
    );
    check_entry_focus(harness, &regions, scrolled, clicked)?;
    harness.key_press(Key::Enter);
    harness.run_quiet();
    assert!(
        ui::regions(&harness.ctx).preview.is_some(),
        "reopen details"
    );
    Ok(())
}

fn check_entry_focus(
    harness: &Harness<'_, Model>,
    regions: &Regions,
    scrolled: f32,
    clicked: Id,
) -> TestResult {
    let opener = harness.get_by_label("gun.cgf");
    let returned = opener.rect().center().y;
    assert!(
        (returned - scrolled).abs() * harness.ctx.pixels_per_point() <= 1.0,
        "Entry moved from {scrolled} to {returned} on return"
    );
    assert_eq!(
        harness.ctx.memory(Memory::focused),
        Some(clicked),
        "focus returns to the clicked cell"
    );
    assert!(
        regions
            .work
            .ok_or("work area")?
            .contains(opener.rect().center()),
        "visible Entry after return"
    );
    Ok(())
}

fn with_record_selected(harness: &mut Harness<'_, Model>) -> TestResult {
    let browser = harness.state_mut().browser_mut().ok_or("no Archive")?;
    browser.search_records("TEST_Ship", || {});
    wait_for_model(harness, "the Record search", |model| {
        model
            .browser()
            .is_some_and(|browser| !browser.is_searching_records())
    })?;
    let record = {
        let browser = harness.state().browser().ok_or("no Archive")?;
        let matches = browser.record_matches().ok_or("no matches")?;
        matches.first().copied().ok_or("no Record found")?
    };
    harness
        .state_mut()
        .browser_mut()
        .ok_or("no Archive")?
        .pick_record(record);
    harness.state_mut().set_preview_tab(PreviewTab::Record);
    wait_for_model(harness, "the Record search view", |model| {
        model
            .browser()
            .is_some_and(p4kx_gui::Browser::shows_records)
    })?;
    harness.run_quiet();
    Ok(())
}

#[test]
fn the_record_search_stacks_its_actions_in_a_small_window() -> TestResult {
    let mut found = Vec::new();
    for size in [MIN, DEFAULT] {
        for (language, suffix, _, _) in LANGUAGES {
            let Some(renderer) = renderer() else {
                return Ok(());
            };
            let (_dir, mut harness) = opened(WorkTab::Archive, language, size, renderer)?;
            with_record_selected(&mut harness)?;
            let name = format!("browse-records-{}x{}-{suffix}", size[0], size[1]);
            shot(&mut harness, &name)?;
            found.extend(problems(&harness, &name));
        }
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
    Ok(())
}

#[test]
fn a_window_shrunk_to_the_smallest_size_keeps_the_table_inside_its_panel() -> TestResult {
    for (language, suffix, _, _) in LANGUAGES {
        let Some(renderer) = renderer() else {
            return Ok(());
        };
        let (_dir, mut harness) = opened(WorkTab::Archive, language, DEFAULT, renderer)?;
        harness.set_size(egui::vec2(MIN[0], MIN[1]));
        harness.run_quiet();
        let name = format!("browse-shrunk-{suffix}");
        shot(&mut harness, &name)?;
        let found = problems(&harness, &name);
        assert!(found.is_empty(), "{}", found.join("\n"));
        let edge = SIDEBAR_RAIL_WIDTH + WORK_MIN_WIDTH;
        for head in harness.query_all_by_role(Role::ColumnHeader) {
            assert!(
                head.rect().right() <= edge + 1.0,
                "the column head {:?} ends inside the work surface at {edge}",
                head.rect()
            );
        }
    }
    Ok(())
}

#[test]
fn the_sidebar_hides_behind_a_rail_below_the_collapse_width() -> TestResult {
    for (language, _, show, hide) in LANGUAGES {
        let dir = tempfile::tempdir()?;
        let path = archive(dir.path(), entity_entries())?;
        let mut narrow = harness_sized(Model::new(language), [860.0, 600.0]);
        narrow.state_mut().open(path.clone(), || {});
        wait_until(&mut narrow, |model| model.browser().is_some())?;
        assert!(
            narrow.query_by_label("Data.p4k").is_none(),
            "a narrow window hides the sidebar"
        );
        narrow.get_by_role_and_label(Role::Button, show).click();
        narrow.run_steps(3);
        assert!(
            narrow.query_by_label("Data.p4k").is_some(),
            "the rail button shows the sidebar"
        );
        let side = ui::regions(&narrow.ctx)
            .sidebar
            .ok_or("no sidebar region")?;
        assert!(
            (side.width() - SIDEBAR_MIN_WIDTH).abs() < 1.0,
            "it opens at its minimum width, not at {}",
            side.width()
        );
        narrow.get_by_role_and_label(Role::Button, hide).click();
        narrow.run_steps(3);
        assert!(
            narrow.query_by_label("Data.p4k").is_none(),
            "and hides it again"
        );

        let mut wide = harness_sized(Model::new(language), [1040.0, 600.0]);
        wide.state_mut().open(path, || {});
        wait_until(&mut wide, |model| model.browser().is_some())?;
        assert!(
            wide.query_by_label("Data.p4k").is_some(),
            "a wide window shows the sidebar"
        );
        assert!(
            wide.query_by_role_and_label(Role::Button, show).is_none()
                && wide.query_by_role_and_label(Role::Button, hide).is_none(),
            "and has no rail"
        );
    }
    Ok(())
}
