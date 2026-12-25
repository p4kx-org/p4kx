// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeSet;

use p4kx_extraction::EvidenceMode;
use p4kx_testkit::{TestElement, TestEntry};

use super::{
    BARE, CONFLICT, FIRST, INVENTORY, SECOND, TestResult, UNOWNED, compare, declaration, registry,
};
use crate::catalog_queries::ArchiveValuesOnly;
use crate::catalog_queries::shops::{
    self, InventoryCandidate, ResolutionStatus, ShopResolutionSelection,
};
use crate::catalog_read::original::EntryCapture;
use crate::export_ledger::ExportLedger;
use crate::shop_containers::{Component, Containers};
use crate::shop_inventories::Inventories;
use crate::shop_inventory_path::DeclarationRead;
use crate::shop_prefabs::Prefabs;
use crate::{CatalogError, ExportAccountingError, StarmapTraversalBudget};

#[test]
fn archive_shop_visits_skip_optional_field_observations() -> TestResult {
    let entries = vec![
        registry(FIRST),
        declaration("offlineInventoryJSON", INVENTORY),
    ];
    compare(entries, |archive, _, _| {
        let budget = StarmapTraversalBudget::new();
        let before = EntryCapture::optional_observation_count();
        let values = ArchiveValuesOnly::new(archive).visit_shops::<CatalogError>(
            budget,
            None,
            |_| Ok(()),
        )?;
        assert_eq!(values.row_count, 1, "one admitted Shop");
        assert_eq!(
            EntryCapture::optional_observation_count(),
            before,
            "no field observations for Shop values"
        );
        let checked = shops::visit_shops::<CatalogError>(archive, budget, None, |_| Ok(()))?;
        assert_eq!(checked.row_count, values.row_count, "same Shop selection");
        assert!(
            EntryCapture::optional_observation_count() > before,
            "checked reads retain field observations"
        );
        Ok(())
    })
}

#[test]
fn resolution_retains_each_blank_attribute_and_bare_component() -> TestResult {
    for (entity, occurrences) in [(SECOND, 2), (BARE, 1)] {
        let entries = vec![
            registry(entity),
            declaration("offlineInventoryJSON", INVENTORY),
        ];
        compare(entries, |archive, _, _| {
            let key = format!("{UNOWNED},{entity}");
            let selection = ShopResolutionSelection::Key(&key);
            let values =
                ArchiveValuesOnly::new(archive).read_shop_inventory_resolutions(selection, None)?;
            let checked = shops::read_shop_inventory_resolutions(archive, selection, None)?;
            for (rows, mode) in [
                (values.rows, EvidenceMode::ValuesOnly),
                (checked.rows, EvidenceMode::Checked),
            ] {
                let [row] = rows.as_slice() else {
                    return Err(ExportAccountingError::ConflictingSourceDatum.into());
                };
                assert_eq!(
                    row.status().value(),
                    Some(&ResolutionStatus::NoDeclaredFile),
                    "no file"
                );
                let candidates = row
                    .candidates()
                    .value()
                    .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
                assert_eq!(
                    candidates.len(),
                    occurrences,
                    "component and authored attributes"
                );
                for candidate in candidates {
                    assert!(
                        matches!(candidate.value(), Some(InventoryCandidate::NoDeclaredFile)),
                        "no inferred file"
                    );
                    assert_eq!(
                        candidate.origin().evidence_mode(),
                        mode,
                        "request-local candidates"
                    );
                }
            }
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn selected_resolution_keeps_conflicting_targets_and_skips_unrelated_directory_receipts()
-> TestResult {
    let entries = vec![
        registry(CONFLICT),
        declaration("offlineInventoryJSON", INVENTORY),
        TestEntry::stored("Data/Scripts/ShopInventories/other.json", "{}"),
        TestEntry::stored("Data/Scripts/ShopInventories/unrelated.json", "{}"),
    ];
    compare(entries, |archive, values, _| {
        let key = format!("{UNOWNED},{CONFLICT}");
        let selection = ShopResolutionSelection::Key(&key);
        let result =
            ArchiveValuesOnly::new(archive).read_shop_inventory_resolutions(selection, None)?;
        let [row] = result.rows.as_slice() else {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        };
        assert_eq!(
            row.status().value(),
            Some(&ResolutionStatus::Ambiguous),
            "conflicting paths"
        );
        assert_eq!(
            row.physical_targets().value().map(Vec::len),
            Some(2),
            "both candidates"
        );
        assert_eq!(
            result.inventory_payloads,
            Some(0),
            "ambiguous bodies stay unopened"
        );
        let targets = BTreeSet::from(["fixture", "other"]);
        let (directory, _) = Inventories::prepare_resolution(
            archive,
            &BTreeSet::new(),
            Some(&targets),
            values,
            &mut ExportLedger::default(),
            None,
        )?;
        assert_eq!(directory.count(), targets.len(), "only selected stems");
        assert!(
            directory.files("unrelated").is_empty(),
            "no unrelated identity retained"
        );
        Ok(())
    })
}

#[test]
fn projected_soc_and_prefab_paths_omit_selector_recipes() -> TestResult {
    let component =
        TestElement::new("EntityComponentShop").attribute("offlineInventoryJSON", INVENTORY);
    let object = TestElement::new("Object")
        .attribute("Type", "Entity")
        .attribute("Id", "{9730AC77-4077-4DCE-B700-273B6B917450}")
        .child(TestElement::new("PropertiesDataCore").child(component));
    let entries = vec![
        declaration("offlineInventoryJSON", INVENTORY),
        TestEntry::stored("Data/Prefabs/Shops/fixture.xml", object.to_xml()),
    ];
    compare(entries, |archive, values, _| {
        let read = DeclarationRead::Candidates(values);
        let containers = Containers::read(archive, None, read)?;
        let prefabs = Prefabs::read(archive, None, read)?;
        let (parts, _) = containers
            .inventory_observations(FIRST)
            .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
        let [Component::File(soc)] = parts else {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        };
        let prefab = prefabs
            .by_entity
            .values()
            .flatten()
            .next()
            .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
        for stem in [soc, prefab] {
            let [path] = stem.declarations() else {
                return Err(ExportAccountingError::ConflictingSourceDatum.into());
            };
            assert_eq!(path.original.as_str(), INVENTORY, "original spelling");
            for field in [&path.original, &path.stem] {
                assert!(field.selector_inputs()?.0.is_empty(), "no optional recipe");
            }
        }
        Ok(())
    })
}
