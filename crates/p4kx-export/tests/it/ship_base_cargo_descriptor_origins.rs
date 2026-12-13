// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::UNIX_EPOCH;

use p4kx_export::{
    BuiltShipBase, CargoGrid, ShipBaseEvidence, ShipBaseOptions, SourceKind, build_ship_base,
};
use p4kx_extraction::{
    DataForgeEntry, FieldOrigin, FieldPath, Record, SourceInventorySelection, SourceLocation,
    SourceUseDescription, SourceUseRole, Step, Value,
};
use p4kx_testkit::{DataForgeBuilder, TestCapacity, entity_schema};

use super::{CELL, Case, SHIP_BASE, STORAGE_BASE, records};
use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult};

#[test]
fn cargo_grid_source_descriptors_keep_exact_original_names_and_physical_record() -> TestResult {
    let [open_ship, open_grid, open] =
        records(0, &Case::open("DescriptorOpen", CELL, Some(1.0), Some(1)));
    let [closed_ship, closed_grid, closed] = records(
        1,
        &Case::closed("DescriptorClosed", TestCapacity::Centi(250), Some(2.5)),
    );
    let [_, _, alias] = records(0, &Case::open("DescriptorAlias", CELL * 2.0, None, None));
    let database = entity_schema(DataForgeBuilder::new().version(8))
        .record(open_ship)
        .record(open_grid)
        .record(open)
        .record(alias)
        .record(closed_ship)
        .record(closed_grid)
        .record(closed);
    let (_folder, archive) = common::open(&database, DcbOrigin::Plain)?;
    let dcb = DataForgeEntry::read(&archive)?;
    let forge = dcb.open()?;
    let built = build_ship_base(&archive, &ShipBaseOptions::new(UNIX_EPOCH))?;
    let sources = built.provenance()?;
    let aliases = forge
        .records_by_guid(common::guid(STORAGE_BASE).parse()?)
        .collect::<Vec<_>>();
    let [first, second] = aliases.as_slice() else {
        return Err("two physical open InventoryContainer aliases".into());
    };
    assert_ne!(
        first.record_path()?,
        second.record_path()?,
        "the unselected alias has a different filename"
    );
    let (grid, evidence) = single_grid(&built, 0)?;
    assert_eq!(
        grid.scu,
        Some(1.0),
        "the first physical alias determines capacity"
    );
    verify_open_source(
        grid,
        &GridEvidence {
            evidence,
            sources: &sources,
        },
        first,
    )?;

    let closed = forge
        .record_by_guid(common::guid(STORAGE_BASE + 1).parse()?)
        .ok_or("physical closed InventoryContainer")?;
    let (grid, evidence) = single_grid(&built, 1)?;
    verify_closed_source(
        grid,
        &GridEvidence {
            evidence,
            sources: &sources,
        },
        &closed,
    )
}

fn verify_open_source(
    grid: &CargoGrid,
    proof: &GridEvidence<'_, '_>,
    record: &Record<'_>,
) -> TestResult {
    let path = "interiorDimensions";
    let header = verify_source_outputs(grid, proof, record, path)?;
    let original_field = value_location(record, &[Step::Field(path)], "$fieldName")?;
    let field = proof.used("source/field", &original_field, SourceUseRole::Conversion)?;
    assert_eq!(
        field.source(),
        header.source(),
        "the description and filename use the same DataForge"
    );
    Ok(())
}

fn verify_closed_source(
    grid: &CargoGrid,
    proof: &GridEvidence<'_, '_>,
    record: &Record<'_>,
) -> TestResult {
    let tree = record.tree()?;
    let Some(Value::Struct(inventory)) = tree.field("inventoryType") else {
        return Err("original closed inventory type".into());
    };
    let Some(Value::Struct(unit)) = inventory.field("capacity") else {
        return Err("original closed cargo unit".into());
    };
    let amount = "centiSCU";
    assert!(
        matches!(unit.field(amount), Some(Value::Int32(250))),
        "the fixture has one physical centi-SCU amount"
    );
    let path = format!("inventoryType/capacity/{}/{amount}", unit.type_name());
    let header = verify_source_outputs(grid, proof, record, &path)?;
    let union = [Step::Field("inventoryType"), Step::Field("capacity")];
    let unit_name = value_location(record, &union, "$type")?;
    let amount_name = value_location(
        record,
        &[
            Step::Field("inventoryType"),
            Step::Field("capacity"),
            Step::Field(amount),
        ],
        "$fieldName",
    )?;
    for location in [&unit_name, &amount_name] {
        let field = proof.used("source/field", location, SourceUseRole::Conversion)?;
        assert_eq!(
            field.source(),
            header.source(),
            "the selected raw label and filename use one DataForge"
        );
    }
    Ok(())
}

