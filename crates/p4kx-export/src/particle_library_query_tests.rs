// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::UNIX_EPOCH;

use p4kx_extraction::{Archive, CancelToken};
use serde_json::Value;

use super::{BROKEN, NEW, OLD, TestResult, synthetic_archive};
use crate::catalog_queries::particle_libraries::{
    ParticleLibrarySelection, read_particle_libraries,
};
use crate::catalog_table::DatasetAvailability;
use crate::{CatalogError, CatalogOptions, CatalogPublicationMode, build_catalog};

#[test]
fn selected_particle_markers_match_the_full_catalog_values() -> TestResult {
    let (_folder, archive) = synthetic_archive(true)?;
    let new_index = entry_index(&archive, NEW)?;
    let selected = read_particle_libraries(
        &archive,
        ParticleLibrarySelection::EntryIndex(new_index),
        None,
    )?;
    let [row] = selected.rows.as_slice() else {
        return Err("one selected physical library".into());
    };
    assert_eq!(row.identity().entry_index(), new_index);
    assert!(selected.is_selection_complete());
    assert_eq!(selected.entries.selected, 1, "siblings are not read");
    assert_eq!(selected.entries.projected, 1, "the selected Entry projects");
    assert_eq!(
        selected.source_inventory.iter_sources().len(),
        0,
        "the SDK retains no physical source registry"
    );
    assert_eq!(
        selected.source_inventory.iter_uses().len(),
        0,
        "the SDK retains no source uses"
    );

    let mut options = CatalogOptions::new(UNIX_EPOCH);
    options.publication_mode = CatalogPublicationMode::DiagnosticPartial;
    let built = build_catalog(&archive, options.with_full_provenance())?;
    let catalog: Value = serde_json::from_slice(built.json())?;
    let projected = catalog
        .pointer("/definitions/particleLibraries/rows")
        .and_then(Value::as_array)
        .and_then(|rows| {
            rows.iter()
                .find(|row| row["identity"]["entryIndex"] == new_index)
        })
        .ok_or("selected physical row in the canonical Catalog")?;
    let root_name = projected
        .pointer("/nodes/0/name")
        .ok_or("first original XML element name")?;
    let references = root_name["sourceUsesRefs"]
        .as_array()
        .ok_or("Full name evidence")?;
    let uses = catalog["provenance"]["uses"]
        .as_array()
        .ok_or("Full inventory")?;
    assert_eq!(
        root_name["containsEncryptedSource"], true,
        "the selected XML is encrypted"
    );
    assert!(
        !references.is_empty()
            && references
                .iter()
                .all(|id| uses.iter().any(|source_use| &source_use["id"] == id)),
        "the Full catalog retains the original uses for the element name"
    );
    let mut expected = projected.clone();
    keep_encryption_markers(&mut expected);
    assert_eq!(
        serde_json::to_value(row)?,
        expected,
        "all selected values and immediate markers agree with the Full catalog"
    );
    Ok(())
}

#[test]
fn particle_query_distinguishes_failed_selection_absence_and_cancellation() -> TestResult {
    let (_folder, archive) = synthetic_archive(false)?;
    let old = ParticleLibrarySelection::EntryIndex(entry_index(&archive, OLD)?);
    let all = read_particle_libraries(&archive, ParticleLibrarySelection::All, None)?;
    let selected = read_particle_libraries(&archive, old, None)?;
    assert_eq!(
        all.entries.failed_required_reads, 1,
        "encrypted sibling requires a key"
    );
    assert_eq!(
        all.entries.failed_projections, 1,
        "malformed sibling is diagnosed"
    );
    assert!(!all.is_selection_complete());
    assert!(
        selected.is_selection_complete(),
        "the exact query avoids both siblings"
    );
    assert_eq!(selected.entries.selected, 1);
    let [row] = selected.rows.as_slice() else {
        return Err("selected clear library".into());
    };
    let root = row.nodes().first().ok_or("root element")?;
    assert_eq!(
        root.name().origin().contains_encrypted_source(),
        Some(false)
    );

    let broken = ParticleLibrarySelection::EntryIndex(entry_index(&archive, BROKEN)?);
    let failed = read_particle_libraries(&archive, broken, None)?;
    assert!(matches!(
        failed.availability,
        DatasetAvailability::Unavailable
    ));
    assert_eq!(failed.entries.failed_projections, 1);
    assert!(!failed.is_selection_complete());

    let missing = ParticleLibrarySelection::EntryIndex(u32::MAX);
    let absent = read_particle_libraries(&archive, missing, None)?;
    assert!(matches!(absent.availability, DatasetAvailability::Absent));
    assert_eq!(absent.entries.selected, 0);
    assert!(absent.is_selection_complete());

    let cancel = CancelToken::default();
    cancel.cancel();
    assert!(matches!(
        read_particle_libraries(&archive, old, Some(&cancel)),
        Err(CatalogError::Cancelled)
    ));
    Ok(())
}

fn entry_index(archive: &Archive, path: &str) -> TestResult<u32> {
    let index = archive
        .entries()
        .iter()
        .position(|entry| entry.path().eq_ignore_ascii_case(path))
        .ok_or("the fixture contains the selected Entry")?;
    Ok(u32::try_from(index)?)
}

fn keep_encryption_markers(value: &mut Value) {
    match value {
        Value::Object(fields) => {
            if fields.contains_key("containsEncryptedSource") {
                fields.remove("sourceUsesRefs");
                fields.remove("sourceSetComplete");
            }
            for child in fields.values_mut() {
                keep_encryption_markers(child);
            }
        }
        Value::Array(values) => {
            for child in values {
                keep_encryption_markers(child);
            }
        }
        _ => {}
    }
}
