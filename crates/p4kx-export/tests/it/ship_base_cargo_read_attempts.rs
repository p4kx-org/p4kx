// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::UNIX_EPOCH;

use p4kx_export::{ShipBaseEvidence, ShipBaseOptions, build_ship_base};
use p4kx_extraction::{
    DataForge, DataForgeEntry, FieldPath, SourceInventorySelection, SourceLocation, SourceUseRef,
    SourceUseRole, Step, Value, ValueError,
};
use p4kx_testkit::{
    DataForgeBuilder, TestEntity, TestInstance, TestLoadout, TestLoadoutEntry, TestPort,
    TestRecord, TestStruct, TestType, TestValue, entity_schema,
};

use super::{CELL, Case, GRID_BASE, SHIP_BASE, STORAGE_BASE, records};
use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult};

#[test]
fn cargo_field_attempts_keep_all_original_failed_operands() -> TestResult {
    let (_folder, archive) = common::open(&unreadable_operands(), DcbOrigin::Plain)?;
    let decoded = DataForgeEntry::read(&archive)?;
    let forge = decoded.open()?;
    let built = build_ship_base(&archive, &ShipBaseOptions::new(UNIX_EPOCH))?;
    let (ship, evidence) = built
        .rows_with_evidence()
        .next()
        .ok_or("selected ShipBase")?;
    let [open, closed, repeated] = ship.cargo.grids.as_slice() else {
        return Err("open, closed and repeated closed grid".into());
    };
    assert_eq!(
        open.dimensions, None,
        "two unreadable axes leave one null output"
    );
    assert_eq!(
        closed.scu, None,
        "the selected closed capacity is unreadable"
    );
    assert_eq!(
        closed.container, repeated.container,
        "both mounts use the same physical container"
    );
    assert_eq!(
        closed.scu, repeated.scu,
        "both mounts have the same failed capacity"
    );
    verify_operand_attempts(&forge, evidence, &built.provenance()?)
}

fn verify_operand_attempts(
    forge: &DataForge<'_>,
    evidence: &ShipBaseEvidence,
    sources: &SourceInventorySelection<'_>,
) -> TestResult {
    let x = pointer_attempt(
        forge,
        1,
        &[Step::Field("interiorDimensions"), Step::Field("x")],
        sources,
    )?;
    let y = pointer_attempt(
        forge,
        1,
        &[Step::Field("interiorDimensions"), Step::Field("y")],
        sources,
    )?;
    let units = pointer_attempt(
        forge,
        2,
        &[Step::Field("inventoryType"), Step::Field("capacity")],
        sources,
    )?;
    for field in ["scu", "shape", "dimensions", "cells", "source", "issue"] {
        check_field_attempts(
            evidence,
            &format!("/cargo/grids/0/{field}"),
            &[x.clone(), y.clone()],
        )?;
    }
    for index in 1..=2 {
        for field in ["scu", "shape", "source", "issue"] {
            check_field_attempts(
                evidence,
                &format!("/cargo/grids/{index}/{field}"),
                std::slice::from_ref(&units),
            )?;
        }
        for field in ["dimensions", "cells"] {
            let path = FieldPath::parse(&format!("/cargo/grids/{index}/{field}"))?;
            assert!(
                !evidence.field_read_attempts().contains_key(&path),
                "the known closed kind makes {path:?} null independently of its units"
            );
        }
    }
    for field in ["scu", "cells", "gridsWithIssue"] {
        check_field_attempts(
            evidence,
            &format!("/cargo/{field}"),
            &[x.clone(), y.clone(), units.clone()],
        )?;
    }
    Ok(())
}

fn check_field_attempts(
    evidence: &ShipBaseEvidence,
    address: &str,
    expected: &[SourceUseRef],
) -> TestResult {
    let path = FieldPath::parse(address)?;
    let actual = evidence
        .field_read_attempts()
        .get(&path)
        .ok_or("exact issued field read attempts")?;
    let origin = evidence
        .field_origins()
        .get(&path)
        .ok_or("immediate emitted field origin")?;
    let mut expected = expected.to_vec();
    expected.sort_unstable();
    assert_eq!(
        actual, &expected,
        "unique original failed operands for {address}"
    );
    assert!(
        actual
            .iter()
            .all(|failed| !origin.source_uses_refs().contains(failed)),
        "failed operands are not contributors to {address}"
    );
    Ok(())
}

