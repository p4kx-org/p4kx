// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::equipment::EquipmentSnapshot;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};
use p4kx_extraction::{Archive, DataForge, DataForgeEntry, Record, RecordTree};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntity, TestEntry, TestInstance, TestValue,
};
use serde::Serialize;
use serde_json::{Value, json};

use super::TestResult;
use super::compare::{self, Check};
use super::selection;
use crate::real_archive_catalog_table_parity::require_marker_inventory;

#[path = "../it/catalog_inventory_entities_fixture.rs"]
mod entities;
#[path = "../it/catalog_inventory_container_fixture.rs"]
mod fixture;

#[test]
fn inventory_nomination_requires_independent_positive_original_roles() -> TestResult {
    let database = entities::database().record(
        TestEntity::new(
            0x1057_0500,
            "FixtureClothingOracle",
            "libs/foundry/records/entities/scitem/fixture/oracle_clothing.xml",
        )
        .component(TestValue::Struct(
            TestInstance::new("SAttachableComponentParams").value(
                "AttachDef",
                TestValue::Struct(
                    TestInstance::new("SItemDefinition")
                        .value("Type", TestValue::text("Char_Clothing_Fixture")),
                ),
            ),
        ))
        .record(),
    );
    with_database(&database, |_, entry| {
        let forge = entry.open()?;
        let nominations = selection::nominate(&forge)?;
        assert_eq!(
            nominations.owners.len(),
            4,
            "distinct original source roles nominate their physical owners without an SDK result"
        );
        assert_eq!(
            nominations.definitions.len(),
            1,
            "the Item selector identifies one direct physical definition"
        );
        assert!(
            nominations
                .owners
                .contains(&record(&forge, "FixtureClothingOracle")?.index()),
            "the positive clothing source is independently admitted"
        );
        Ok(())
    })
}

#[test]
fn inventory_source_oracle_checks_original_storage_bounds_and_all_concrete_units() -> TestResult {
    with_input(|archive, entry| {
        let forge = entry.open()?;
        let session = CatalogQuerySession::from_entry(
            archive,
            entry,
            CatalogLanguageSelection::Selected(&[]),
            None,
        )?;
        let parsed = session.parsed(None)?;
        let check = Check::new(Some(false));
        let mut bounds = 0;
        let mut storage = 0;
        for name in [
            "FixtureWearable",
            "FixtureStorageItem",
            "FixtureStorageVehicle",
        ] {
            let record = record(&forge, name)?;
            let tree = record.tree()?;
            bounds += parsed.with_item_bounds(
                CatalogRecordSelection::RecordIndex(record.index()),
                None,
                |snapshot| {
                    require_marker_inventory(snapshot.source_inventory())?;
                    compare::bounds(&tree, snapshot.rows(), check)
                },
            )??;
            storage += parsed.with_inventory_configurations(
                CatalogRecordSelection::RecordIndex(record.index()),
                None,
                |snapshot| {
                    require_marker_inventory(snapshot.source_inventory())?;
                    compare::storage(&tree, snapshot.rows(), check)
                },
            )??;
        }
        assert_eq!(
            (bounds, storage),
            (4, 3),
            "all fixture component slots match original source, including repeated storage"
        );
        let definitions = verify_fixture_definitions(&forge, &parsed, check)?;
        assert_eq!(
            definitions, 6,
            "open grids, three known capacities and additional unknown-unit members are checked"
        );
        Ok(())
    })
}

#[test]
fn invalid_inventory_dimension_retains_its_state_beside_a_valid_ui_override() -> TestResult {
    with_database(&entities::wrong_dimension_type(), |archive, entry| {
        let forge = entry.open()?;
        let tree = record(&forge, "FixtureWearable")?.tree()?;
        CatalogQuerySession::from_entry(
            archive,
            entry,
            CatalogLanguageSelection::Selected(&[]),
            None,
        )?
        .with_item_bounds(
            CatalogRecordSelection::RecordIndex(tree.record_index()),
            None,
            |snapshot| -> TestResult {
                let check = Check::new(Some(false));
                let rows = marker_rows(&snapshot)?;
                verify_invalid_dimension(&tree, rows, check)
            },
        )?
    })
}

fn verify_invalid_dimension(tree: &RecordTree<'_>, rows: Vec<Value>, check: Check) -> TestResult {
    assert_eq!(
        compare::bounds(tree, &rows, check)?,
        2,
        "the original invalid dimension and valid UI override both match"
    );
    let mut changed = rows.clone();
    let state = changed
        .first_mut()
        .and_then(|row| row.pointer_mut("/attachDef/value/inventoryOccupancyDimensions/state"))
        .ok_or("invalid source dimension state")?;
    assert_eq!(
        state.as_str(),
        Some("invalid"),
        "the malformed stored String is not an absent dimension"
    );
    *state = json!("absent");
    assert!(
        compare::bounds(tree, &changed, check).is_err(),
        "an absent cell cannot replace the original invalid declaration"
    );
    let mut changed = rows;
    let bits = changed
        .first_mut()
        .and_then(|row| {
            row.pointer_mut(
                "/attachDef/value/inventoryOccupancyDimensionsUIOverride/value/x/value/rawBits",
            )
        })
        .ok_or("original UI override Single")?;
    *bits = json!(format!("{:08x}", 0.0_f32.to_bits()));
    assert!(
        compare::bounds(tree, &changed, check).is_err(),
        "a malformed dimension cannot hide an independently changed UI override"
    );
    Ok(())
}

