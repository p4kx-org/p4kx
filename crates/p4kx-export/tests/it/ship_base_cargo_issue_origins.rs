// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::UNIX_EPOCH;

use p4kx_export::{CargoGrid, ShipBaseOptions, build_ship_base};
use p4kx_extraction::{
    DataForge, DataForgeEntry, DataForgeHeaderField, Guid, Record, SourceLocation, SourceUseRole,
    Step, Value, ValueError,
};
use p4kx_testkit::{DataForgeBuilder, TestCapacity, TestEntity, entity_schema};

use super::descriptor_origins::{GridEvidence, location, single_grid, value_location};
use super::{CELL, Case, GRID_BASE, STORAGE_BASE, records};
use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult};

#[test]
fn cargo_grid_unavailable_descriptors_keep_absent_dangling_and_invalid_causes() -> TestResult {
    let database = unavailable_fixtures();
    let (_folder, archive) = common::open(&database, DcbOrigin::Plain)?;
    let dcb = DataForgeEntry::read(&archive)?;
    let forge = dcb.open()?;
    let built = build_ship_base(&archive, &ShipBaseOptions::new(UNIX_EPOCH))?;
    let sources = built.provenance()?;
    let (absent, evidence) = single_grid(&built, 0)?;
    assert_eq!(
        absent.container, None,
        "the fixture has no storage declaration"
    );
    assert_eq!(
        absent.issue.as_deref(),
        Some("the Entity names no inventory container"),
        "the null reference retains its legacy explanation"
    );
    let owner = forge
        .record_by_guid(common::guid(GRID_BASE).parse()?)
        .ok_or("physical grid with no storage declaration")?;
    let proof = GridEvidence {
        evidence,
        sources: &sources,
    };
    proof.verify_null_source(absent)?;
    let components = value_location(&owner, &[Step::Field("Components")], "$value")?;
    for field in ["source", "issue"] {
        proof.used(field, &components, SourceUseRole::Selector)?;
    }

    let missing = common::guid(STORAGE_BASE + 1).parse()?;
    assert!(
        forge.record_by_guid(missing).is_none(),
        "the fixture's original GUID has no physical target"
    );
    let owner = forge
        .record_by_guid(common::guid(GRID_BASE + 1).parse()?)
        .ok_or("physical owner of the dangling Reference")?;
    let (dangling, evidence) = single_grid(&built, 1)?;
    let proof = GridEvidence {
        evidence,
        sources: &sources,
    };
    verify_dangling(dangling, &proof, &owner, &forge, missing)?;

    let invalid = forge
        .record_by_guid(common::guid(STORAGE_BASE + 2).parse()?)
        .ok_or("physical invalid closed InventoryContainer")?;
    let (grid, evidence) = single_grid(&built, 2)?;
    verify_invalid_amount(
        grid,
        &GridEvidence {
            evidence,
            sources: &sources,
        },
        &invalid,
    )
}

fn unavailable_fixtures() -> DataForgeBuilder {
    let [no_storage, _, _] = records(0, &Case::open("DescriptorNoStorage", CELL, None, None));
    let absent = TestEntity::new(
        GRID_BASE,
        "FixtureDescriptorNoDeclaration",
        "libs/foundry/records/entities/scitem/fixture/no_cargo_declaration.xml",
    )
    .attach_type("CargoGrid")
    .record();
    let [dangling, reference, _] = records(1, &Case::open("DescriptorDangling", CELL, None, None));
    let [invalid, grid, storage] = records(
        2,
        &Case::closed("DescriptorInvalid", TestCapacity::Centi(-75), None),
    );
    entity_schema(DataForgeBuilder::new().version(8))
        .record(no_storage)
        .record(absent)
        .record(dangling)
        .record(reference)
        .record(invalid)
        .record(grid)
        .record(storage)
}

fn verify_dangling(
    grid: &CargoGrid,
    proof: &GridEvidence<'_, '_>,
    owner: &Record<'_>,
    forge: &DataForge<'_>,
    missing: Guid,
) -> TestResult {
    proof.verify_null_source(grid)?;
    assert_eq!(
        grid.container,
        Some(missing),
        "the original dangling GUID remains visible"
    );
    let issue = grid.issue.as_deref().ok_or("dangling Reference issue")?;
    assert!(
        issue.contains(&missing.to_string()),
        "the legacy diagnostic names the missing GUID"
    );
    assert!(
        issue.contains("dangling Reference"),
        "the diagnostic identifies a failed lookup"
    );

    let reference_site = dangling_guid(owner, missing)?;
    proof.used("issue", &reference_site, SourceUseRole::Conversion)?;
    let table_bytes = forge
        .record_table_span()
        .ok_or("original DataForge record directory")?;
    let table = location(
        "dataforgeRecordTable",
        vec![table_bytes.start, table_bytes.end],
        "guid",
    );
    let count_bytes = DataForgeHeaderField::RecordCount.byte_span();
    let count = location(
        "dataforgeHeader",
        vec![count_bytes.start, count_bytes.end],
        "recordCount",
    );
    for field in ["source", "issue"] {
        let raw = proof.used(field, &reference_site, SourceUseRole::Selector)?;
        let directory = proof.used(field, &table, SourceUseRole::Selector)?;
        let header = proof.used(field, &count, SourceUseRole::Selector)?;
        assert_eq!(
            raw.source(),
            directory.source(),
            "dangling lookup uses the same original DataForge as the reference"
        );
        assert_eq!(
            raw.source(),
            header.source(),
            "the complete original record count bounds the lookup"
        );
    }
    Ok(())
}

fn dangling_guid(owner: &Record<'_>, missing: Guid) -> TestResult<SourceLocation> {
    let tree = owner.tree()?;
    let mut reference = None;
    tree.root().visit_owned_values(|visit| {
        if matches!(visit.steps(), [Step::Field("Components"), Step::Element(_), Step::Field("containerParams")])
            && matches!(visit.value(), Value::Error(ValueError::DanglingReference { guid }) if *guid == missing)
        {
            reference = Some(visit.ordinal());
        }
    });
    let ordinal = u64::try_from(reference.ok_or("original dangling cargo storage operand")?)?;
    Ok(location(
        "dataforgeValue",
        vec![u64::from(owner.index()), ordinal],
        "$error.guid",
    ))
}

fn verify_invalid_amount(
    grid: &CargoGrid,
    proof: &GridEvidence<'_, '_>,
    record: &Record<'_>,
) -> TestResult {
    proof.verify_null_source(grid)?;
    let issue = grid.issue.as_deref().ok_or("invalid capacity issue")?;
    assert!(
        issue.contains("-0.75 SCU"),
        "the legacy issue renders the converted original centi-SCU amount"
    );
    assert!(
        issue.contains("SCentiCargoUnit"),
        "the diagnostic renders the original unit name"
    );
    let unit = value_location(
        record,
        &[Step::Field("inventoryType"), Step::Field("capacity")],
        "$type",
    )?;
    let amount = value_location(
        record,
        &[
            Step::Field("inventoryType"),
            Step::Field("capacity"),
            Step::Field("centiSCU"),
        ],
        "$value",
    )?;
    proof.used("issue", &unit, SourceUseRole::Conversion)?;
    proof.used("issue", &amount, SourceUseRole::Conversion)?;
    proof.used("source", &amount, SourceUseRole::Selector)?;
    proof.without_value_conversions("source", record.index())
}
