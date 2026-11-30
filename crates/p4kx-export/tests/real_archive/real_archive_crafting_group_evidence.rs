// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::Kind;
use p4kx_export::catalog_queries::{CatalogRecordCoverage, DatasetAvailability};
use p4kx_extraction::{
    Archive, Build, DataForgeEntry, SourceInventory, TreeBuilder, Value as OriginalValue,
};
use serde::Serialize;
use serde_json::{Value, json};

use crate::real_archive_catalog_table_parity::{StreamedDefinitionDigests, TestResult};
use crate::real_archive_marker_sdk_ab::{ProbeMode, Rows, Workload};

use super::{TABLES, Table};

const CRAFTER_SCOPE: &str = "crafters";
const COMPONENTS: &str = "Components";
const CRAFTER_COMPONENT: &str = "CrafterComponentParams";

pub(super) fn crafter_policy_exclusions(entry: &DataForgeEntry) -> TestResult<usize> {
    let forge = entry.open()?;
    let Some(probe) = forge.pointer_probe(COMPONENTS, CRAFTER_COMPONENT) else {
        for structure in forge.structs() {
            structure.name()?;
        }
        return Ok(0);
    };
    let strict = forge
        .strict_pointer_probe(COMPONENTS, CRAFTER_COMPONENT)
        .ok_or("the original Crafter storage declaration could not be verified")?;
    let crafter_rule = Kind::Crafters.rule().ok_or("missing Crafter Record rule")?;
    let mut trees = TreeBuilder::new();
    let mut exclusions = 0;
    for record in forge.records() {
        let source_type = record.type_name()?;
        if source_type != crafter_rule.type_name {
            continue;
        }
        let path = record.record_path()?;
        if !crafter_rule.matches_path(path)
            || !p4kx_export::is_kind_leftover(Kind::Crafters, path, record.name()?)
        {
            continue;
        }
        let kind = Kind::ALL.into_iter().find(|kind| {
            kind.rule()
                .is_some_and(|rule| rule.type_name == source_type && rule.matches_path(path))
        });
        if kind != Some(Kind::Crafters) {
            continue;
        }
        let holds = trees.holds(&probe, &record)?;
        if trees.holds(&strict, &record)? != holds {
            return Err(format!(
                "Crafter pointer probes disagree for Record {}",
                record.index()
            )
            .into());
        }
        if holds {
            let source = trees.build(&record)?;
            if !matches!(source.field(COMPONENTS), Some(OriginalValue::Array(slots))
                if slots.iter().any(|slot| matches!(slot, OriginalValue::Struct(component)
                    if component.type_name() == CRAFTER_COMPONENT)))
            {
                return Err(format!(
                    "Crafter exclusion lacks an original component for Record {}",
                    record.index()
                )
                .into());
            }
            exclusions += 1;
        }
    }
    Ok(exclusions)
}

pub(super) struct Observation<'scope, 'scratch> {
    family: &'static str,
    archive: &'scope Archive,
    mode: ProbeMode,
    retained: Option<&'scope mut StreamedDefinitionDigests<'scratch, { TABLES.len() }>>,
    expected_policy_exclusions: usize,
}

impl<'scope, 'scratch> Observation<'scope, 'scratch> {
    pub(super) const fn new(
        family: &'static str,
        archive: &'scope Archive,
        mode: ProbeMode,
        retained: Option<&'scope mut StreamedDefinitionDigests<'scratch, { TABLES.len() }>>,
        expected_policy_exclusions: usize,
    ) -> Self {
        Self {
            family,
            archive,
            mode,
            retained,
            expected_policy_exclusions,
        }
    }

    pub(super) fn start<'snapshot>(
        self,
        build: Option<&Build>,
        availability: DatasetAvailability,
        inventory: &'snapshot SourceInventory,
    ) -> TestResult<FamilyProof<'scope, 'scratch, 'snapshot>> {
        if self.expected_policy_exclusions != 0 && self.family != CRAFTER_SCOPE {
            return Err("only the Crafter scope accepts proved policy exclusions".into());
        }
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
                require_coverage(
                    self.observation.family,
                    scope,
                    coverage,
                    self.observation.expected_policy_exclusions,
                )?;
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
            "provedPolicyExclusions": self.observation.expected_policy_exclusions,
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
                "provedPolicyExclusions": self.observation.expected_policy_exclusions,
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

fn require_coverage(
    family: &str,
    scope: &str,
    coverage: &CatalogRecordCoverage,
    proved_policy_exclusions: usize,
) -> TestResult {
    let expected = if (family, scope) == (CRAFTER_SCOPE, CRAFTER_SCOPE) {
        proved_policy_exclusions
    } else {
        0
    };
    if !coverage.unreadable_headers.is_empty()
        || !coverage.unreadable_bodies.is_empty()
        || !coverage.incomplete_fields.is_empty()
        || coverage.skipped_leftovers != expected
    {
        return Err(format!(
            "{family}/{scope}: unreadable headers={}, unreadable bodies={}, incomplete fields={}, policy exclusions={} (proved {expected})",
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
    require_coverage(
        "blueprints",
        "globals",
        &CatalogRecordCoverage::default(),
        0,
    )?;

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
            require_coverage("blueprints", "globals", &gap, 0).is_err(),
            "independently unproved SDK dependency coverage must fail: {gap:?}",
        );
    }
    Ok(())
}

#[test]
fn crafting_coverage_requires_the_proved_crafter_exclusion_count() -> TestResult {
    let mut coverage = CatalogRecordCoverage::default();
    coverage.skipped_leftovers = 1;
    require_coverage(CRAFTER_SCOPE, CRAFTER_SCOPE, &coverage, 1)?;
    assert!(
        require_coverage(CRAFTER_SCOPE, CRAFTER_SCOPE, &coverage, 0).is_err()
            && require_coverage(CRAFTER_SCOPE, CRAFTER_SCOPE, &coverage, 2).is_err(),
        "the reported Crafter exclusions must equal the independently proved count",
    );
    assert!(
        require_coverage("blueprints", "globals", &coverage, 1).is_err(),
        "proved Crafter exclusions must not carry over to dependencies",
    );
    coverage.incomplete_fields.push(12);
    assert!(
        require_coverage(CRAFTER_SCOPE, CRAFTER_SCOPE, &coverage, 1).is_err(),
        "a matching Crafter exclusion count must not hide incomplete fields",
    );
    Ok(())
}
