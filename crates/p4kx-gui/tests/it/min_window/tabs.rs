// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! One layout test per work tab.

use std::collections::HashSet;

use egui::Shape;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use flieder_egui::Density;
use p4kx_gui::theme::window_metrics::{
    SIDEBAR_RAIL_WIDTH, WORK_MIN_HEIGHT, WORK_MIN_WIDTH, WRAPPED_ACTIONS_HEIGHT,
};
use p4kx_gui::{Language, Model, WorkTab, ui};
use p4kx_settings::{Accent, Appearance, ControlDensity};

use super::MIN;
use crate::entity_picking::TestResult;

#[test]
fn the_rail_and_the_work_surface_of_the_smallest_window_have_their_metrics() -> TestResult {
    for language in [Language::BritishEnglish, Language::German] {
        let Some(renderer) = super::renderer() else {
            return Ok(());
        };
        let (_dir, harness) = super::opened(WorkTab::Search, language, MIN, renderer)?;
        let regions = ui::regions(&harness.ctx);
        let rail = regions.rail.ok_or("no rail")?;
        let work = regions.work.ok_or("no work surface")?;
        assert!(
            (rail.width() - SIDEBAR_RAIL_WIDTH).abs() < 0.5,
            "{language:?}: the rail is {} wide, not {SIDEBAR_RAIL_WIDTH}",
            rail.width()
        );
        assert!(
            (work.width() - WORK_MIN_WIDTH).abs() < 0.5,
            "{language:?}: the work surface shows {} of {WORK_MIN_WIDTH}",
            work.width()
        );
    }
    Ok(())
}

#[test]
fn the_navigation_clears_the_rail_in_each_density() -> TestResult {
    let Some(renderer) = super::renderer() else {
        return Ok(());
    };
    let (_dir, mut harness) = super::opened(WorkTab::Archive, Language::German, MIN, renderer)?;
    for density in [
        ControlDensity::Compact,
        ControlDensity::Comfortable,
        ControlDensity::Touch,
    ] {
        if density == ControlDensity::Touch {
            crate::waiting::start_touch(&harness);
        }
        for accent in [Accent::Flieder, Accent::Krt] {
            harness.state_mut().set_appearance(Appearance {
                density,
                accent,
                ..Appearance::default()
            });
            harness.run_steps(4);
            for label in ["Seitenleiste einblenden", "Seitenleiste ausblenden"] {
                super::check_navigation(&harness, Language::German, label)?;
                harness.get_by_role_and_label(Role::Button, label).click();
                harness.run_steps(4);
            }
        }
    }
    Ok(())
}

#[test]
fn a_wrapped_german_toolbar_reserves_its_second_row_only_while_it_wraps() -> TestResult {
    let Some(renderer) = super::renderer() else {
        return Ok(());
    };
    let (_dir, mut harness) = super::opened(WorkTab::Archive, Language::German, MIN, renderer)?;
    let height = |harness: &Harness<'_, Model>| {
        ui::regions(&harness.ctx)
            .work_room
            .map(|room| room.height())
            .ok_or("no work room")
    };

    let density = Density::Comfortable;
    let flieder = WORK_MIN_HEIGHT + density.gap();
    for (accent, base) in [(Accent::Flieder, flieder), (Accent::Krt, WORK_MIN_HEIGHT)] {
        harness.state_mut().set_appearance(Appearance {
            accent,
            ..Appearance::default()
        });
        harness.set_size(MIN.into());
        harness.run_steps(4);
        assert!(
            (height(&harness)? - (base + WRAPPED_ACTIONS_HEIGHT)).abs() < 0.5,
            "{accent:?} wrapped toolbar reserves its second row: {}",
            height(&harness)?
        );

        harness.set_size(egui::vec2(1280.0, MIN[1]));
        harness.run_steps(4);
        assert!(
            (height(&harness)? - base).abs() < 0.5,
            "{accent:?} drops the reserve after widening the window: {}",
            height(&harness)?
        );
    }
    Ok(())
}

#[test]
fn the_browse_tab_keeps_its_controls_apart() -> TestResult {
    super::every_size(WorkTab::Archive, "browse")
}

#[test]
fn the_comparison_tab_keeps_its_controls_apart() -> TestResult {
    super::every_size(WorkTab::Comparison, "comparison")
}

#[test]
fn the_query_tab_keeps_its_controls_apart() -> TestResult {
    super::every_size(WorkTab::Query, "query")
}

#[test]
fn the_localization_tab_keeps_its_controls_apart() -> TestResult {
    super::every_size(WorkTab::Localization, "localization")
}

#[test]
fn the_tags_tab_keeps_its_controls_apart() -> TestResult {
    super::every_size(WorkTab::Tags, "tags")
}

#[test]
fn the_search_tab_keeps_its_controls_apart() -> TestResult {
    super::every_size(WorkTab::Search, "search")
}

#[test]
fn the_entities_tab_keeps_its_controls_apart() -> TestResult {
    super::every_size(WorkTab::Entities, "entities")
}

#[test]
fn the_sounds_tab_keeps_its_controls_apart() -> TestResult {
    super::every_size(WorkTab::Sounds, "sounds")
}

#[test]
fn the_characters_tab_keeps_its_controls_apart() -> TestResult {
    super::every_size(WorkTab::Characters, "characters")
}

#[test]
fn the_ui_tab_keeps_its_controls_apart() -> TestResult {
    super::every_size(WorkTab::Ui, "ui")
}