fn verify_source_outputs<'proof>(
    grid: &CargoGrid,
    proof: &'proof GridEvidence<'_, '_>,
    record: &Record<'_>,
    path: &str,
) -> TestResult<&'proof SourceUseDescription> {
    let source = grid.source.as_ref().ok_or("legacy CargoGrid source")?;
    assert_eq!(
        source.file,
        record.record_path()?,
        "the descriptor names the selected physical Record"
    );
    assert_eq!(
        source.kind,
        SourceKind::Record,
        "the populated descriptor is a DataForge Record"
    );
    assert_eq!(
        source.field, path,
        "the selected capacity determines the descriptor path"
    );
    assert!(grid.issue.is_none(), "readable capacity emits a null issue");
    let kind = value_location(record, &[Step::Field("inventoryType")], "$type")?;
    for field in ["source/kind", "issue"] {
        proof.used(field, &kind, SourceUseRole::Selector)?;
        proof.without_value_conversions(field, record.index())?;
    }
    proof.without_value_conversions("source/field", record.index())?;
    let file = location(
        "dataforgeRecordHeader",
        vec![u64::from(record.index())],
        "fileName",
    );
    proof.used("source/file", &file, SourceUseRole::Conversion)
}

pub(super) fn single_grid(
    built: &BuiltShipBase,
    offset: u128,
) -> TestResult<(&CargoGrid, &ShipBaseEvidence)> {
    let ship_guid = common::guid(SHIP_BASE + offset).parse()?;
    let (ship, evidence) = built
        .rows_with_evidence()
        .find(|(ship, _)| ship.guid == ship_guid)
        .ok_or("exact synthetic ShipBase row")?;
    let [grid] = ship.cargo.grids.as_slice() else {
        return Err("one mounted synthetic CargoGrid".into());
    };
    Ok((grid, evidence))
}

pub(super) fn value_location(
    record: &Record<'_>,
    steps: &[Step<'_>],
    token: &str,
) -> TestResult<SourceLocation> {
    let tree = record.tree()?;
    let mut matched = None;
    tree.root().visit_owned_values(|visit| {
        if visit.steps() == steps {
            matched = Some(visit.ordinal());
        }
    });
    let ordinal = u64::try_from(matched.ok_or("original capacity field occurrence")?)?;
    Ok(location(
        "dataforgeValue",
        vec![u64::from(record.index()), ordinal],
        token,
    ))
}

pub(super) fn location(namespace: &str, indices: Vec<u64>, field: &str) -> SourceLocation {
    SourceLocation::Subresource {
        namespace: namespace.to_owned(),
        indices,
        field: field.to_owned(),
    }
}

pub(super) struct GridEvidence<'read, 'inventory> {
    pub(super) evidence: &'read ShipBaseEvidence,
    pub(super) sources: &'read SourceInventorySelection<'inventory>,
}

impl GridEvidence<'_, '_> {
    fn origin(&self, field: &str) -> TestResult<&FieldOrigin> {
        let path = FieldPath::parse(&format!("/cargo/grids/0/{field}"))?;
        self.evidence
            .field_origins()
            .get(&path)
            .ok_or_else(|| format!("CargoGrid {field} origin").into())
    }

    pub(super) fn used(
        &self,
        field: &str,
        location: &SourceLocation,
        role: SourceUseRole,
    ) -> TestResult<&SourceUseDescription> {
        let origin = self.origin(field)?;
        self.sources
            .iter_uses()
            .find(|used| {
                origin.source_uses_refs().contains(used.id())
                    && used.role() == role
                    && used.location() == location
            })
            .ok_or_else(|| format!("CargoGrid {field} must retain {role:?} at {location:?}").into())
    }

    pub(super) fn without_value_conversions(&self, field: &str, record: u32) -> TestResult<()> {
        let origin = self.origin(field)?;
        assert!(self.sources.iter_uses().all(|used| {
            !origin.source_uses_refs().contains(used.id()) || used.role() != SourceUseRole::Conversion
                || !matches!(used.location(), SourceLocation::Subresource { namespace, indices, field }
                    if namespace == "dataforgeValue" && indices.first() == Some(&u64::from(record))
                        && field == "$value")
        }), "{field} describes the selection without converting a numerical capacity");
        Ok(())
    }

    pub(super) fn verify_null_source(&self, grid: &CargoGrid) -> TestResult<()> {
        assert!(grid.source.is_none(), "the legacy source remains null");
        self.origin("source")?;
        self.origin("issue")?;
        for field in ["file", "kind", "field"] {
            let path = FieldPath::parse(&format!("/cargo/grids/0/source/{field}"))?;
            assert!(
                self.evidence.field_origins().get(&path).is_none(),
                "null source has no {field} leaf"
            );
        }
        Ok(())
    }
}
