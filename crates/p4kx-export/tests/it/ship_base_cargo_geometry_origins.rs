// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::UNIX_EPOCH;

use p4kx_export::{CargoGrid, ShipBaseEvidence, ShipBaseOptions, build_ship_base};
use p4kx_extraction::{
    DataForge, DataForgeEntry, DataForgeError, FieldOrigin, FieldPath, Guid,
    SourceInventorySelection, SourceLocation, SourceUseRole, Step,
};
use p4kx_testkit::{
    DataForgeBuilder, TestCapacity, TestEntity, TestLoadout, TestLoadoutEntry, TestPort,
    entity_schema,
};

use super::{CELL, Case, GRID_BASE, SHIP_BASE, STORAGE_BASE, records};
use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult};

#[test]
fn unreadable_cargo_storage_retains_the_selected_body_attempt() -> TestResult {
    let case = Case::open("UnreadableStorage", CELL, None, None);
    let [ship, grid, storage] = records(0, &case);
    let [_, _, alias] = records(0, &Case::open("ReadableAlias", CELL * 2.0, None, None));
    let database = entity_schema(DataForgeBuilder::new().version(8))
        .record(ship)
        .record(grid)
        .record(storage.with_instance_index(u16::MAX))
        .record(alias);
    let (_folder, archive) = common::open(&database, DcbOrigin::Plain)?;
    let decoded = DataForgeEntry::read(&archive)?;
    let forge = decoded.open()?;
    let container_guid: Guid = common::guid(STORAGE_BASE).parse()?;
    let record_index = verify_unreadable_selection(&forge, container_guid)?;
    let built = build_ship_base(&archive, &ShipBaseOptions::new(UNIX_EPOCH))?;
    let (ship, evidence) = built
        .rows_with_evidence()
        .next()
        .ok_or("selected ShipBase")?;
    let [grid] = ship.cargo.grids.as_slice() else {
        return Err("exactly one reached CargoGrid".into());
    };
    assert_eq!(
        grid.container,
        Some(container_guid),
        "the original reference survives"
    );
    assert_eq!(grid.scu, None, "the unreadable body supplies no capacity");
    assert!(
        grid.source.is_none(),
        "the readable alias cannot supply a descriptor"
    );
    let issue = grid.issue.as_deref().ok_or("unreadable body issue")?;
    assert!(
        issue.contains(&container_guid.to_string()),
        "the unreadable issue names the selected original reference"
    );
    let sources = built.provenance()?;
    for field in ["scu", "source", "issue"] {
        verify_body_attempt(field, record_index, evidence, &sources)?;
    }
    Ok(())
}

fn verify_unreadable_selection(forge: &DataForge<'_>, container_guid: Guid) -> TestResult<u32> {
    let record = forge
        .record_by_guid(container_guid)
        .ok_or("selected original InventoryContainer Record")?;
    assert!(
        matches!(
            record.tree(),
            Err(DataForgeError::IndexOutOfRange {
                part: "Record", index, target: "instance", target_index,
            }) if u32::try_from(index).ok() == Some(record.index()) && target_index == u64::from(u16::MAX)
        ),
        "the selected Record header resolves but its body read fails"
    );
    let alias = forge
        .records_by_guid(container_guid)
        .nth(1)
        .ok_or("unselected physical InventoryContainer alias")?;
    assert!(
        alias.tree().is_ok(),
        "the unselected alias has a readable body"
    );
    Ok(record.index())
}

fn verify_body_attempt(
    name: &str,
    record_index: u32,
    evidence: &ShipBaseEvidence,
    sources: &SourceInventorySelection<'_>,
) -> TestResult {
    let field = FieldPath::parse(&format!("/cargo/grids/0/{name}"))?;
    let origin = evidence
        .field_origins()
        .get(&field)
        .ok_or("grid SCU origin")?;
    assert!(
        !origin.source_set_complete(),
        "the body read remained incomplete"
    );
    let attempts = evidence
        .field_read_attempts()
        .get(&field)
        .ok_or("attempted InventoryContainer body reads")?;
    let [attempt] = attempts.as_slice() else {
        return Err("one attempted body read".into());
    };
    assert!(
        !origin.source_uses_refs().contains(attempt),
        "a failed body read cannot supply a capacity value"
    );
    assert!(
        sources.iter_uses().any(|used| {
            attempt == used.id()
                && used.role() == SourceUseRole::Attempted
                && matches!(
                    used.location(),
                    SourceLocation::Subresource { namespace, indices, field }
                        if namespace == "dataforgeRecordBody"
                            && indices.as_slice() == [u64::from(record_index)]
                            && field == "body"
                )
        }),
        "the null capacity retains the attempted read of its own physical container"
    );
    Ok(())
}

