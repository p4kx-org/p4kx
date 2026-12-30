// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! The Loadout header and its boundaries with the Entity list and preview.

use crate::entity_picking::{TestResult, Window, entries, opened_sized, select, settle};

use egui::accesskit::Role;
use egui::{Pos2, Shape, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use p4kx_gui::theme::window_metrics::SIDEBAR_RAIL_WIDTH;
use p4kx_gui::{Language, Model};

const WIDE: f32 = 1600.0;
const NARROW_WORK_WIDTH: f32 = 720.0;
const NARROW: f32 = NARROW_WORK_WIDTH + SIDEBAR_RAIL_WIDTH;
const ENTITY: &str = "TEST_Ship";

const fn reset_label(language: Language) -> &'static str {
    match language {
        Language::German => "Änderungen zurücksetzen",
        Language::BritishEnglish => "Reset changes",
    }
}

fn on_one_line(harness: &Harness<'_, Model>, language: Language) -> bool {
    let name = harness
        .get_by_role_and_label(Role::Label, ENTITY)
        .rect()
        .center()
        .y;
    let reset = harness
        .get_by_role_and_label(Role::Button, reset_label(language))
        .rect();
    (name - reset.center().y).abs() < 1.0
}

fn loaded(language: Language, width: f32) -> Result<Window, Box<dyn std::error::Error>> {
    let (dir, mut harness) = opened_sized(entries(), language, [width, 900.0])?;
    select(&mut harness, ENTITY)?;
    settle(&mut harness)?;
    Ok((dir, harness))
}

fn head_on_one_line(language: Language, width: f32) -> Result<bool, Box<dyn std::error::Error>> {
    let (_dir, harness) = loaded(language, width)?;
    Ok(on_one_line(&harness, language))
}

#[test]
fn the_small_touch_window_can_scroll_to_a_loadout_port() -> TestResult {
    use p4kx_settings::{Appearance, ControlDensity};

    let (_dir, mut harness) = loaded(Language::German, WIDE)?;
    harness.state_mut().set_appearance(Appearance {
        density: ControlDensity::Touch,
        ..Appearance::default()
    });
    crate::waiting::start_touch(&harness);
    harness.set_size(vec2(640.0, 400.0));
    harness.run_steps(5);
    assert!(
        harness.get_by_label("Zurück zur Liste").rect().height() >= 48.0,
        "touch return target"
    );
    let include = "hardpoint_weapon_nose einbeziehen";
    let regions = p4kx_gui::ui::regions(&harness.ctx);
    let work = regions.work.ok_or("missing work surface")?;
    let room = regions.work_room.ok_or("missing scroll range")?;
    assert!(
        room.contains_rect(harness.get_by_label(include).rect()),
        "{room:?} {:?}",
        harness.get_by_label(include).rect()
    );
    crate::waiting::scroll_workspace_to_end(&mut harness, work, room);
    let control = harness.get_by_label(include).rect();
    assert!(work.contains_rect(control), "{control:?} in {work:?}");
    let relay = harness.get_by_label("hardpoint_relay einbeziehen").rect();
    let stride = (relay.top() - control.top()).abs();
    let first = relay.top().min(control.top());
    assert!(
        stride >= 48.0 && 2.0f32.mul_add(stride, first) + control.height() <= work.bottom(),
        "three port rows must fit at touch density: {control:?}, {relay:?}, {work:?}"
    );
    let actions: Vec<_> = harness
        .query_all_by_role(Role::Button)
        .map(|button| button.rect())
        .filter(|rect| rect.intersects(control))
        .collect();
    assert!(actions.is_empty(), "port {control:?} overlaps {actions:?}");
    harness.get_by_label(include).click();
    harness.run_steps(3);
    assert!(
        harness
            .state()
            .entities()
            .loadout()
            .is_some_and(|session| session.change_counts().0 == 1)
    );
    Ok(())
}

#[test]
fn the_entity_list_preview_and_loadout_share_one_outline() -> TestResult {
    use p4kx_settings::{Accent, Appearance, DisplayMode};

    let (_dir, mut harness) = loaded(Language::German, WIDE)?;
    let scale = 1.5;
    harness.set_pixels_per_point(scale);
    harness.run_steps(2);
    harness.set_size(vec2(WIDE, 900.0));
    crate::waiting::start_touch(&harness);
    for (mode, accent) in [
        (DisplayMode::Dark, Accent::Flieder),
        (DisplayMode::Light, Accent::Flieder),
        (DisplayMode::DarkContrast, Accent::Flieder),
        (DisplayMode::LightContrast, Accent::Flieder),
        (DisplayMode::Dark, Accent::Krt),
    ] {
        harness.state_mut().set_appearance(Appearance {
            mode,
            accent,
            ..Default::default()
        });
        harness.run_steps(3);
        junction(&harness, accent)?;
    }
    Ok(())
}

