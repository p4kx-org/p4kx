// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::DatasetAvailability;

use super::super::DigestedTable;
use super::{
    BoundMeasurement, Counts, OrderedRows, RetainedMarkerEvidence, RowDigest, StreamedRowPaths,
    TestResult,
};

fn physical_marker_rows<const N: usize>(
    paths: [&str; N],
    tables: &[DigestedTable; N],
    availability: [DatasetAvailability; N],
) -> TestResult<[RowDigest; N]> {
    let mut rows = std::array::from_fn(|_| OrderedRows::in_wire_order());
    for (((table, target), path), state) in
        tables.iter().zip(&mut rows).zip(paths).zip(availability)
    {
        let digests = table.physical_order_digests();
        super::require_availability(path, state, digests.len())?;
        target.use_marker_projection()?;
        for digest in digests {
            target.append_row(digest)?;
        }
    }
    Ok(rows.map(OrderedRows::finish))
}

impl BoundMeasurement {
    pub(crate) fn verify_physical_marker_tables<const N: usize>(
        &self,
        paths: [&str; N],
        tables: &[DigestedTable; N],
        availability: [DatasetAvailability; N],
    ) -> TestResult<Counts<N>> {
        self.verify_retained_marker_scope(
            StreamedRowPaths::Tables(paths),
            availability,
            RetainedMarkerEvidence {
                rows: physical_marker_rows(paths, tables, availability)?,
                members: &[],
                texts: None,
            },
            |_| {},
            |_| Ok(()),
        )
    }
}

#[cfg(test)]
mod tests {
    use serde::de::DeserializeSeed as _;
    use serde_json::json;

    use super::{DatasetAvailability, DigestedTable, TestResult, physical_marker_rows};
    use crate::real_archive_catalog_table_parity::{PhysicalSlot, project_full_value};

    #[test]
    fn retained_marker_slots_require_physical_order_and_original_flags() -> TestResult {
        let direct = json!({"value": 7, "origin": {
            "containsEncryptedSource": true, "sourceUsesRefs": ["a"], "sourceSetComplete": true
        }});
        let dependency = json!({"value": 3, "origin": {
            "containsEncryptedSource": false, "sourceUsesRefs": ["b"], "sourceSetComplete": true
        }});
        let mut direct_marker = direct.clone();
        let mut linked_marker = dependency.clone();
        project_full_value(&mut direct_marker)?;
        project_full_value(&mut linked_marker)?;
        let mut table = DigestedTable::default();
        let direct_slot = PhysicalSlot {
            record_index: 10,
            component_ordinal: 1,
        };
        let linked_slot = PhysicalSlot {
            record_index: 3,
            component_ordinal: 1,
        };
        table.retain_direct_marker(direct_slot, &direct_marker)?;
        table.retain_linked_marker(linked_slot, &linked_marker)?;
        table.retain_linked_marker(linked_slot, &linked_marker)?;
        assert!(
            table
                .retain_linked_marker(linked_slot, &direct_marker)
                .is_err(),
            "distinct dependency payloads conflict at one physical slot"
        );
        assert!(
            table
                .retain_linked_marker(direct_slot, &direct_marker)
                .is_err(),
            "a direct slot cannot also count as a linked slot"
        );
        let tables = [table];
        assert!(
            physical_marker_rows(["/slots"], &tables, [DatasetAvailability::Absent]).is_err(),
            "absent families cannot contain physical slots",
        );
        let [digest] = physical_marker_rows(["/slots"], &tables, [DatasetAvailability::Available])?;
        assert_eq!(
            digest.deserialize(json!([dependency, direct]))?,
            2,
            "one direct and one linked physical slot"
        );
        let mut changed = direct.clone();
        changed["origin"]["containsEncryptedSource"] = json!(false);
        for invalid in [
            json!([direct, dependency]),
            json!([dependency, changed]),
            json!([direct]),
        ] {
            assert!(
                digest.deserialize(invalid).is_err(),
                "order, markers and complete scope are preserved"
            );
        }
        Ok(())
    }
}