#[test]
fn aggregate_cells_keep_tail_capacity_validation_without_converting_its_axes() -> TestResult {
    let database = distinct_cell_folds();
    let (_folder, archive) = common::open(&database, DcbOrigin::Plain)?;
    let decoded = DataForgeEntry::read(&archive)?;
    let forge = decoded.open()?;
    let built = build_ship_base(&archive, &ShipBaseOptions::new(UNIX_EPOCH))?;
    let (ship, evidence) = built
        .rows_with_evidence()
        .next()
        .ok_or("selected ShipBase")?;
    let [closed, first, second, tail] = ship.cargo.grids.as_slice() else {
        return Err("four CargoGrids in authored order".into());
    };
    assert_eq!(closed.scu, Some(2.5), "the closed grid remains readable");
    assert_eq!(closed.cells, None, "the closed grid adds zero to the fold");
    assert_eq!(first.cells, Some(1_u64 << 63), "the first add succeeds");
    assert_eq!(second.cells, first.cells, "the second add overflows");
    assert_eq!(tail.cells, Some(6), "the last grid keeps its own result");
    assert_eq!(ship.cargo.cells, None, "the aggregate overflows");

    let path = FieldPath::parse("/cargo/cells")?;
    let origin = evidence
        .field_origins()
        .get(&path)
        .ok_or("aggregate cells origin")?;
    verify_fold_inputs(&forge, origin, &built.provenance()?)
}

fn verify_fold_inputs(
    forge: &DataForge<'_>,
    origin: &FieldOrigin,
    sources: &SourceInventorySelection<'_>,
) -> TestResult {
    assert!(
        sources.iter_uses().all(|used| {
            !origin.source_uses_refs().contains(used.id()) || used.role() != SourceUseRole::Payload
        }),
        "cells use admission selectors and numeric conversions"
    );
    for (offset, converted) in (1_u128..).zip([0, 3, 3, 0]) {
        let guid = common::guid(STORAGE_BASE + offset).parse()?;
        let record = forge
            .record_by_guid(guid)
            .ok_or("original distinct storage record")?;
        let mut conversions = 0;
        let mut selectors = 0;
        for used in sources
            .iter_uses()
            .filter(|used| origin.source_uses_refs().contains(used.id()))
        {
            if matches!(
                used.location(),
                SourceLocation::Subresource { namespace, indices, field }
                    if namespace == "dataforgeValue"
                        && indices.first() == Some(&u64::from(record.index()))
                        && field == "$value"
            ) {
                match used.role() {
                    SourceUseRole::Conversion => conversions += 1,
                    SourceUseRole::Selector => selectors += 1,
                    _ => {}
                }
            }
        }
        assert!(
            selectors > 0,
            "storage {offset} contributes capacity validation"
        );
        assert_eq!(
            conversions, converted,
            "storage {offset} contributes the reached cells"
        );
    }
    Ok(())
}

#[test]
fn cargo_origins_share_selectors_and_keep_distinct_operands() -> TestResult {
    let (_folder, archive) = common::open(&distinct_cell_folds(), DcbOrigin::Plain)?;
    let built = build_ship_base(&archive, &ShipBaseOptions::new(UNIX_EPOCH))?;
    let (_, evidence) = built
        .rows_with_evidence()
        .next()
        .ok_or("selected ShipBase")?;
    let field = |path: &str| -> TestResult<&FieldOrigin> {
        evidence
            .field_origins()
            .get(&FieldPath::parse(path)?)
            .ok_or_else(|| format!("missing {path} origin").into())
    };
    let grid = field("/cargo/grids/1/guid")?;
    let selection = field("/cargo/grids/1/port")?;
    let total = field("/cargo/scu")?;
    let split = evidence.cargo_by_use();
    let freight = split.freight_scu().origin();
    for origin in [
        freight,
        split.crafting_scu().origin(),
        split.mining_scu().origin(),
    ] {
        assert_eq!(
            origin, freight,
            "all purposes use the same classification evidence"
        );
        assert!(
            total
                .iter_source_use_refs()
                .all(|input| origin.iter_source_use_refs().any(|other| other == input)),
            "each purpose retains all installed capacity contributors"
        );
    }
    for (basis, derived) in [
        (selection, field("/cargo/grids/1/className")?),
        (selection, field("/cargo/grids/1/container")?),
        (grid, field("/cargo/grids/1/scu")?),
        (grid, field("/cargo/grids/1/dimensions/0")?),
        (grid, field("/cargo/grids/1/source/file")?),
        (total, field("/cargo/cells")?),
        (total, freight),
    ] {
        assert_ne!(basis, derived, "each field keeps its own operands");
        assert!(
            basis.iter_source_use_refs().any(|input| {
                derived
                    .iter_source_use_refs()
                    .any(|other| std::ptr::eq(input, other))
            }),
            "the common selectors must occupy the same storage"
        );
        assert!(
            derived.iter_source_use_refs().is_sorted_by(|a, b| a < b),
            "shared and field-specific contributors must be distinct and in wire order"
        );
    }
    Ok(())
}

