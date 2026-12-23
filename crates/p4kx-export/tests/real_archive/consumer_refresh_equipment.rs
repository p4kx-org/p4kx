// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeSet;
use std::num::NonZeroUsize;
use std::time::Instant;

use p4kx_export::catalog_queries::CatalogRecordSelection;
use p4kx_export::catalog_queries::equipment::{
    ItemDefinitionSelection, LoadoutOwnerKind, LoadoutOwnerSelection, LoadoutOwnerSnapshot,
};

use super::super::TestResult;

use super::super::receipt::{self, Digest, ReadScope, Routes};

const ALL: CatalogRecordSelection = CatalogRecordSelection::All;

pub(super) fn collect(
    scope: &ReadScope<'_, '_>,
    output: &mut Routes,
    schedule: super::Schedule,
    window: NonZeroUsize,
) -> TestResult {
    manufacturers(scope, output)?;
    let mut definitions = Routes::default();
    let (ships, items) = schedule.pair(
        || ship_sources(scope, output),
        || item_definitions(scope, &mut definitions),
    )?;
    output.append(definitions);
    loadouts(scope, output, &ships, &items, window)
}

pub(super) fn manufacturers(scope: &ReadScope<'_, '_>, output: &mut Routes) -> TestResult {
    let started = Instant::now();
    scope
        .parsed
        .with_manufacturers(ALL, scope.cancel, |snapshot| -> TestResult {
            scope.verify(
                snapshot.build.as_ref(),
                snapshot.availability,
                &snapshot.coverage,
                &snapshot.source_inventory,
            )?;
            let mut digest = Digest::default();
            digest.table("manufacturers", &snapshot.rows)?;
            digest.table("publicNames", &snapshot.public_names)?;
            digest.table("gameTexts", &snapshot.game_texts)?;
            output.record("manufacturers", snapshot.rows.len(), digest, started)
        })?
}

fn ship_sources(scope: &ReadScope<'_, '_>, output: &mut Routes) -> TestResult<BTreeSet<u32>> {
    let started = Instant::now();
    scope
        .parsed
        .with_ship_sources(ALL, scope.cancel, |snapshot| -> TestResult<BTreeSet<u32>> {
            scope.verify(
                snapshot.build(),
                snapshot.availability(),
                snapshot.coverage(),
                snapshot.source_inventory(),
            )?;
            let mut digest = Digest::default();
            let mut owners = BTreeSet::new();
            for row in snapshot.rows() {
                let index = row
                    .source()
                    .record_index()
                    .value()
                    .ok_or("a Ship lacks physical identity")?;
                if !owners.insert(*index) {
                    return Err("the Ship result repeated a physical owner".into());
                }
                digest.frame(&(
                    row.source(),
                    row.name(),
                    row.vehicle_manufacturer(),
                    row.playability(),
                    row.cargo().scu(),
                    row.cargo().grids_with_issue(),
                ))?;
            }
            digest.table("publicNames", snapshot.public_names())?;
            digest.frame(&(
                snapshot.coverage().incomplete_fields.len(),
                snapshot.dependency_coverage().failed_records(),
                snapshot.dependency_coverage().incomplete_records(),
                snapshot.dependency_coverage().failed_entries().len(),
                snapshot.dependency_coverage().directory_complete(),
            ))?;
            output.record("ships", owners.len(), digest, started)?;
            Ok(owners)
        })?
}

fn item_definitions(scope: &ReadScope<'_, '_>, output: &mut Routes) -> TestResult<BTreeSet<u32>> {
    let started = Instant::now();
    let mut digest = Digest::default();
    let mut owners = BTreeSet::new();
    let summary = scope.parsed.visit_item_definitions(
        ItemDefinitionSelection::Records(ALL),
        scope.cancel,
        |index, snapshot| -> TestResult {
            if snapshot.build() != Some(scope.build) || !owners.insert(index) {
                return Err("the Item visit emitted a foreign or repeated physical owner".into());
            }
            receipt::verify_markers(snapshot.source_inventory())?;
            digest.frame(&index)?;
            digest.table("definitions", snapshot.rows())?;
            digest.table("publicNames", snapshot.public_names())?;
            digest.table("gameTexts", snapshot.game_texts())?;
            Ok(())
        },
    )?;
    receipt::verify_coverage(summary.availability(), summary.coverage())?;
    if summary.owner_count() != owners.len() || !summary.missing_record_indices().is_empty() {
        return Err("the terminal Item census differs from the callbacks".into());
    }
    digest.frame(&(
        summary.owner_count(),
        summary.coverage().incomplete_fields.len(),
    ))?;
    output.record("itemDefinitions", summary.row_count(), digest, started)?;
    Ok(owners)
}

fn loadouts(
    scope: &ReadScope<'_, '_>,
    output: &mut Routes,
    ships: &BTreeSet<u32>,
    items: &BTreeSet<u32>,
    window: NonZeroUsize,
) -> TestResult {
    let started = Instant::now();
    let mut digest = Digest::default();
    let mut counters = LoadoutCounts::default();
    let summary = scope.parsed.visit_loadout_owners_parallel(
        LoadoutOwnerSelection::Records(ALL),
        window,
        scope.cancel,
        |owner| -> TestResult {
            receipt::verify_markers(&owner.source_inventory)?;
            let joined = match owner.entity_kind {
                LoadoutOwnerKind::Ship => ships.contains(&owner.record_index),
                LoadoutOwnerKind::Item => items.contains(&owner.record_index),
                _ => return Err("the consumer observed an unknown Loadout owner category".into()),
            };
            counters.observe(owner, joined);
            digest.frame(&(
                owner.record_index,
                owner.entity_guid.stored(),
                owner.entity_kind,
                &owner.row,
                joined,
            ))?;
            Ok(())
        },
    )?;
    receipt::verify_coverage(summary.availability, &summary.coverage)?;
    if summary.build.as_ref() != Some(scope.build)
        || summary.owner_count != counters.owners
        || summary.row_count != counters.rows
        || summary.owners_with_incomplete_dependencies != counters.incomplete
        || counters.joined_ships == 0
        || counters.joined_items == 0
        || !summary.missing_record_indices.is_empty()
    {
        return Err("the terminal Loadout census differs from the physical callbacks".into());
    }
    digest.frame(&(
        counters.joined_ships,
        counters.joined_items,
        counters.owners,
        summary.dependencies_complete,
        summary.coverage.incomplete_fields.len(),
    ))?;
    output.record("loadouts", counters.rows, digest, started)
}

#[derive(Default)]
struct LoadoutCounts {
    owners: usize,
    incomplete: usize,
    rows: usize,
    joined_ships: usize,
    joined_items: usize,
}

impl LoadoutCounts {
    fn observe(&mut self, owner: &LoadoutOwnerSnapshot, joined: bool) {
        let kind = owner.entity_kind;
        let has_row = owner.row.is_some();
        self.owners += 1;
        self.incomplete += usize::from(!owner.dependencies.is_complete());
        self.rows += usize::from(has_row);
        self.joined_ships += usize::from(has_row && joined && kind == LoadoutOwnerKind::Ship);
        self.joined_items += usize::from(has_row && joined && kind == LoadoutOwnerKind::Item);
    }
}
