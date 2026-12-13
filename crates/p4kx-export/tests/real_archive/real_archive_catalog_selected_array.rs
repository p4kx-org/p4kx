// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::DatasetAvailability;
use p4kx_extraction::ProvenanceMode;
use serde_json::Value;

use super::{
    BoundMeasurement, ComparedRows, Counts, Projection, RetainedOriginClosure, RowSelection, Table,
    TestResult, check_table, measurement,
};

const PLACEMENTS: &str = "/placements/facilityInstances";
const PLACEMENTS_ROWS: &str = "/placements/facilityInstances/rows";
const PLACEMENTS_AVAILABILITY: &str = "/placements/facilityInstances/availability";

impl Table {
    pub(crate) fn loadout_facilities(
        availability: DatasetAvailability,
        rows: Vec<Value>,
    ) -> TestResult<Self> {
        Self::from_wire(
            availability,
            rows,
            RowSelection::LoadoutFacilities,
            ProvenanceMode::MarkersOnly,
        )
    }

    pub(crate) fn interior_marker_placements(
        availability: DatasetAvailability,
        ship: u32,
        rows: Vec<Value>,
    ) -> TestResult<Self> {
        Self::from_wire(
            availability,
            rows,
            RowSelection::InteriorPlacement(ship),
            ProvenanceMode::MarkersOnly,
        )
    }
}

impl BoundMeasurement {
    pub(crate) fn verify_row_array(&self, path: &str, expected: &[Value]) -> TestResult {
        self.watch.check()?;
        let mut capture = measurement::normal_capture();
        capture.project(
            path,
            Projection::Rows(ComparedRows::bare_array(path, expected, RowSelection::All)),
        );
        let catalog = self.read_catalog(&capture)?;
        check_row_array_count(&catalog, path, expected.len())?;
        self.watch.check()?;
        Ok(())
    }

    pub(crate) fn verify_interior_ship_rows(
        &self,
        path: &str,
        ship: u32,
        expected: &[Value],
        placements: Option<&Table>,
    ) -> TestResult<Counts<2>> {
        self.watch.check()?;
        let origins = RetainedOriginClosure::with_inputs();
        let mut capture = measurement::normal_capture();
        capture.project(
            path,
            Projection::Rows(
                ComparedRows::bare_array(path, expected, RowSelection::InteriorShip(ship))
                    .with_provenance_mode(ProvenanceMode::MarkersOnly)
                    .with_retained_origins(Some(&origins)),
            ),
        );
        if let Some(table) = placements {
            if table.provenance_mode != ProvenanceMode::MarkersOnly
                || !matches!(table.selection, RowSelection::InteriorPlacement(index) if index == ship)
            {
                return Err(
                    "the placement and coverage selectors must name the same physical Ship".into(),
                );
            }
            capture.keep(PLACEMENTS_AVAILABILITY);
            capture.project(
                PLACEMENTS_ROWS,
                Projection::Rows(
                    table
                        .compared_rows(PLACEMENTS)
                        .with_retained_origins(Some(&origins)),
                ),
            );
        }
        origins.project(&mut capture);
        let catalog = self.read_catalog(&capture)?;
        check_row_array_count(&catalog, path, expected.len())?;
        if let Some(table) = placements {
            check_table(&catalog, PLACEMENTS, table)?;
        }
        let (source_uses, physical_sources) =
            self.verify_retained_origin_counts(&origins, &catalog)?;
        self.watch.check()?;
        Ok(Counts {
            rows: [
                expected.len(),
                placements.map_or(0, |table| table.rows.len()),
            ],
            source_uses,
            physical_sources,
        })
    }
}

pub(super) fn check_row_array_count(catalog: &Value, path: &str, expected: usize) -> TestResult {
    if catalog.pointer(path) != Some(&Value::from(expected)) {
        return Err(format!("missing or incomplete Catalog row array at {path}").into());
    }
    Ok(())
}
