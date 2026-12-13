// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::fs;
use std::io::Read as _;
use std::path::Path;

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use p4kx_extraction::Archive;
use p4kx_gui::{Language, Model, PreviewTab, Unavailable, ViewerSupport, WorkTab};
use p4kx_testkit::{
    INTERIOR_ROOT, TestEntry, check_glb, layered_entries, lit_interior_entries, test_key,
};
use serde_json::Value;

use crate::entity_picking;
use crate::interior_export::{export, select_socpak, summary};
use crate::interior_socpak_export::read_glb_origin;
use crate::viewing::{self, Site, TestResult};

#[path = "assembly_glb_container_origins.rs"]
mod container_origins;

const ENTITY_GEOMETRY: &str = r"Data\Objects\Test\layered_ship.cgfm";
const INTERIOR_GEOMETRY: &str = r"Data\Objects\Test\cube.cgfm";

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
    let rows = assert_origin(&harness, &bytes, encrypted)?;
    check_primitives(
        &bytes,
        &rows,
        &folder.path().join("Data.p4k"),
        (ENTITY_GEOMETRY, encrypted),
        &[(1, "hull"), (2, "decal"), (3, "canopy"), (4, "mystery")],
    )?;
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
    let rows = assert_origin(&harness, &bytes, encrypted)?;
    check_primitives(
        &bytes,
        &rows,
        &folder.path().join("Data.p4k"),
        (INTERIOR_GEOMETRY, false),
        &[(1, "caps"), (2, "sides")],
    )?;
    check_fallbacks(&bytes, &rows)?;
    Ok(bytes)
}

struct GeometryProof<'a> {
    rows: &'a [Value],
    source: &'a str,
    bytes: Vec<u8>,
    encrypted: bool,
}

fn check_primitives(
    glb: &[u8],
    rows: &[Value],
    archive_path: &Path,
    (source, encrypted): (&str, bool),
    slots: &[(u16, &str)],
) -> TestResult {
    let archive = Archive::open_with_key(archive_path, Some(test_key()))?;
    let entry = archive
        .entries()
        .iter()
        .find(|entry| entry.path() == source)
        .ok_or("physical fixture geometry")?;
    let mut bytes = Vec::new();
    archive
        .open_entry_verified(entry)?
        .read_to_end(&mut bytes)?;
    let proof = GeometryProof {
        rows,
        source,
        bytes,
        encrypted,
    };
    let written = check_glb(glb)?;
    let mut matched = 0;
    for mesh in written.document.meshes() {
        for primitive in mesh.primitives() {
            let name = primitive.material().name();
            let Some(&(slot, _)) = slots.iter().find(|(_, label)| name == Some(*label)) else {
                continue;
            };
            let index = primitive
                .indices()
                .ok_or("the selected GLB primitive indices")?;
            let path = format!("/accessors/{}/count", index.index());
            assert_eq!(
                usize::try_from(u32::from_le_bytes(proof.word(
                    &path,
                    "indexCount",
                    "payload",
                    true
                )?))?,
                index.count(),
                "the emitted count follows its original IVO word",
            );
            let path = format!(
                "/meshes/{}/primitives/{}/material",
                mesh.index(),
                primitive.index()
            );
            assert_eq!(
                u16::from_le_bytes(proof.word(&path, "materialId", "selector", false)?),
                slot,
                "the emitted material uses the actually placed library slot",
            );
            matched += 1;
        }
    }
    assert!(
        matched >= 2,
        "multiple placed material slots must be covered"
    );
    Ok(())
}

impl GeometryProof<'_> {
    fn word<const N: usize>(
        &self,
        output: &str,
        label: &str,
        role: &str,
        complete: bool,
    ) -> Result<[u8; N], Box<dyn std::error::Error>> {
        let field = field_at(self.rows, output)?;
        let marker = if self.encrypted {
            Some(true)
        } else {
            complete.then_some(false)
        };
        assert_eq!(
            field["containsEncryptedSource"],
            Value::from(marker),
            "encryption belongs to the selected geometry at {output}"
        );
        assert_eq!(
            field["sourceSetComplete"], complete,
            "a material selector alone is partial at {output}"
        );
        let references = field["sourceUsesRefs"]
            .as_array()
            .ok_or("field source references")?;
        let [id] = references.as_slice() else {
            return Err("expected one original word".into());
        };
        let used = inventory_row(self.rows, "sourceUse", id)?;
        assert_eq!(used["role"], role, "the use of the original {label}");
        assert_eq!(
            used.pointer("/location/field").and_then(Value::as_str),
            Some(label),
            "the original field name"
        );
        let source_id = used.get("source").ok_or("physical source ID")?;
        let source = inventory_row(self.rows, "source", source_id)?;
        assert_eq!(
            source.pointer("/path/value").and_then(Value::as_str),
            Some(self.source),
            "the receipt chose the exact original geometry Entry"
        );
        let coordinate = |path| -> Result<usize, Box<dyn std::error::Error>> {
            Ok(used
                .pointer(path)
                .and_then(Value::as_str)
                .ok_or("word coordinate")?
                .parse()?)
        };
        let start = coordinate("/location/indices/0")?;
        let end = coordinate("/location/indices/1")?;
        Ok(self
            .bytes
            .get(start..end)
            .ok_or("word is inside the original Entry")?
            .try_into()?)
    }
}

fn check_fallbacks(bytes: &[u8], rows: &[Value]) -> TestResult {
    let written = check_glb(bytes)?;
    let mut found = false;
    for mesh in written.document.meshes() {
        for primitive in mesh.primitives() {
            if primitive.material().name() != Some("default") {
                continue;
            }
            let pointer = format!(
                "/meshes/{}/primitives/{}/material",
                mesh.index(),
                primitive.index()
            );
            let field = field_at(rows, &pointer)?;
            assert!(
                field["containsEncryptedSource"].is_null()
                    && field["sourceSetComplete"] == false
                    && field["sourceUsesRefs"]
                        .as_array()
                        .is_some_and(Vec::is_empty),
                "fallback material indices cannot claim the IVO material ID as selected: {pointer}"
            );
            found = true;
        }
    }
    assert!(found, "the Interior fixture also emits a fallback material");
    Ok(())
}

fn field_at<'a>(rows: &'a [Value], pointer: &str) -> Result<&'a Value, Box<dyn std::error::Error>> {
    rows.iter()
        .find(|row| row.pointer("/address/path").and_then(Value::as_str) == Some(pointer))
        .ok_or_else(|| format!("no receipt for emitted {pointer}").into())
}

fn inventory_row<'a>(
    rows: &'a [Value],
    key: &str,
    id: &Value,
) -> Result<&'a Value, Box<dyn std::error::Error>> {
    rows.iter()
        .filter_map(|row| row.get(key))
        .find(|row| row.get("id") == Some(id))
        .ok_or_else(|| format!("no companion {key} {id}").into())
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

fn assert_origin(
    harness: &Harness<'_, Model>,
    bytes: &[u8],
    encrypted: bool,
) -> Result<Vec<Value>, Box<dyn std::error::Error>> {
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
    Ok(rows)
}
