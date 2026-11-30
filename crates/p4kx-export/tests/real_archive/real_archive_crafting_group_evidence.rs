// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{CatalogRecordCoverage, DatasetAvailability};
use p4kx_extraction::{Archive, Build, SourceInventory};
use serde::Serialize;
use serde_json::{Value, json};

use crate::real_archive_catalog_table_parity::{StreamedDefinitionDigests, TestResult};
use crate::real_archive_marker_sdk_ab::{ProbeMode, Rows, Workload};

use super::{TABLES, Table};

pub(super) struct Observation<'scope, 'scratch> {
    family: &'static str,
    archive: &'scope Archive,
    mode: ProbeMode,
    retained: Option<&'scope mut StreamedDefinitionDigests<'scratch, { TABLES.len() }>>,
}

impl<'scope, 'scratch> Observation<'scope, 'scratch> {
    pub(super) const fn new(
        family: &'static str,
        archive: &'scope Archive,
        mode: ProbeMode,
        retained: Option<&'scope mut StreamedDefinitionDigests<'scratch, { TABLES.len() }>>,
    ) -> Self {
        Self {
            family,
            archive,
            mode,
            retained,
        }
    }

    pub(super) fn start<'snapshot>(
        self,
        build: Option<&Build>,
        availability: DatasetAvailability,
        inventory: &'snapshot SourceInventory,
    ) -> TestResult<FamilyProof<'scope, 'scratch, 'snapshot>> {
        let source_build = self
            .archive
            .build()
            .ok_or("the original Archive has no Build")?;
        if build.map(build_identity) != Some(build_identity(source_build)) {
            return Err("the crafting SDK result has a different Build".into());
        }
        if matches!(availability, DatasetAvailability::Unavailable) {
            return Err(format!(
                "{} source availability could not be established",
                self.family
            )
            .into());
        }
        let rows = match availability {
            DatasetAvailability::Available => {
                let mut rows = Rows::new(self.mode, Workload::Verification)?;
                rows.observe_inventory(inventory)?;
                Some(rows)
            }
            DatasetAvailability::Absent => {
                if inventory.provenance_mode() != self.mode.sdk()
                    || inventory.source_count() != 0
                    || inventory.use_count() != 0
                {
                    return Err(
                        "an absent crafting SDK family carries unexpected source evidence".into(),
                    );
                }
                None
            }
            _ => return Err("unrecognized crafting source availability".into()),
        };
        Ok(FamilyProof {
            observation: self,
            availability,
            inventory,
            rows,
            counts: Vec::new(),
        })
    }
}

pub(super) struct FamilyProof<'scope, 'scratch, 'snapshot> {
    observation: Observation<'scope, 'scratch>,
    availability: DatasetAvailability,
    inventory: &'snapshot SourceInventory,
    rows: Option<Rows>,
    counts: Vec<(&'static str, usize)>,
}

impl FamilyProof<'_, '_, '_> {
    pub(super) fn table(&mut self, table: Table, rows: &[impl Serialize]) -> TestResult {
        if let Some(retained) = &mut self.observation.retained {
            retained.retain(table as usize, self.availability, rows, self.inventory)?;
        }
        if let Some(proof) = &mut self.rows {
            for row in rows {
                proof.observe_row(row)?;
            }
        } else if !rows.is_empty() {
            return Err("an absent crafting SDK family emitted rows".into());
        }
        self.counts.push((table.path(), rows.len()));
        Ok(())
    }

    pub(super) fn finish(
        self,
        coverage: &[(&str, &CatalogRecordCoverage)],
        extra: &Value,
    ) -> TestResult<Value> {
        let scope: Vec<_> = coverage
            .iter()
            .map(|(scope, coverage)| {
                require_clean_coverage(self.observation.family, scope, coverage)?;
                Ok(json!({
                    "scope": scope,
                    "unreadableHeaders": coverage.unreadable_headers,
                    "unreadableBodies": coverage.unreadable_bodies,
                    "incompleteFields": coverage.incomplete_fields,
                    "skippedLeftovers": coverage.skipped_leftovers,
                }))
            })
            .collect::<TestResult<Vec<_>>>()?;
        let build = self
            .observation
            .archive
            .build()
            .ok_or("the original Archive has no Build")?;
        let terminal = json!({
            "family": self.observation.family,
            "build": build_identity(build),
            "availability": self.availability,
            "rows": self.counts,
            "coverage": scope,
            "extra": extra,
        });
        if let Some(rows) = self.rows {
            let evidence = rows.finish(&terminal)?;
            let [values, markers, coverage] = evidence.value_marker_digests();
            Ok(json!({
                "family": self.observation.family,
                "build": build_identity(build),
                "availability": self.availability,
                "rows": self.counts,
                "valuesSha256": values,
                "triStateSha256": markers,
                "scopeCoverageSha256": coverage,
            }))
        } else {
            Ok(terminal)
        }
    }
}

pub(super) fn build_identity(build: &Build) -> [&str; 4] {
    [
        build.change_number(),
        build.version(),
        build.branch(),
        build.build_id(),
    ]
}

fn require_clean_coverage(
    family: &str,
    scope: &str,
    coverage: &CatalogRecordCoverage,
) -> TestResult {
    if coverage != &CatalogRecordCoverage::default() {
        return Err(format!(
            "{family}/{scope}: unreadable headers={}, unreadable bodies={}, incomplete fields={}, unexpected policy exclusions={}",
            coverage.unreadable_headers.len(),
            coverage.unreadable_bodies.len(),
            coverage.incomplete_fields.len(),
            coverage.skipped_leftovers,
        )
        .into());
    }
    Ok(())
}

#[test]
fn crafting_coverage_rejects_unproved_gaps() -> TestResult {
    require_clean_coverage("blueprints", "globals", &CatalogRecordCoverage::default())?;

    let mut failed_header = CatalogRecordCoverage::default();
    failed_header.unreadable_headers.push(12);
    let mut failed_body = CatalogRecordCoverage::default();
    failed_body.unreadable_bodies.push(12);
    let mut incomplete_field = CatalogRecordCoverage::default();
    incomplete_field.incomplete_fields.push(12);
    let mut skipped = CatalogRecordCoverage::default();
    skipped.skipped_leftovers = 1;
    for gap in [failed_header, failed_body, incomplete_field, skipped] {
        assert!(
            require_clean_coverage("blueprints", "globals", &gap).is_err(),
            "independently unproved SDK dependency coverage must fail: {gap:?}",
        );
    }
    Ok(())
}
