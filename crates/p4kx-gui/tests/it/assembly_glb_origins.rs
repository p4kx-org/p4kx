// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::fs;

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use p4kx_gui::{Language, Model, PreviewTab, Unavailable, ViewerSupport, WorkTab};
use p4kx_testkit::{INTERIOR_ROOT, TestEntry, layered_entries, lit_interior_entries};
use serde_json::Value;

use crate::entity_picking;
use crate::interior_export::{export, select_socpak, summary};
use crate::interior_socpak_export::read_glb_origin;
use crate::viewing::{self, Site, TestResult};

const ENTITY_GEOMETRY: &str = r"Data\Objects\Test\layered_ship.cgfm";

#[test]
fn the_entity_glb_summary_marks_its_emitted_geometry() -> TestResult {
    assert_eq!(
        entity_glb(false)?,
        entity_glb(true)?,
        "storage encryption does not change the exported GLB"
    );
    Ok(())
}

fn entity_glb(encrypted: bool) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let (folder, mut harness) = viewing::opened_at(
        Language::BritishEnglish,
        ViewerSupport::Unavailable(Unavailable::NoDevice),
        site(layered_entries(), ENTITY_GEOMETRY, encrypted),
        |builder| builder,
    )?;
    harness.state_mut().set_work_tab(WorkTab::Entities);
    viewing::wait_until(&mut harness, entity_picking::listed)?;
    entity_picking::select(&mut harness, "TEST_Layered")?;
    harness.state_mut().begin_assembly_export();

    let file = folder.path().join("entity.glb");
    export(&mut harness, &file)?;
    let bytes = fs::read(file)?;
    assert_origin(&harness, &bytes, encrypted)?;
    Ok(bytes)
}

#[test]
fn the_interior_glb_summary_marks_its_opened_container() -> TestResult {
    assert_eq!(
        interior_glb(false)?,
        interior_glb(true)?,
        "storage encryption does not change the exported GLB"
    );
    Ok(())
}

fn interior_glb(encrypted: bool) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let (folder, mut harness) = viewing::opened_at(
        Language::German,
        ViewerSupport::Unavailable(Unavailable::NoDevice),
        site(lit_interior_entries(), INTERIOR_ROOT, encrypted),
        |builder| builder,
    )?;
    harness.state_mut().set_work_tab(WorkTab::Archive);
    harness.state_mut().set_preview_tab(PreviewTab::Hex);
    select_socpak(&mut harness, INTERIOR_ROOT)?;
    harness.state_mut().begin_interior_export();

    let file = folder.path().join("interior.glb");
    export(&mut harness, &file)?;
    let bytes = fs::read(file)?;
    assert_origin(&harness, &bytes, encrypted)?;
    Ok(bytes)
}

fn site(entries: Vec<TestEntry>, source: &str, encrypted: bool) -> Site {
    let mut found = false;
    let mut entries: Vec<_> = entries
        .into_iter()
        .map(|entry| {
            if entry.path() != source {
                return entry;
            }
            found = true;
            if encrypted { entry.encrypted() } else { entry }
        })
        .collect();
    assert!(found, "the selected source is present in the fixture");
    entries.push(TestEntry::zstd("Data/unused.txt", "unused input").encrypted());
    Site {
        entries,
        installation: false,
        key: true,
    }
}

fn assert_origin(harness: &Harness<'_, Model>, bytes: &[u8], encrypted: bool) -> TestResult {
    let summary = summary(harness)?;
    let expected = encrypted.then_some(true);
    assert_eq!(
        summary.glb_contains_encrypted_source(),
        expected,
        "only the admitted GLB input is evidence"
    );
    let rows = read_glb_origin(&summary, bytes)?;
    let artifact = rows
        .iter()
        .find(|row| row.pointer("/address/type").and_then(Value::as_str) == Some("opaquePayload"))
        .ok_or("published GLB payload origin")?;
    let marker = artifact
        .get("containsEncryptedSource")
        .ok_or("immediate GLB encryption field")?;
    assert_eq!(
        marker,
        &Value::from(expected),
        "summary agrees with the receipt"
    );
    assert_eq!(
        artifact.get("sourceSetComplete"),
        Some(&Value::Bool(false)),
        "partial GLB coverage"
    );
    let (label, marker) = match (
        harness.state().texts().language() == Language::German,
        encrypted,
    ) {
        (true, true) => ("GLB-Quelldaten", "Enthält verschlüsselte Quelldaten"),
        (true, false) => ("GLB-Quelldaten", "Verschlüsselung der Quelle unbekannt"),
        (false, true) => ("GLB source data", "Includes encrypted source data"),
        (false, false) => ("GLB source data", "Source encryption unknown"),
    };
    assert!(harness.query_by_label(label).is_some(), "GLB marker scope");
    assert!(harness.query_by_label(marker).is_some(), "GLB marker state");
    Ok(())
}
