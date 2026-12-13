// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::{BuiltShipBase, CargoGrid};
use p4kx_extraction::{
    DataForge, DataForgeEntry, FieldPath, SourceLocation, SourceUseRole, Step, Value, ValueError,
};

use super::TestResult;

pub(super) fn verify(ship: &BuiltShipBase, entry: &DataForgeEntry) -> TestResult {
    let (row, evidence) = ship
        .rows_with_evidence()
        .next()
        .ok_or("standalone cargo fixture row")?;
    let inventory = ship.provenance()?;
    let forge = entry.open()?;
    for (index, grid) in row.cargo.grids.iter().enumerate() {
        let expected = original_storage(&forge, grid)?;
        let field = FieldPath::parse(&format!("/cargo/grids/{index}/container"))?;
        let origin = evidence
            .field_origins()
            .get(&field)
            .ok_or("container's immediate origin")?;
        assert_eq!(
            origin.contains_encrypted_source(),
            Some(true),
            "the actual Grid's DataForge payload is encrypted"
        );
        assert!(
            !origin.source_set_complete(),
            "the observed reference does not prove every mount operand"
        );
        let payloads: Vec<_> = inventory
            .iter_uses()
            .filter(|used| origin.source_uses_refs().contains(used.id()))
            .filter(|used| used.role() == SourceUseRole::Payload)
            .collect();
        let [actual] = payloads.as_slice() else {
            return Err("one actual container payload per mount".into());
        };
        assert_eq!(
            actual.location(),
            &expected,
            "the Grid's actual containerParams GUID, or its retained dangling GUID, supplies this value"
        );
    }
    Ok(())
}

fn original_storage(forge: &DataForge<'_>, grid: &CargoGrid) -> TestResult<SourceLocation> {
    let records: Vec<_> = forge.records_by_guid(grid.guid).collect();
    let [record] = records.as_slice() else {
        return Err("one original Grid Record in this fixture".into());
    };
    let tree = record.tree()?;
    let mut original = None;
    tree.root().visit_owned_values(|visit| {
        if !matches!(
            visit.steps(),
            [
                Step::Field("Components"),
                Step::Element(_),
                Step::Field("containerParams")
            ]
        ) {
            return;
        }
        let (container_guid, field) = match visit.value() {
            Value::Reference(reference) => (reference.guid(), "$value"),
            Value::Error(ValueError::DanglingReference { guid: target }) => {
                (*target, "$error.guid")
            }
            _ => return,
        };
        original = Some((container_guid, field, visit.ordinal()));
    });
    let (container_guid, field, ordinal) = original.ok_or("original containerParams occurrence")?;
    assert_eq!(
        grid.container,
        Some(container_guid),
        "the emitted GUID matches its original operand"
    );
    Ok(SourceLocation::Subresource {
        namespace: "dataforgeValue".to_owned(),
        indices: vec![u64::from(record.index()), u64::try_from(ordinal)?],
        field: field.to_owned(),
    })
}
