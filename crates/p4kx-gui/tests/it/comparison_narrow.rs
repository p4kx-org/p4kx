// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use super::{State, TestResult, compared, pair};
use crate::waiting::RunQuiet;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use p4kx_gui::{Language, ui};
use p4kx_settings::{Accent, Appearance};

#[test]
fn the_smallest_comparison_reaches_a_change_and_returns_after_expanding_directories() -> TestResult
{
    let pair = pair()?;
    for language in [Language::German, Language::BritishEnglish] {
        for accent in [Accent::default(), Accent::Krt] {
            let mut harness = compared(&pair, language)?;
            harness.state_mut().0.set_appearance(Appearance {
                accent,
                ..Appearance::default()
            });
            harness.set_size(egui::vec2(640.0, 400.0));
            harness.run_quiet();
            round_trip(&mut harness, language)?;
        }
    }
    Ok(())
}

fn round_trip(harness: &mut Harness<'_, State>, language: Language) -> TestResult {
    use egui_kittest::kittest::NodeT;

    let (directories, change, back, details) = match language {
        Language::German => (
            "Nach Verzeichnis (2)",
            "Geändert: Data\\Libs\\crc.xml",
            "Zurück zur Liste",
            "Details anzeigen",
        ),
        Language::BritishEnglish => (
            "By directory (2)",
            "Changed: Data\\Libs\\crc.xml",
            "Back to list",
            "Show details",
        ),
    };
    assert!(
        harness.get_by_label(details).accesskit_node().is_disabled(),
        "no empty details"
    );
    activate(harness, directories)?;
    let path = if language == Language::German {
        "Pfad"
    } else {
        "Path"
    };
    harness.get_by_label(path).scroll_to_me();
    harness.run_quiet();
    activate(harness, change)?;
    let selection = |state: &State| state.0.comparison().view()?.selected();
    let selected = selection(harness.state()).ok_or("no selected change")?;
    let work = ui::regions(&harness.ctx).work.ok_or("no work area")?;
    assert!(
        work.contains_rect(harness.get_by_label(back).rect()),
        "return action in work area"
    );
    harness.get_by_label(back).click();
    harness.run_quiet();
    assert_eq!(
        selection(harness.state()),
        Some(selected),
        "selected change retained"
    );
    assert!(
        !harness.get_by_label(details).accesskit_node().is_disabled(),
        "details can be reopened"
    );
    Ok(())
}

fn activate(harness: &mut Harness<'_, State>, label: &str) -> TestResult {
    let target = harness
        .query_by_label(label)
        .ok_or_else(|| format!("missing {label}"))?;
    if !ui::regions(&harness.ctx)
        .work
        .ok_or("no viewport")?
        .contains_rect(target.rect())
    {
        target.scroll_to_me();
    }
    harness.run_quiet();
    let work = ui::regions(&harness.ctx).work.ok_or("no viewport")?;
    let target = harness.get_by_label(label);
    assert!(
        work.contains(target.rect().center()),
        "{label} {:?} outside {work:?}",
        target.rect()
    );
    target.click();
    harness.run_quiet();
    Ok(())
}
