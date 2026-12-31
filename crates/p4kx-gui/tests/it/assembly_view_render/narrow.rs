// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Return from a narrow Entity preview to the original tree row.

use std::error::Error;

use egui::Key;
use egui::accesskit::{NodeId, Role, TreeId};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use p4kx_gui::{Language, Model, ui};

use crate::entity_picking::{self, TestResult};
use crate::rendering::Window;
use crate::tagging;
use crate::waiting::{self, RunQuiet};

#[derive(Clone, Copy)]
pub(super) enum Open {
    Click,
    AccessibleClick,
    Enter,
}

pub(super) struct Origin {
    id: (NodeId, TreeId),
    y: f32,
}

pub(super) fn window(language: Language, query: &str) -> Result<Option<Window>, Box<dyn Error>> {
    use p4kx_gui::theme::window_metrics::{WINDOW_MIN_HEIGHT, WINDOW_MIN_WIDTH};

    let size = [WINDOW_MIN_WIDTH, WINDOW_MIN_HEIGHT];
    let Some(mut window) = super::listed_window(language, size)? else {
        return Ok(None);
    };
    if !query.is_empty() {
        window.harness.state_mut().entities_mut().set_query(query);
    }
    Ok(Some(window))
}

pub(super) fn open_ship(window: &mut Window, input: Open) -> Result<Origin, Box<dyn Error>> {
    let harness = &mut window.harness;
    harness.run_quiet();
    if matches!(input, Open::Enter) {
        harness.get_by_role(Role::Tree).focus();
        harness.key_press(Key::End);
        harness.run_quiet();
    }
    let row = harness.get_by_role_and_label(Role::TreeItem, super::SHIP);
    let work = ui::regions(&harness.ctx).work.ok_or("no workspace")?;
    assert!(
        work.contains_rect(row.rect()),
        "visible ship before opening"
    );
    let origin = Origin {
        id: row.accesskit_node().locate(),
        y: row.rect().center().y,
    };
    match input {
        Open::Click => row.click(),
        Open::AccessibleClick => row.click_accesskit(),
        Open::Enter => {
            assert!(row.is_focused(), "the ship has keyboard focus");
            harness.key_press(Key::Enter);
        }
    }
    tagging::wait_until(harness, entity_picking::resolved)?;
    super::built(window, None)?;
    Ok(origin)
}

impl Origin {
    pub(super) fn return_to_ship(self, harness: &mut Harness<'_, Model>) -> TestResult {
        let regions = ui::regions(&harness.ctx);
        let work = regions.work.ok_or("no workspace")?;
        let room = regions.work_room.ok_or("no scroll area")?;
        waiting::scroll_workspace_to_end(harness, work, room);
        harness.run_steps(3);
        let moved = ui::regions(&harness.ctx).work_room.ok_or("scrolled area")?;
        assert!(moved.top() < room.top(), "keep manual scroll position");
        let selected = harness.state().entities().selected().ok_or("no Entity")?;
        harness.key_press(Key::Enter);
        harness.run_quiet();
        assert_eq!(
            harness.state().entities().selected(),
            Some(selected),
            "retain the Entity"
        );
        let tree = harness
            .get_by_role_and_label(Role::Tree, "Entities")
            .accesskit_node();
        assert!(
            tree.is_focused_in_tree(),
            "keyboard focus on the Entity tree"
        );
        assert_eq!(
            tree.active_descendant().map(|node| node.locate()),
            Some(self.id),
            "active Entity"
        );
        let row = harness.get_by_role_and_label(Role::TreeItem, super::SHIP);
        assert_eq!(row.accesskit_node().locate(), self.id, "same Entity row");
        assert!(row.is_focused(), "focus on the ship");
        assert_eq!(
            row.accesskit_node().is_selected(),
            Some(true),
            "selected row"
        );
        let work = ui::regions(&harness.ctx).work.ok_or("no list viewport")?;
        let returned = row.rect().center().y;
        assert!(
            (returned - self.y).abs() * harness.ctx.pixels_per_point() <= 1.0,
            "ship moved from {} to {returned}",
            self.y
        );
        assert!(
            work.contains_rect(row.rect()),
            "entire ship row in the viewport"
        );
        Ok(())
    }
}
