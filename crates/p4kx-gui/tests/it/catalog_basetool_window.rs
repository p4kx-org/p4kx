// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! The Basetool catalog entry of the Export menu and its windows driven headless through
//! `egui_kittest`.

use crate::catalog_window::{harness, pick, wait_for_the_end};
use crate::cataloging::{TestResult, files_in, makers, opened, unreadable};
use crate::waiting::{RunQuiet, wait_for};

use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use p4kx_gui::ui::Dialog;
use p4kx_gui::{BASETOOL_CATALOG_FILE, CatalogExportStage, CatalogExportStatus};

#[test]
fn the_export_menu_asks_for_the_basetool_catalog_file() -> TestResult {
    let (_dir, model, _) = opened(&makers())?;
    let mut harness = harness(model);

    pick(&mut harness, "Export", "Basetool catalog…");

    assert_eq!(
        harness.state().dialog,
        Some(Dialog::BasetoolCatalogFile),
        "its own save dialog"
    );
    Ok(())
}

#[test]
fn the_summary_reports_the_format_its_version_the_sizes_and_the_file() -> TestResult {
    let (_dir, mut model, out) = opened(&makers())?;
    let file = out.join(BASETOOL_CATALOG_FILE);
    model.start_basetool_catalog(file.clone(), || {});
    let mut harness = harness(model);

    wait_for_the_end(&mut harness)?;

    harness.get_by_label("Basetool catalog created");
    harness.get_by_label("Format: p4kx-basetool-catalog version 1");
    harness.get_by_label_contains(" compressed, ");
    harness.get_by_label(&format!("File: {}", file.display()));
    Ok(())
}

#[test]
fn a_refusal_names_the_failed_check_without_a_success_window() -> TestResult {
    let (_dir, mut model, out) = opened(&unreadable())?;
    model.start_basetool_catalog(out.join(BASETOOL_CATALOG_FILE), || {});
    let mut harness = harness(model);

    wait_for_the_end(&mut harness)?;

    harness.get_by_label("Basetool catalog refused");
    harness.get_by_label_contains("incomplete at definitions.blueprints");
    harness.get_by_label_contains("An existing file is unchanged.");
    assert!(
        harness.query_by_label("Basetool catalog created").is_none(),
        "the refusal cannot look like a written catalog"
    );
    assert!(files_in(&out)?.is_empty(), "nothing was written");
    Ok(())
}

#[test]
fn the_progress_window_names_the_basetool_catalog_and_its_cancel() -> TestResult {
    let (_dir, mut model, out) = opened(&makers())?;
    let hold = model.hold_catalog();
    model.start_basetool_catalog(out.join(BASETOOL_CATALOG_FILE), || {});
    let mut harness = harness(model);
    wait_for(&mut harness, "the Basetool catalog to build", |harness| {
        harness.state().model.catalog().is_some_and(|run| {
            matches!(
                run.status(),
                CatalogExportStatus::Running(progress)
                    if progress.stage == CatalogExportStage::Building
            )
        })
    })?;

    harness.get_by_role_and_label(Role::Window, "Creating the Basetool catalog");
    let status = harness.get_by_role_and_label(Role::Status, "Creating the Basetool catalog");
    assert_eq!(
        status.accesskit_node().data().value(),
        Some("Building the Basetool catalog…")
    );
    harness
        .get_by_role_and_label(Role::Button, "Cancel")
        .click();
    wait_for(
        &mut harness,
        "the Basetool catalog to be cancelled",
        |harness| {
            harness
                .state()
                .model
                .catalog()
                .is_some_and(|run| matches!(run.status(), CatalogExportStatus::Cancelled))
        },
    )?;
    harness.run_quiet();
    drop(hold);

    harness.get_by_label("Basetool catalog cancelled");
    harness.get_by_label_contains("an existing file is unchanged.");
    assert!(files_in(&out)?.is_empty(), "no file");
    Ok(())
}
