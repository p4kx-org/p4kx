// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use serde_json::{Value, json};

use super::{Check, TestResult, compare, marker_rows, record, with_input};
use crate::real_archive_catalog_table_parity::require_marker_inventory;

#[test]
fn linked_inventory_oracle_rejects_substituted_identity_and_reordered_subtypes() -> TestResult {
    with_input(|archive, entry| {
        let forge = entry.open()?;
        let tree = record(&forge, "InventoryContainer.fixture_open")?.tree()?;
        CatalogQuerySession::from_entry(
            archive,
            entry,
            CatalogLanguageSelection::Selected(&[]),
            None,
        )?
        .with_inventory_containers(
            CatalogRecordSelection::RecordIndex(tree.record_index()),
            None,
            |snapshot| -> TestResult {
                let check = Check::new(Some(false));
                let rows = marker_rows(&snapshot)?;
                compare::definition(&tree, &rows, check)?;
                let mut changed = rows.clone();
                let first = changed.first_mut().ok_or("fixture container row")?;
                *first.pointer_mut("/guid/value").ok_or("definition GUID")? = json!(
                    record(&forge, "InventoryContainer.fixture_centi")?
                        .guid()
                        .to_string()
                );
                assert!(
                    compare::definition(&tree, &changed, check).is_err(),
                    "a different physical container cannot satisfy the direct link"
                );
                let mut changed = rows;
                let subtypes = changed
                    .first_mut()
                    .and_then(|row| {
                        row.pointer_mut("/excludedItemSubTypes/value/0/value/itemSubTypes/value")
                    })
                    .and_then(Value::as_array_mut)
                    .ok_or("ordered fixture subtype slots")?;
                assert_eq!(
                    subtypes.len(),
                    3,
                    "the fixture contains distinct and repeated subtype slots"
                );
                subtypes.swap(0, 1);
                assert!(
                    compare::definition(&tree, &changed, check).is_err(),
                    "a length-preserving subtype permutation is detected"
                );
                Ok(())
            },
        )?
    })
}

#[test]
fn linked_inventory_oracle_rejects_changed_authored_capacity() -> TestResult {
    with_input(|archive, entry| {
        let forge = entry.open()?;
        let tree = record(&forge, "InventoryContainer.fixture_standard")?.tree()?;
        CatalogQuerySession::from_entry(
            archive,
            entry,
            CatalogLanguageSelection::Selected(&[]),
            None,
        )?
        .with_inventory_containers(
            CatalogRecordSelection::RecordIndex(tree.record_index()),
            None,
            |snapshot| -> TestResult {
                require_marker_inventory(snapshot.source_inventory())?;
                let check = Check::new(Some(false));
                let mut rows = snapshot
                    .rows()
                    .iter()
                    .map(serde_json::to_value)
                    .collect::<Result<Vec<_>, _>>()?;
                compare::definition(&tree, &rows, check)?;
                let bits = rows
                    .first_mut()
                    .and_then(|row| {
                        row.pointer_mut(
                            "/inventoryType/value/capacity/value/standardCargoUnits/value/rawBits",
                        )
                    })
                    .ok_or("source capacity bits")?;
                *bits = json!(format!("{:08x}", 0.0_f32.to_bits()));
                assert!(
                    compare::definition(&tree, &rows, check).is_err(),
                    "changing a known capacity value is detected independently"
                );
                Ok(())
            },
        )?
    })
}