#[test]
fn the_buttons_of_the_search_and_localization_tabs_show_without_scrolling_at_the_smallest_window()
-> TestResult {
    let buttons = [
        (
            WorkTab::Search,
            [
                (Language::BritishEnglish, "Search"),
                (Language::German, "Suchen"),
            ],
        ),
        (
            WorkTab::Localization,
            [
                (Language::BritishEnglish, "Copy text"),
                (Language::German, "Text kopieren"),
            ],
        ),
    ];
    for (tab, labels) in buttons {
        for (language, label) in labels {
            let Some(renderer) = super::renderer() else {
                return Ok(());
            };
            let (_dir, harness) = super::opened(tab, language, MIN, renderer)?;
            let work = ui::regions(&harness.ctx).work.ok_or("no work surface")?;
            let button = harness.get_by_role_and_label(Role::Button, label).rect();
            assert!(
                work.contains_rect(button),
                "{tab:?} {language:?}: the button {label} at {button:?} lies outside {work:?}"
            );
        }
    }
    Ok(())
}

const WIDE: [f32; 2] = [2560.0, 1080.0];

#[test]
fn the_wide_header_switches_to_a_separate_row_at_minimum_width() -> TestResult {
    for language in Language::ALL {
        let Some(renderer) = super::renderer() else {
            return Ok(());
        };
        let (_dir, mut harness) = super::opened(WorkTab::Archive, language, WIDE, renderer)?;
        let regions = ui::regions(&harness.ctx);
        let body = regions.list.ok_or("list")?;
        assert!(
            body.width() <= f32::from(flieder_egui::design::metrics::WORKSPACE_LIMIT),
            "bounded width {body:?}"
        );
        assert!(
            (body.center().x - regions.work.ok_or("workspace")?.center().x).abs() <= 1.0,
            "centred list"
        );
        super::shot(&mut harness, &format!("wide-{}", language.tag()))?;
        harness.set_size(egui::vec2(MIN[0], MIN[1]));
        harness.run_steps(4);
        let small = ui::regions(&harness.ctx);
        assert!(
            small.tabs.ok_or("compact navigation")?.top() >= small.header.ok_or("header")?.bottom(),
            "second row"
        );
    }
    Ok(())
}

fn check_icons(harness: &Harness<'_, Model>, language: Language) -> TestResult {
    let list = harness.get_by_role_and_label(
        Role::TabList,
        match language {
            Language::German => "Arbeitsbereich",
            Language::BritishEnglish => "Workspace",
        },
    );
    let mut icons = HashSet::new();
    for tab in list.query_all_by_role(Role::Tab) {
        let face = tab.rect().intersect(list.rect());
        let texture = harness.output().shapes.iter().find_map(|clip| {
            if let Shape::Rect(frame) = &clip.shape
                && face.contains_rect(frame.rect)
                && let Some(brush) = &frame.brush
            {
                Some(brush.fill_texture_id)
            } else {
                None
            }
        });
        assert!(
            icons.insert(texture.ok_or("missing workspace icon")?),
            "distinct task symbols"
        );
    }
    assert_eq!(icons.len(), 10, "all workspaces");
    let menu = harness.get_by_role(Role::MenuBar);
    assert!(
        menu.query_by_role(Role::ScrollView).is_none(),
        "full width menu"
    );

    Ok(())
}

#[test]
fn the_wide_header_preserves_the_brand_gap_at_every_density() -> TestResult {
    for language in Language::ALL {
        let Some(renderer) = super::renderer() else {
            return Ok(());
        };
        let (_dir, mut harness) = super::opened(WorkTab::Archive, language, WIDE, renderer)?;
        for density in [
            ControlDensity::Comfortable,
            ControlDensity::Compact,
            ControlDensity::Touch,
        ] {
            if density == ControlDensity::Touch {
                crate::waiting::start_touch(&harness);
            }
            harness.state_mut().set_appearance(Appearance {
                density,
                ..Appearance::default()
            });
            harness.run_steps(4);
            check_header(&harness, language, density)?;
        }
    }
    Ok(())
}

fn check_header(
    harness: &Harness<'_, Model>,
    language: Language,
    density: ControlDensity,
) -> TestResult {
    use p4kx_gui::theme::desktop::{BRAND_GAP, BRAND_MARK};

    let regions = ui::regions(&harness.ctx);
    let tabs = regions.tabs.ok_or("navigation")?;
    assert!(
        regions.header.ok_or("header")?.contains_rect(tabs) && regions.header_build,
        "{language:?} {density:?} navigation outside header: {tabs:?}"
    );
    check_icons(harness, language)?;
    let name = harness.get_by_role_and_label(Role::Label, "P4KX").rect();
    let textures = harness.ctx.tex_manager();
    let manager = textures.read();
    let mark = harness
        .output()
        .shapes
        .iter()
        .find(|clip| {
            manager
                .meta(clip.shape.texture_id())
                .is_some_and(|meta| meta.name == "logo-mark")
        })
        .ok_or("missing product mark")?
        .shape
        .visual_bounding_rect();
    assert!(
        (mark.width() - BRAND_MARK).abs() < 0.5,
        "{density:?} mark {mark:?}"
    );
    let gap = name.left() - mark.right();
    assert!(
        (gap - BRAND_GAP).abs() < 0.5,
        "{density:?} gap {gap} between {mark:?} and {name:?}"
    );

    Ok(())
}
