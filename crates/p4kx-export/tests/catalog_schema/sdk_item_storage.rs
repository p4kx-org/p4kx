// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::CatalogError;
use p4kx_export::catalog_queries::equipment::{
    ItemDefinitionSelection, ItemStorageRow, StorageComponent, StorageOrientation, StorageSpace,
    visit_item_storage, visit_item_storage_from,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use p4kx_extraction::{CancelToken, DataForgeEntry, EvidenceMode};
use serde_json::Value;

use super::{DataForgeStorage, TestResult, entities, open};
use crate::sdk_marker_values;

#[test]
fn storage_values_keep_dangling_links_and_unassessed_measurements() -> TestResult {
    let (_dir, archive) = open(&entities::database(), DataForgeStorage::Encrypted)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let selection = ItemDefinitionSelection::Records(CatalogRecordSelection::All);
    let mut checked = Vec::new();
    let summary = parsed.visit_item_storage(selection, None, |row| -> TestResult {
        collect_storage(row, &mut checked, EvidenceMode::Checked)
    })?;
    let mut actual = Vec::new();
    let values = parsed
        .values_only()
        .visit_item_storage(selection, None, |row| -> TestResult {
            collect_storage(row, &mut actual, EvidenceMode::ValuesOnly)
        })?;
    assert_eq!(
        values.items.row_count,
        summary.items.row_count(),
        "physical Items"
    );
    assert_eq!(
        values.containers.unreadable_bodies, summary.containers.unreadable_bodies,
        "containers"
    );
    assert_eq!(
        values.tags.unreadable_headers, summary.tags.unreadable_headers,
        "Tag headers"
    );
    assert_eq!(
        actual.len(),
        5,
        "two rows, one footprint, one space and one comparison"
    );
    sdk_marker_values::check(&checked, &actual)
}

fn collect_storage(
    row: &ItemStorageRow<'_, '_, '_, '_>,
    rows: &mut Vec<Value>,
    mode: EvidenceMode,
) -> TestResult {
    rows.push(serde_json::to_value(row)?);
    let components = row.item.components.value().into_iter().flatten();
    for component in components {
        if let StorageComponent::Occupancy { attachment, .. } = component {
            let footprint = attachment.value().ok_or("occupied space")?.footprint();
            assert_eq!(
                footprint.volume_micro_scu.evidence_mode(),
                mode,
                "occupied volume"
            );
            rows.push(serde_json::to_value(footprint)?);
        }
    }
    if let Some(space) = linked_space(row)? {
        let result = space.check(&[], StorageOrientation::Fixed);
        assert_eq!(
            space.capacity_micro_scu.evidence_mode(),
            mode,
            "container capacity"
        );
        assert_eq!(result.dimensions.evidence_mode(), mode, "empty comparison");
        assert_eq!(
            result.arithmetic_field().evidence_mode(),
            mode,
            "derived result"
        );
        rows.push(serde_json::to_value(space)?);
        rows.push(serde_json::to_value(result)?);
    }
    Ok(())
}

#[test]
fn storage_links_keep_missing_components_and_physical_bounds() -> TestResult {
    let (_dir, archive) = open(&entities::database(), DataForgeStorage::Encrypted)?;
    let entry = DataForgeEntry::read(&archive)?;
    let mut kinds = Vec::new();
    let summary = visit_item_storage_from::<Box<dyn std::error::Error>>(
        &archive,
        &entry,
        ItemDefinitionSelection::Records(CatalogRecordSelection::All),
        None,
        |row| inspect_storage(row, &mut kinds),
    )?;
    kinds.sort_unstable();
    assert_eq!(
        kinds,
        ["occupancy", "storage"],
        "item selection preserves both owners"
    );
    assert_eq!(
        summary.items.row_count(),
        2,
        "vehicle is outside item selection"
    );
    let cancel = CancelToken::new();
    cancel.cancel();
    let result = visit_item_storage::<CatalogError>(
        &archive,
        ItemDefinitionSelection::RecordIndices(&[]),
        Some(&cancel),
        |_| Ok(()),
    );
    assert!(
        matches!(result, Err(CatalogError::Cancelled)),
        "cancellation propagates through shared indexes"
    );
    Ok(())
}

fn linked_space(row: &ItemStorageRow<'_, '_, '_, '_>) -> TestResult<Option<StorageSpace>> {
    match row.containers.as_slice() {
        [] => Ok(None),
        [Some(linked), None] => Ok(Some(linked.storage_space())),
        _ => Err("expected one resolved and one dangling storage component".into()),
    }
}

fn inspect_storage(
    row: &ItemStorageRow<'_, '_, '_, '_>,
    kinds: &mut Vec<&'static str>,
) -> TestResult {
    let components = row.item.components.value().into_iter().flatten();
    for component in components {
        if let StorageComponent::Occupancy { attachment, .. } = component {
            assert_eq!(
                attachment.origin().contains_encrypted_source(),
                Some(true),
                "the enclosing archive marker survives"
            );
            let Some(attachment) = attachment.value() else {
                return Err("expected a readable attachment".into());
            };
            let footprint = attachment.footprint();
            assert_eq!(
                footprint.volume_micro_scu.value(),
                Some(0.0),
                "authored zero volume"
            );
            assert_eq!(
                footprint.dimensions.value(),
                None,
                "non-finite dimensions stay unknown"
            );
            assert_eq!(
                footprint.volume_micro_scu.contains_encrypted_source(),
                Some(true),
                "the converted amount retains encrypted input"
            );
            assert_eq!(
                footprint.dimensions.contains_encrypted_source(),
                Some(true),
                "rejected non-finite coordinates still contributed"
            );
            kinds.push("occupancy");
        }
    }
    if let Some(space) = linked_space(row)? {
        assert_eq!(
            space.capacity_micro_scu.value(),
            None,
            "open grid has no closed capacity"
        );
        assert_eq!(
            space.capacity_micro_scu.contains_encrypted_source(),
            Some(true),
            "the open policy explains the absent capacity"
        );
        assert_eq!(
            space.no_declared_exclusions.contains_encrypted_source(),
            Some(true),
            "the open policy rules out a closed exclusion check"
        );
        kinds.push("storage");
    }
    Ok(())
}
