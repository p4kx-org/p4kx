// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::DatasetAvailability;
use p4kx_extraction::Checksum;
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest as _, Sha256};

use super::super::{BoundMeasurement, Counts, TestResult, fingerprint, wire_row};
use super::interior_loadouts::{LOADOUTS, ShipLoadoutDigest};
use super::wire::OrderedRows;
use super::{Projection, RetainedMarkerEvidence, StreamedRowPaths};

pub(crate) struct OrderedPlacementEvidence<const N: usize> {
    rows: [OrderedRows; N],
    roots: Option<ShipLoadoutDigest>,
}

impl<const N: usize> OrderedPlacementEvidence<N> {
    pub(crate) fn new() -> TestResult<Self> {
        let mut rows = std::array::from_fn(|_| OrderedRows::in_wire_order());
        for table in &mut rows {
            table.use_marker_projection()?;
        }
        Ok(Self { rows, roots: None })
    }

    pub(crate) fn append(&mut self, table: usize, row: &impl Serialize) -> TestResult {
        self.rows
            .get_mut(table)
            .ok_or("unknown placement table")?
            .append_row(fingerprint(wire_row(row)?)?)
    }

    pub(crate) fn ship_root(&mut self, record: u32) -> TestResult {
        self.roots.get_or_insert_default().append(record)?;
        Ok(())
    }

    pub(crate) fn claim(&self) -> String {
        let mut claim = Sha256::new();
        for table in &self.rows {
            table.bind_sequence(&mut claim);
        }
        if let Some(roots) = &self.roots {
            roots.bind_roots(&mut claim);
        }
        Checksum::Sha256(claim.finalize().into()).hex()
    }

    pub(crate) fn verify(
        self,
        measurement: &BoundMeasurement,
        paths: [&str; N],
        availability: [DatasetAvailability; N],
    ) -> TestResult<Counts<N>> {
        let roots = self.roots.map(ShipLoadoutDigest::finish);
        measurement.verify_retained_marker_scope(
            StreamedRowPaths::Tables(paths),
            availability,
            RetainedMarkerEvidence {
                rows: self.rows.map(OrderedRows::finish),
                members: &[],
                texts: None,
            },
            |capture| {
                if let Some(expected) = roots {
                    capture.project(LOADOUTS, Projection::ShipLoadoutRows(expected));
                }
            },
            |catalog| {
                if let Some(expected) = roots
                    && catalog.pointer(LOADOUTS) != Some(&Value::from(expected.count()))
                {
                    return Err("missing canonical Ship Loadout census".into());
                }
                Ok(())
            },
        )
    }
}

#[test]
fn claims_bind_order_table_boundaries_and_empty_ship_roots() -> TestResult {
    let claim = |rows: &[(usize, u32)], roots: &[u32]| -> TestResult<String> {
        let mut evidence = OrderedPlacementEvidence::<2>::new()?;
        for &(table, row) in rows {
            evidence.append(table, &row)?;
        }
        for &root in roots {
            evidence.ship_root(root)?;
        }
        Ok(evidence.claim())
    };
    let original = claim(&[(0, 1), (0, 2)], &[4, 8])?;
    assert_ne!(original, claim(&[(0, 2), (0, 1)], &[4, 8])?, "order");
    assert_ne!(original, claim(&[(0, 1), (1, 2)], &[4, 8])?, "table");
    assert_ne!(original, claim(&[(0, 1), (0, 2)], &[4])?, "empty root");
    Ok(())
}