#[test]
fn the_list_and_preview_resize_independently() -> TestResult {
    let (_dir, mut harness) = loaded(Language::BritishEnglish, WIDE)?;
    let distance = 48.0;
    for (offset, shift) in [
        (vec2(0.0, -distance), vec2(distance, 0.0)),
        (vec2(distance, 0.0), vec2(0.0, -distance)),
    ] {
        let start = junction(&harness, p4kx_settings::Accent::Flieder)?;
        let handle = start + offset;
        harness.hover_at(handle);
        harness.step();
        harness.drag_at(handle);
        harness.step();
        harness.hover_at(handle + shift);
        harness.run_steps(2);
        harness.drop_at(handle + shift);
        harness.run_steps(3);
        let moved = junction(&harness, p4kx_settings::Accent::Flieder)?;
        assert!(
            moved.distance(start + shift) <= 2.0,
            "{start:?} + {shift:?} -> {moved:?}"
        );
    }
    Ok(())
}

fn junction(
    harness: &Harness<'_, Model>,
    accent: p4kx_settings::Accent,
) -> Result<Pos2, Box<dyn std::error::Error>> {
    let radius = if accent == p4kx_settings::Accent::Flieder {
        egui::CornerRadius::same(flieder_egui::design::metrics::CONTROL_RADIUS)
    } else {
        p4kx_gui::theme::tokens::CORNER_BOX
    };

    let name = harness
        .get_by_role_and_label(Role::Label, ENTITY)
        .rect()
        .center();
    let shapes = &harness.output().shapes;
    let mut outlines = shapes.iter().filter_map(|clipped| match &clipped.shape {
        Shape::Rect(frame)
            if frame.corner_radius == radius
                && frame.stroke.width > 0.0
                && frame.rect.contains(name) =>
        {
            Some(frame.rect)
        }
        _ => None,
    });
    let group = outlines.next().ok_or("missing work surface outline")?;
    assert!(outlines.next().is_none(), "nested Loadout outline");

    let mut lines = shapes.iter().filter_map(|clipped| match &clipped.shape {
        Shape::LineSegment {
            points: [a, b],
            stroke,
        } if stroke.width > 0.0 && group.contains(*a) && group.contains(*b) => {
            Some((*a, *b, stroke.width))
        }
        _ => None,
    });
    let (top, bottom, width) = lines
        .clone()
        .filter(|(a, b, _)| {
            (a.x - b.x).abs() < f32::EPSILON
                && a.x < name.x
                && a.y < group.center().y
                && b.y > name.y
        })
        .max_by(|(a, b, _), (c, d, _)| (b.y - a.y).total_cmp(&(d.y - c.y)))
        .ok_or("missing vertical list divider")?;
    let handle = harness
        .query_all_by_role(Role::Splitter)
        .map(|node| node.rect())
        .find(|rect| rect.height() > rect.width() && (rect.center().x - bottom.x).abs() <= width)
        .ok_or("the list divider must have a matching resize target")?;
    let (left, _, _) = lines
        .find(|(a, b, _)| {
            (a.y - b.y).abs() < f32::EPSILON
                && a.y > top.y
                && a.y < name.y
                && (a.x - handle.right()).abs() <= width
                && b.x > name.x
        })
        .ok_or("the preview divider must meet the list resize target")?;
    Ok(Pos2::new(top.x, left.y))
}

#[test]
fn the_changes_sit_beside_the_name_in_a_wide_window() -> TestResult {
    assert!(head_on_one_line(Language::BritishEnglish, WIDE)?);
    assert!(head_on_one_line(Language::German, WIDE)?);
    Ok(())
}

#[test]
fn the_dedicated_inspector_has_room_for_the_german_actions() -> TestResult {
    let (_dir, harness) = loaded(Language::German, NARROW)?;
    assert!(
        on_one_line(&harness, Language::German),
        "single-pane German header"
    );
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "Zurück zur Liste")
            .is_some(),
        "return action"
    );
    Ok(())
}

#[test]
fn the_same_head_fits_on_one_line_in_the_shorter_language() -> TestResult {
    assert!(head_on_one_line(Language::BritishEnglish, NARROW)?);
    Ok(())
}
