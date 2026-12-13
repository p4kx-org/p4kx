// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::Archive;
use p4kx_testkit::{ArchiveBuilder, TestEntry, test_key};
use serde_json::json;

use super::super::record_targets::RecordTargets;
use super::super::selected_texts::SelectedTexts;
use super::super::starmap_objects;
use crate::catalog_queries::{CatalogLanguageSelection, CatalogQuerySession};

#[path = "../../tests/it/location_inventories/database.rs"]
mod fixture;

#[test]
fn repeated_slots_keep_flags_and_redirects_use_physical_objects()
-> Result<(), Box<dyn std::error::Error>> {
    let scratch = tempfile::tempdir()?;
    let path = scratch.path().join("Data.p4k");
    let database = fixture::database(&[20, 10, 20], &[(20, 10)]);
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database.build()).encrypted())
        .write_to(&path)?;
    let archive = Archive::open_with_key(path, Some(test_key()))?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let empty = RecordTargets::default();
    let objects = starmap_objects::collect(
        &parsed,
        &starmap_objects::Dependencies {
            types: &empty,
            amenities: &empty,
        },
        scratch.path(),
        None,
        &mut SelectedTexts::default(),
    )?;
    let table = super::collect(&parsed, &objects.targets, scratch.path(), None)?;
    let output = serde_json::to_value(table)?;
    let row = output.pointer("/rows/0").ok_or("inventory owner")?;
    let slots = row
        .pointer("/locations/value")
        .and_then(serde_json::Value::as_array)
        .ok_or("registration slots")?;
    assert_eq!(slots.len(), 3);
    verify_registrations(slots);
    let [first, second, repeated] = slots.as_slice() else {
        return Err("three registrations".into());
    };
    let redirect = row
        .pointer("/locationRedirects/value/0/value")
        .ok_or("redirect")?;
    assert_eq!(
        first.pointer("/value/location"),
        repeated.pointer("/value/location")
    );
    assert_eq!(redirect.get("location"), first.pointer("/value/location"));
    assert_eq!(
        redirect.get("inventoryLocation"),
        second.pointer("/value/location")
    );
    assert_ne!(redirect.get("location"), redirect.get("inventoryLocation"));
    assert!(matches!(
        super::collect(&parsed, &empty, scratch.path(), None),
        Err(super::ReducedError::UnresolvedRecordLink { .. })
    ));
    Ok(())
}

fn verify_registrations(slots: &[serde_json::Value]) {
    for (index, slot) in slots.iter().enumerate() {
        assert_eq!(
            slot.pointer("/value/visibleToPlayer/value"),
            Some(&json!(index == 0))
        );
        assert_eq!(
            slot.pointer("/value/lawful/value"),
            Some(&json!(index != 0))
        );
        assert_eq!(
            slot.pointer("/value/impoundLocation/value"),
            Some(&json!(index == 1))
        );
        assert_eq!(
            slot.pointer("/value/location/value/guid/containsEncryptedSource"),
            Some(&json!(true))
        );
    }
}
