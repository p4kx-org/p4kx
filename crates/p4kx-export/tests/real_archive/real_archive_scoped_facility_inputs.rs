// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeSet;

use p4kx_export::catalog_queries::equipment::{
    AlignmentDependencyState, LoadoutFacilityPlacementSnapshot,
};
use p4kx_extraction::{Archive, DataForgeEntry, Filter, SourceValueState};
use serde_json::Value;

use super::{TestResult, complete, physical_filter, wire_row};
use crate::real_archive_catalog_table_parity::require_marker_inventory;

pub(super) fn facility_rows(
    archive: &Archive,
    index: u32,
    snapshot: &LoadoutFacilityPlacementSnapshot,
) -> TestResult<Vec<Value>> {
    require_marker_inventory(&snapshot.source_inventory)?;
    if snapshot.build.as_ref() != archive.build()
        || snapshot.loadout_state != SourceValueState::Present
        || snapshot.rows.is_empty()
        || !complete(&snapshot.loadout_coverage)
        || !snapshot.loadout_dependencies.is_complete()
        || snapshot
            .configuration_dependencies
            .iter()
            .any(|dependency| {
                !matches!(
                    dependency.state,
                    AlignmentDependencyState::Complete | AlignmentDependencyState::NotAdmitted
                )
            })
    {
        return Err("the installed Facility SDK witness needs a non-empty complete same-Build Loadout scope".into());
    }
    let mut paths = BTreeSet::new();
    let mut rows = Vec::new();
    for row in &snapshot.rows {
        let position = row
            .loadout_position()
            .and_then(|position| position.value())
            .ok_or("the original Loadout position is missing")?;
        if row.ship_record_index().value() != Some(&index)
            || position.loadout_record_index() != index
            || !paths.insert(position.port_ordinals())
        {
            return Err("the SDK row lacks a unique path on the physical Ship".into());
        }
        rows.push(wire_row(row)?);
    }
    Ok(rows)
}

pub(super) fn facility_filter(
    input: &DataForgeEntry,
    index: u32,
    snapshot: &LoadoutFacilityPlacementSnapshot,
) -> TestResult<Filter> {
    physical_filter(
        input,
        "P4KX_FACILITY_SDK_FILTER",
        "P4KX_FACILITY_SDK_SELECTED_RECORDS",
        &facility_dependencies(index, snapshot)?,
    )
}

fn facility_dependencies(
    index: u32,
    snapshot: &LoadoutFacilityPlacementSnapshot,
) -> TestResult<BTreeSet<u32>> {
    let mut required = BTreeSet::from([index]);
    required.extend(
        snapshot
            .configuration_dependencies
            .iter()
            .filter_map(|dependency| {
                matches!(dependency.state, AlignmentDependencyState::Complete)
                    .then_some(dependency.record_index)
            }),
    );
    required.extend(
        snapshot
            .loadout_dependencies
            .alignment
            .iter()
            .filter_map(|dependency| {
                matches!(dependency.state, AlignmentDependencyState::Complete)
                    .then_some(dependency.record_index)
            }),
    );
    for row in &snapshot.rows {
        for (_, owner) in row.configurations() {
            required.insert(
                *owner
                    .record_index()
                    .value()
                    .ok_or("the physical configuration owner is absent")?,
            );
        }
        if let Some(port) = row.original_port() {
            required.insert(port.owner_record_index());
        }
    }
    Ok(required)
}
