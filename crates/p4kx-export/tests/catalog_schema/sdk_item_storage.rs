// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::CatalogError;
use p4kx_export::catalog_queries::CatalogRecordSelection;
use p4kx_export::catalog_queries::equipment::{
    ItemDefinitionSelection, ItemStorageRow, StorageComponent, visit_item_storage,
    visit_item_storage_from,
};
use p4kx_extraction::{CancelToken, DataForgeEntry};

use super::{DataForgeStorage, TestResult, entities, open};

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

fn inspect_storage(
    row: &ItemStorageRow<'_, '_, '_, '_>,
    kinds: &mut Vec<&'static str>,
) -> TestResult {
    for component in row.item.components.value().into_iter().flatten() {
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
    if !row.containers.is_empty() {
        let [Some(linked), None] = row.containers.as_slice() else {
            return Err("expected a resolved storage component and a dangling one".into());
        };
        let space = linked.storage_space();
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
