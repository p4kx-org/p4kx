// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;
use std::time::UNIX_EPOCH;

use p4kx_extraction::{Archive, DataForgeEntry, ProvenanceMode, SourceUses, SourceValue};
use serde_json::Value;

use super::tests::open_fixture;
use super::{CatalogLanguageSelection, CatalogQuerySession};
use crate::catalog_queries::CatalogRecordSelection;
use crate::contract_loadout::LoadoutPort;
use crate::{CatalogOptions, CatalogPublicationMode, build_catalog_from};

#[test]
fn one_decoded_input_supports_sdk_markers_and_exact_full_catalog_proof()
-> Result<(), Box<dyn Error>> {
    let folder = tempfile::tempdir()?;
    let fixture = open_fixture(folder.path())?;
    let archive = Archive::open_with_key(fixture.path(), Some(p4kx_testkit::test_key()))?;
    let entry = DataForgeEntry::read(&archive)?;
    let languages = CatalogLanguageSelection::Selected(&[]);
    let markers = CatalogQuerySession::from_entry(&archive, &entry, languages, None)?;
    let mut options = CatalogOptions::new(UNIX_EPOCH);
    options.publication_mode = CatalogPublicationMode::DiagnosticPartial;
    let full = build_catalog_from(&archive, &entry, options.with_full_provenance())?;
    let (json, summary) = full.into_parts();
    let mut original: Value = serde_json::from_slice(&json)?;
    let selection = CatalogRecordSelection::RecordIndex(0);
    let marker_row = markers
        .parsed(None)?
        .read_blueprint_categories(selection, None)?;
    assert_eq!(
        markers.provenance_mode(),
        ProvenanceMode::MarkersOnly,
        "SDK query profile"
    );
    assert_eq!(
        marker_row.build.as_ref(),
        archive.build(),
        "exact Build identity"
    );
    let no_unreadable_records: [u32; 0] = [];
    assert_eq!(
        marker_row.coverage.unreadable_headers,
        no_unreadable_records
    );
    assert_eq!(marker_row.coverage.unreadable_bodies, no_unreadable_records);
    assert_eq!(marker_row.source_inventory.source_count(), 0);
    assert_eq!(marker_row.source_inventory.use_count(), 0);
    let source = original
        .pointer_mut("/definitions/blueprintCategories/rows")
        .ok_or("canonical category table")?;
    let [marker] = marker_row.rows.as_slice() else {
        return Err("one selected physical category".into());
    };
    assert_eq!(
        marker.source.guid.origin().contains_encrypted_source(),
        Some(false),
        "plain original data"
    );
    let original_refs = source
        .pointer("/0/guid/sourceUsesRefs")
        .and_then(Value::as_array)
        .ok_or("Full Catalog GUID references")?;
    assert!(
        !original_refs.is_empty()
            && original_refs.iter().all(|id| summary
                .source_inventory()
                .iter_uses()
                .any(|used| id.as_str() == Some(used.id().as_str()))),
        "the full row's references resolve in the producer inventory"
    );
    crate::marker_projection::project_full_value(source)?;
    let markers: Value = serde_json::from_slice(&serde_json::to_vec(&marker_row.rows)?)?;
    assert_eq!(*source, markers, "complete category marker row");
    Ok(())
}

#[test]
fn unobserved_loadout_fields_keep_the_mode_of_the_port() -> Result<(), Box<dyn Error>> {
    let fields = [
        "minSize",
        "maxSize",
        "flags",
        "portTags",
        "requiredTags",
        "displayNameKey",
    ];
    for mode in [ProvenanceMode::MarkersOnly, ProvenanceMode::Full] {
        let uses = SourceUses::with_provenance_mode(mode);
        let name = uses.value(SourceValue::Present("test_port".to_owned()), &[], false);
        let port = serde_json::to_value(LoadoutPort::named(name))?;
        for field in fields {
            let cell = port.get(field).ok_or("an unobserved port field")?;
            assert_eq!(cell["state"], "absent", "{field}");
            assert!(cell["containsEncryptedSource"].is_null(), "{field}");
            assert_eq!(
                cell.get("sourceUsesRefs").is_some(),
                mode == ProvenanceMode::Full,
                "{field} must retain the port's provenance mode"
            );
        }
    }
    Ok(())
}