fn distinct_cell_folds() -> DataForgeBuilder {
    let side = CELL * 2.0_f32.powi(63);
    let half = 1_u64 << 63;
    let fixtures = [
        (
            "closed",
            Case::closed("DistinctClosed", TestCapacity::Standard(2.5), Some(2.5)),
        ),
        ("first", Case::open("DistinctFirst", side, None, Some(half))),
        (
            "second",
            Case::open("DistinctSecond", side, None, Some(half)),
        ),
        (
            "tail",
            Case::open("DistinctTail", CELL * 6.0, Some(6.0), Some(6)),
        ),
        (
            "excluded",
            Case::open("_template", CELL, Some(1.0), Some(1)),
        ),
    ];
    let mut database = entity_schema(DataForgeBuilder::new().version(8));
    let mut ship = TestEntity::new(
        SHIP_BASE,
        "FixtureDistinctCellFold",
        "libs/foundry/records/entities/spaceships/distinct_cell_fold.xml",
    )
    .vehicle("", "");
    let mut mounts = Vec::new();
    for (index, (port, case)) in (1_u128..).zip(fixtures) {
        let [_, grid, storage] = records(index, &case);
        database = database.record(grid).record(storage);
        ship = ship.port(TestPort::new(port));
        mounts.push(TestLoadoutEntry::reference(port, GRID_BASE + index));
    }
    database.record(ship.loadout(TestLoadout::Manual(mounts)).record())
}

pub(super) fn verify_geometry_origins(
    forge: &DataForge<'_>,
    grid: &CargoGrid,
    grid_index: usize,
    record_index: u32,
    evidence: &ShipBaseEvidence,
    sources: &SourceInventorySelection<'_>,
) -> TestResult {
    let fields = evidence.field_origins();
    let base = format!("/cargo/grids/{grid_index}");
    for leaf in ["shape", "cells"] {
        let path = FieldPath::parse(&format!("{base}/{leaf}"))?;
        assert!(fields.get(&path).is_some(), "the grid {leaf} has an origin");
    }
    let dimensions = FieldPath::parse(&format!("{base}/dimensions"))?;
    if grid.dimensions.is_none() {
        let dimensions = fields.get(&dimensions).ok_or("null dimensions origin")?;
        let cells = FieldPath::parse(&format!("{base}/cells"))?;
        let cells = fields.get(&cells).ok_or("null cells origin")?;
        assert_eq!(
            dimensions.source_uses_refs(),
            cells.source_uses_refs(),
            "a grid without dimensions reaches the same branch for its null cell count"
        );
        return Ok(());
    }

    assert!(
        fields.get(&dimensions).is_none(),
        "axes have individual origins"
    );
    let positions = original_dimension_operands(forge, record_index)?;
    for (axis, original) in positions.into_iter().enumerate() {
        let path = FieldPath::parse(&format!("{base}/dimensions/{axis}"))?;
        let origin = fields.get(&path).ok_or("dimension axis origin")?;
        let values = sources
            .iter_uses()
            .filter(|used| {
                origin.source_uses_refs().contains(used.id())
                    && used.role() == SourceUseRole::Conversion
                    && matches!(
                        used.location(),
                        SourceLocation::Subresource { namespace, indices, field }
                            if namespace == "dataforgeValue"
                                && indices.first() == Some(&u64::from(record_index))
                                && field == "$value"
                    )
            })
            .collect::<Vec<_>>();
        let [converted] = values.as_slice() else {
            return Err("dimension axis must have one physical value conversion".into());
        };
        assert!(
            matches!(
                converted.location(),
                SourceLocation::Subresource { indices, .. }
                    if indices.as_slice() == [u64::from(record_index), original]
            ),
            "each exported axis uses its corresponding named original operand"
        );
    }
    Ok(())
}

fn original_dimension_operands(forge: &DataForge<'_>, record: u32) -> TestResult<[u64; 3]> {
    let tree = forge
        .record(record)
        .ok_or("physical InventoryContainer")?
        .tree()?;
    let mut positions = [None; 3];
    tree.root().visit_owned_values(|visit| {
        let [Step::Field("interiorDimensions"), Step::Field(axis)] = visit.steps() else {
            return;
        };
        let [x, y, z] = &mut positions;
        let position = match *axis {
            "x" => x,
            "y" => y,
            "z" => z,
            _ => return,
        };
        *position = Some(visit.ordinal());
    });
    let [Some(x), Some(y), Some(z)] = positions else {
        return Err("original x, y and z operands".into());
    };
    Ok([u64::try_from(x)?, u64::try_from(y)?, u64::try_from(z)?])
}