fn pointer_attempt(
    forge: &DataForge<'_>,
    offset: u128,
    steps: &[Step<'_>],
    sources: &SourceInventorySelection<'_>,
) -> TestResult<SourceUseRef> {
    let record = forge
        .record_by_guid(common::guid(STORAGE_BASE + offset).parse()?)
        .ok_or("original storage Record")?;
    let tree = record.tree()?;
    let mut operand = None;
    tree.root().visit_owned_values(|visit| {
        if visit.steps() == steps
            && matches!(
                visit.value(),
                Value::Error(ValueError::InvalidPointer { .. })
            )
        {
            operand = Some(visit.ordinal());
        }
    });
    let ordinal = u64::try_from(operand.ok_or("original unreadable pointer")?)?;
    let location = SourceLocation::Subresource {
        namespace: "dataforgeValue".to_owned(),
        indices: vec![u64::from(record.index()), ordinal],
        field: "$value".to_owned(),
    };
    sources
        .iter_uses()
        .find(|used| used.location() == &location && used.role() == SourceUseRole::Attempted)
        .map(|used| used.id().clone())
        .ok_or_else(|| "emitted attempted read of the original pointer".into())
}

fn unreadable_operands() -> DataForgeBuilder {
    let mut database = unreadable_storage();
    let mut ship = TestEntity::new(
        SHIP_BASE,
        "FixtureUnreadableCargoOperands",
        "libs/foundry/records/entities/spaceships/fixture_unreadable_cargo_operands.xml",
    )
    .vehicle("", "");
    let mut mounts = Vec::new();
    for (offset, port) in [(1, "open_grid"), (2, "closed_grid"), (2, "closed_repeat")] {
        ship = ship.port(TestPort::new(port));
        mounts.push(TestLoadoutEntry::reference(port, GRID_BASE + offset));
    }
    for (offset, name) in [(1, "UnreadableOpenAxes"), (2, "UnreadableClosedUnit")] {
        let [_, grid, _] = records(offset, &Case::open(name, CELL, None, None));
        database = database.record(grid);
    }
    database.record(ship.loadout(TestLoadout::Manual(mounts)).record())
}

fn unreadable_storage() -> DataForgeBuilder {
    const VECTOR: &str = "FixtureUnreadableCargoVector";
    const STORAGE: &str = "FixtureUnreadableOpenCargo";
    let pointer = |target: &str| TestType::StrongPointer(target.to_owned());
    let broken = || TestValue::Raw([(u32::MAX - 1).to_le_bytes(), 0_u32.to_le_bytes()].concat());
    let mut database = entity_schema(DataForgeBuilder::new().version(8))
        .structure(
            TestStruct::new(VECTOR)
                .field("x", pointer("InventoryTypeBase"))
                .field("y", pointer("InventoryTypeBase"))
                .field("z", TestType::Single),
        )
        .structure(
            TestStruct::new(STORAGE)
                .field("interiorDimensions", TestType::Class(VECTOR.to_owned()))
                .field("inventoryType", pointer("InventoryTypeBase")),
        );
    let storage = |offset, kind| {
        TestRecord::new(
            STORAGE_BASE + offset,
            kind,
            format!("InventoryContainer.UnreadableOperands{offset}"),
            format!("libs/foundry/records/inventorycontainers/unreadable_operands{offset}.xml"),
        )
    };
    database = database.record(
        storage(1, STORAGE)
            .value(
                "interiorDimensions",
                TestValue::Struct(
                    TestInstance::new(VECTOR)
                        .value("x", broken())
                        .value("y", broken())
                        .value("z", TestValue::Single(CELL)),
                ),
            )
            .value(
                "inventoryType",
                TestValue::Struct(TestInstance::new("InventoryOpenContainerType")),
            ),
    );
    database.record(storage(2, "InventoryContainer").value(
        "inventoryType",
        TestValue::Struct(
            TestInstance::new("InventoryClosedContainerType").value("capacity", broken()),
        ),
    ))
}
