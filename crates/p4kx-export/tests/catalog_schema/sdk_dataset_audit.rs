// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use schemars::Schema;
use serde_json::Value;

use super::super::super::schema_navigation::{resolve, schema_at};
use super::{Entry, Route, Shape, TestResult, row_schema};

const EXPORT_DOCUMENT_FIELDS: &[&str] = &[
    "/schemaVersion",
    "/completeness",
    "/provenance",
    "/exportHealth",
    "/source/archiveKey",
    "/source/encryptedEntriesUnread",
    "/source/exportedAt",
    "/source/toolVersion",
];

enum Gap {
    MissingWitness,
    PendingAcceptance(&'static str),
}

pub(super) fn audit(
    schema: Value,
    registered: &BTreeMap<String, Entry>,
    witnesses: &[Route],
) -> TestResult<CoverageGaps> {
    let drift = super::super::compare(&schema, registered)?;
    if !drift.is_empty() {
        return Err(format!("catalog ownership drift: {drift:?}").into());
    }
    let mut schema = Schema::try_from(schema)?;
    row_schema::remove_descriptions(&mut schema);
    let schema = schema.to_value();
    let mut gaps: BTreeMap<_, _> = registered
        .keys()
        .filter(|path| !EXPORT_DOCUMENT_FIELDS.contains(&path.as_str()))
        .map(|path| (path.clone(), Gap::MissingWitness))
        .collect();
    let mut seen = BTreeSet::new();
    for route in witnesses {
        let entry = registered
            .get(route.dataset)
            .ok_or_else(|| format!("SDK query claims an unknown dataset {}", route.dataset))?;
        if !seen.insert(route.dataset) || EXPORT_DOCUMENT_FIELDS.contains(&route.dataset) {
            return Err(format!("invalid SDK route claim for {}", route.dataset).into());
        }
        let catalog_row = canonical_value(&schema, route.dataset, entry.shape)?;
        let query_row = resolve(
            &route.schema,
            route.schema.get("items").ok_or("SDK row list")?,
        )?;
        row_schema::compare(&schema, catalog_row, &route.schema, query_row)
            .map_err(|error| format!("SDK route {}: {error}", route.dataset))?;
        match route.remaining {
            Some(reason) => {
                gaps.insert(route.dataset.to_owned(), Gap::PendingAcceptance(reason));
            }
            None => {
                gaps.remove(route.dataset);
            }
        }
    }
    Ok(CoverageGaps(gaps))
}

pub(super) fn canonical_value<'s>(
    schema: &'s Value,
    dataset: &str,
    shape: Shape,
) -> TestResult<&'s Value> {
    let path = match shape {
        Shape::Table => format!("{dataset}/rows/[]"),
        Shape::Array => format!("{dataset}/[]"),
        Shape::Object | Shape::Scalar => return schema_at(schema, dataset),
    };
    schema_at(schema, &path)
}

pub(super) struct CoverageGaps(BTreeMap<String, Gap>);

impl CoverageGaps {
    pub(super) fn require_registered(mut self) -> TestResult {
        self.0.retain(|_, gap| matches!(gap, Gap::MissingWitness));
        self.require_accepted()
    }

    pub(super) fn require_accepted(self) -> TestResult {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(self.into())
        }
    }
}

impl fmt::Display for CoverageGaps {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(output, "{} unfinished SDK dataset routes", self.0.len())?;
        for (path, gap) in &self.0 {
            let reason = match gap {
                Gap::MissingWitness => "no query witness recorded by the audit",
                Gap::PendingAcceptance(reason) => reason,
            };
            writeln!(output, "{path} {reason}")?;
        }
        Ok(())
    }
}

impl fmt::Debug for CoverageGaps {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, output)
    }
}

impl std::error::Error for CoverageGaps {}

#[test]
fn an_unclassified_source_member_still_fails_the_coverage_audit() -> TestResult {
    let mut schema = p4kx_export::catalog_schema();
    let fields = schema
        .pointer_mut("/$defs/BuildSource/properties")
        .and_then(Value::as_object_mut)
        .ok_or("catalog build metadata")?;
    fields.insert(
        "fixtureNewSourceField".to_owned(),
        serde_json::json!({"type": "string"}),
    );
    let registered = super::super::dataset_owners::entries();
    let error = audit(schema, &registered, &[])
        .err()
        .ok_or("a new source member requires an ownership decision")?;
    assert!(
        error
            .to_string()
            .contains("/source/build/fixtureNewSourceField"),
        "the audit reports the exact new member without an export-metadata wildcard",
    );
    Ok(())
}

#[test]
fn export_provenance_cannot_be_claimed_by_an_sdk_route() -> TestResult {
    let schema = p4kx_export::catalog_schema();
    let registered = super::super::dataset_owners::entries();
    let claim = Route::queried_value("/provenance", &true, None)?;
    let error = audit(schema, &registered, &[claim])
        .err()
        .ok_or("the export provenance field cannot have an SDK witness")?;
    assert_eq!(
        error.to_string(),
        "invalid SDK route claim for /provenance",
        "the public route cannot bypass the producer ownership rule"
    );
    Ok(())
}