#[test]
fn inventory_metadata_oracle_rejects_changed_false_missing_slot_and_marker() -> TestResult {
    with_input(|archive, entry| {
        let forge = entry.open()?;
        let tree = record(&forge, "FixtureWearable")?.tree()?;
        CatalogQuerySession::from_entry(
            archive,
            entry,
            CatalogLanguageSelection::Selected(&[]),
            None,
        )?
        .with_item_bounds(
            CatalogRecordSelection::RecordIndex(tree.record_index()),
            None,
            |snapshot| -> TestResult {
                let check = Check::new(Some(false));
                let rows = marker_rows(&snapshot)?;
                assert_eq!(
                    compare::bounds(&tree, &rows, check)?,
                    2,
                    "the unchanged source includes occupancy and stored metadata false"
                );
                let mut changed = rows.clone();
                let metadata = metadata_mut(&mut changed)?;
                assert_eq!(
                    metadata.pointer("/hasLocalBounds/value"),
                    Some(&Value::Bool(false)),
                    "a stored false is a positive source witness"
                );
                *metadata
                    .pointer_mut("/hasLocalBounds/value")
                    .ok_or("metadata Bool")? = json!(true);
                assert!(
                    compare::bounds(&tree, &changed, check).is_err(),
                    "changing a stored metadata Bool is detected"
                );
                let mut changed = rows.clone();
                metadata_mut(&mut changed)?
                    .get_mut("hasLocalBounds")
                    .and_then(Value::as_object_mut)
                    .ok_or("metadata carrier")?
                    .remove("containsEncryptedSource");
                assert!(
                    compare::bounds(&tree, &changed, check).is_err(),
                    "a missing immediate field marker is rejected"
                );
                let mut changed = rows;
                changed.retain(|row| {
                    row.get("kind").and_then(Value::as_str) != Some("objectMetadata")
                });
                assert!(
                    compare::bounds(&tree, &changed, check).is_err(),
                    "the independently selected metadata slot cannot disappear"
                );
                Ok(())
            },
        )?
    })
}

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

fn verify_fixture_definitions(
    forge: &DataForge<'_>,
    parsed: &ParsedCatalogQueries<'_>,
    check: Check,
) -> TestResult<usize> {
    parsed.with_inventory_containers(
        CatalogRecordSelection::All,
        None,
        |snapshot| -> TestResult<usize> {
            require_marker_inventory(snapshot.source_inventory())?;
            for row in snapshot.rows() {
                let index = row
                    .source()
                    .record_index()
                    .value()
                    .copied()
                    .ok_or("fixture inventory definition index")?;
                let tree = forge
                    .record(index)
                    .ok_or("fixture inventory definition")?
                    .tree()?;
                compare::definition(&tree, std::slice::from_ref(row), check)?;
            }
            Ok(snapshot.rows().len())
        },
    )?
}

fn marker_rows<Row: Serialize, Dependencies>(
    snapshot: &EquipmentSnapshot<'_, Row, Dependencies>,
) -> TestResult<Vec<Value>> {
    require_marker_inventory(snapshot.source_inventory())?;
    snapshot
        .rows()
        .iter()
        .map(serde_json::to_value)
        .collect::<Result<_, _>>()
        .map_err(Into::into)
}

fn with_input(check: impl FnOnce(&Archive, &DataForgeEntry) -> TestResult) -> TestResult {
    with_database(&entities::database(), check)
}

fn with_database(
    database: &DataForgeBuilder,
    check: impl FnOnce(&Archive, &DataForgeEntry) -> TestResult,
) -> TestResult {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database.build()))
        .write_to(&path)?;
    let archive = Archive::open(path)?;
    let entry = DataForgeEntry::read(&archive)?;
    check(&archive, &entry)
}

fn record<'source>(forge: &'source DataForge<'source>, name: &str) -> TestResult<Record<'source>> {
    for record in forge.records() {
        let actual = record.name()?;
        if actual == name
            || actual
                .strip_prefix(p4kx_assembly::ENTITY_TYPE)
                .and_then(|suffix| suffix.strip_prefix('.'))
                == Some(name)
        {
            return Ok(record);
        }
    }
    Err("named synthetic inventory source Record".into())
}

fn metadata_mut(rows: &mut [Value]) -> TestResult<&mut Value> {
    rows.iter_mut()
        .find(|row| row.get("kind").and_then(Value::as_str) == Some("objectMetadata"))
        .ok_or_else(|| "fixture metadata row".into())
}
