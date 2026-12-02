// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_extraction::{Build, ProvenanceMode, SourceInventory};
use serde::Serialize;
use serde_json::Value;

use super::{
    BlueprintPoolSnapshot, BlueprintRewardSelection, BlueprintRewardSnapshot, pool_read,
    reward_read,
};
use crate::CatalogError;
use crate::catalog_queries::{
    CatalogRecordCoverage, CatalogRecordSelection, DatasetAvailability, ParsedCatalogQueries,
};
use crate::catalog_query_session::CatalogQuerySource;
use crate::marker_projection;

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

pub(crate) fn with_pool_evidence<T>(
    parsed: &ParsedCatalogQueries<'_>,
    selection: CatalogRecordSelection,
    inspect: impl FnOnce(BlueprintPoolSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    parsed.project(None, |archive, entry, forge| {
        let source = CatalogQuerySource::new(entry.entry(), ProvenanceMode::Full);
        pool_read::with_parsed(archive, source, forge, selection, None, None, inspect)
    })
}

pub(crate) fn with_reward_evidence<T>(
    parsed: &ParsedCatalogQueries<'_>,
    selection: BlueprintRewardSelection,
    inspect: impl FnOnce(BlueprintRewardSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    parsed.project(None, |archive, entry, forge| {
        let source = CatalogQuerySource::new(entry.entry(), ProvenanceMode::Full);
        reward_read::with_parsed(archive, source, forge, selection, None, inspect)
    })
}

pub(crate) fn marker_wire(full: &impl Serialize) -> TestResult<Value> {
    let mut expected = serde_json::to_value(full)?;
    marker_projection::project_full_value(&mut expected)?;
    Ok(expected)
}

pub(crate) fn compare_marker_rows(
    inventory: &SourceInventory,
    rows: &impl Serialize,
    expected: &Value,
) -> TestResult {
    if inventory.provenance_mode() != ProvenanceMode::MarkersOnly
        || inventory.use_count() != 0
        || inventory.source_count() != 0
    {
        return Err("the crafting SDK retained detailed source evidence".into());
    }
    if &serde_json::to_value(rows)? != expected {
        return Err("crafting SDK rows disagree with the original values and markers".into());
    }
    Ok(())
}

pub(crate) struct RewardMarkers {
    build: Option<Build>,
    availability: DatasetAvailability,
    coverage: [CatalogRecordCoverage; 2],
    attempts: [usize; 2],
    rows: Value,
}

impl RewardMarkers {
    pub(crate) fn from_evidence(full: &BlueprintRewardSnapshot<'_>) -> TestResult<Self> {
        Ok(Self {
            build: full.build().cloned(),
            availability: full.availability(),
            coverage: [full.source_coverage().clone(), full.pool_coverage().clone()],
            attempts: [full.source_records_read(), full.pool_records_read()],
            rows: marker_wire(&full.rows())?,
        })
    }

    pub(crate) fn compare(&self, sdk: &BlueprintRewardSnapshot<'_>) -> TestResult {
        let [source, pool] = &self.coverage;
        if sdk.build() != self.build.as_ref()
            || std::mem::discriminant(&sdk.availability())
                != std::mem::discriminant(&self.availability)
            || sdk.source_coverage() != source
            || sdk.pool_coverage() != pool
            || [sdk.source_records_read(), sdk.pool_records_read()] != self.attempts
        {
            return Err("the reward SDK survey coverage differs from the original evidence".into());
        }
        compare_marker_rows(sdk.source_inventory(), &sdk.rows(), &self.rows)
    }
}
