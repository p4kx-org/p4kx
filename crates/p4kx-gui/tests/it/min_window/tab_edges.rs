// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Workspace tabs at the edges of the smallest Entity window.

use egui::accesskit::Role;
use egui::{Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, Rect, Shape, TouchPhase};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::{Harness, Node};
use p4kx_gui::{Language, Model, WorkTab};

use crate::assembly_view_render;
use crate::entity_picking::TestResult;
use crate::waiting::RunQuiet;

#[test]
fn the_entity_workspace_keeps_both_tab_edges_readable() -> TestResult {
    for (language, left, right, first) in [
        (
            Language::German,
            "Lokalisierung",
            "Charaktere",
            "Durchsuchen",
        ),
        (
            Language::BritishEnglish,
            "Localisation",
            "Characters",
            "Browse",
        ),
    ] {
        let Some(mut scene) = assembly_view_render::entities_window(language, super::MIN)? else {
            return Ok(());
        };
        let window = &mut scene.harness;
        window.run_quiet();
        let viewport = window.get_by_role(Role::TabList).rect();
        let start = tab_rect(window, left);
        let visible = viewport.intersect(start);
        assert!(
            start.left() < viewport.left() && visible.is_positive(),
            "{left} at {start:?} in {viewport:?}"
        );
        check_edge(window, left, visible, "left")?;

        let shift = viewport.right() - visible.width() - tab_rect(window, right).left();
        scroll(window, shift)?;
        let end = tab_rect(window, right);
        assert!(
            end.right() > viewport.right(),
            "{right} at {end:?} in {viewport:?}"
        );
        check_edge(window, right, viewport.intersect(end), "right")?;
        scroll(window, -shift)?;
        assert!(
            (tab_rect(window, left).right() - start.right()).abs() <= 1.0,
            "return to {left}"
        );

        check_keyboard(window, viewport, right, first);
    }
    Ok(())
}

fn check_keyboard(window: &mut Harness<'_, Model>, viewport: Rect, characters: &str, first: &str) {
    window.get_by_role_and_label(Role::Tab, "Entities").focus();
    window.run_quiet();
    for (key, title, active) in [
        (Key::End, "UI", WorkTab::Ui),
        (Key::ArrowLeft, characters, WorkTab::Characters),
        (Key::Home, first, WorkTab::Archive),
    ] {
        window.key_press(key);
        window.run_quiet();
        let tab = window.get_by_role_and_label(Role::Tab, title);
        assert!(
            tab.is_focused() && viewport.contains_rect(tab.rect()),
            "{title}"
        );
        assert_eq!(
            tab.accesskit_node().is_selected(),
            Some(true),
            "selection after {key:?}"
        );
        assert_eq!(window.state().work_tab(), active, "workspace after {key:?}");
    }
}

#[must_use]
fn tab_rect(window: &Harness<'_, Model>, title: &str) -> Rect {
    window.get_by_role_and_label(Role::Tab, title).rect()
}

fn scroll_offset(list: Node<'_>) -> Result<f64, &'static str> {
    list.accesskit_node()
        .scroll_x()
        .ok_or("missing tab scroll offset")
}

fn scroll(window: &mut Harness<'_, Model>, delta: f32) -> TestResult {
    let list = window.get_by_role(Role::TabList);
    let offset = scroll_offset(list)?;
    window.event(Event::PointerMoved(list.rect().center()));
    window.event(Event::MouseWheel {
        unit: MouseWheelUnit::Point,
        delta: egui::vec2(delta, 0.0),
        phase: TouchPhase::Move,
        source: MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    });
    window.run_quiet();
    let moved = scroll_offset(window.get_by_role(Role::TabList))?;
    assert!(
        (moved - offset + f64::from(delta)).abs() <= 1.0,
        "scroll by {delta} from {offset} to {moved}"
    );
    assert_eq!(
        window.state().work_tab(),
        WorkTab::Entities,
        "wheel keeps selection"
    );
    Ok(())
}

fn check_edge(
    window: &mut Harness<'_, Model>,
    title: &str,
    visible: Rect,
    edge: &str,
) -> TestResult {
    let bounds = visible.expand(0.5 / window.output().pixels_per_point);
    assert!(
        window.output().shapes.iter().any(|clip| {
            matches!(&clip.shape, Shape::Rect(image) if image.brush.is_some()
            && bounds.intersect(clip.clip_rect).contains_rect(image.rect)
            && (visible.center().x - image.rect.center().x).abs() <= 0.5)
        }),
        "missing complete icon for {title} at {visible:?}"
    );
    assert!(
        !window.output().shapes.iter().any(|clip| {
            matches!(&clip.shape, Shape::Text(text) if text.galley.text() == title
            && visible.intersects(text.visual_bounding_rect()))
        }),
        "unexpected text beside compact icon for {title}"
    );
    let active = window.get_by_role_and_label(Role::Tab, "Entities");
    assert_eq!(
        active.accesskit_node().is_selected(),
        Some(true),
        "Entities remains selected"
    );
    assert!(
        window
            .get_by_role(Role::TabList)
            .rect()
            .contains_rect(active.rect()),
        "Entities remains fully visible"
    );
    window
        .ctx
        .global_style_mut(|style| style.interaction.tooltip_delay = 0.0);
    window.event(Event::PointerMoved(visible.center()));
    window.run_quiet();
    assert!(
        window
            .get_by_role(Role::Tooltip)
            .query_by_value(title)
            .is_some(),
        "{title}"
    );
    let language = window.state().texts().language();
    super::shot(window, &format!("tabs-{edge}-{}", language.tag()))?;
    window.event(Event::PointerGone);
    window.run_quiet();
    Ok(())
}
