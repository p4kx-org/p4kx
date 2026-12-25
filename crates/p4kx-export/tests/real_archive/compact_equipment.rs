// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::fmt;
use std::num::NonZeroUsize;

use p4kx_export::catalog_queries::equipment::{ItemDefinitionSelection, LoadoutOwnerSelection};
use p4kx_export::catalog_queries::slot_owner::SlotOwner;
use p4kx_extraction::Guid;
use serde::{Deserialize, Serialize};

use super::super as routes;
use super::table::{Kind, Writer};
use super::{ALL, Group, ReadScope, Run, TestResult, WINDOW, receipt};

fn ship_index(scope: &ReadScope<'_, '_>, run: &Run<'_>, group: &mut Group) -> TestResult {
    let mut ships = run.route(Kind::ShipIndex)?;
    let count = scope.parsed.with_ship_index_and_store_slugs(
        scope.cancel,
        |snapshot, slugs, summary| -> TestResult<_> {
            ships.callback(
                || {
                    scope.verify(
                        snapshot.build(),
                        snapshot.availability(),
                        snapshot.coverage(),
                        snapshot.source_inventory(),
                    )?;
                    routes::require_english(snapshot.available_languages())?;
                    if slugs.len() != summary.exported {
                        return Err(
                            "Store mapping count differs from the exported ship count".into()
                        );
                    }
                    Ok(())
                },
                |digest| {
                    digest.frame(&format_args!("{snapshot:?} {summary:?}"))?;
                    digest.table("slugs", slugs)
                },
                |writer| {
                    for row in snapshot.rows() {
                        writer.row(&(
                            row.record_index(),
                            row.guid().map_ref(Guid::stored),
                            row.class_name(),
                            row.name(),
                            row.manufacturer_guid().map_ref(Guid::stored),
                            row.attachment_tags(),
                            row.playability(),
                            row.cargo_scu(),
                            row.cargo_by_use(),
                            row.cargo_scu_complete(),
                            row.cargo_grids_with_issue(),
                        ))?;
                    }
                    writer.row(&(slugs, snapshot.public_names(), snapshot.game_texts()))
                },
            )?;
            Ok(snapshot.rows().len())
        },
    )??;
    ships.finish(group, count, |_| Ok(()))
}

pub(super) fn index(scope: &ReadScope<'_, '_>, run: &Run<'_>) -> TestResult<Group> {
    let mut group = Group::default();
    ship_index(scope, run, &mut group)?;
    let mut parts = run.route(Kind::PartIndex)?;
    let summary = scope.parsed.visit_part_index(
        ItemDefinitionSelection::Records(ALL),
        scope.cancel,
        |index, entry| {
            parts.callback(
                || Ok(()),
                |digest| digest.frame(&(index, format_args!("{entry:?}"))),
                |writer| writer.row(&(index, entry)),
            )
        },
    )?;
    receipt::verify_coverage(summary.availability(), summary.coverage())?;
    parts.finish(&mut group, summary.owner_count(), |digest| {
        digest.frame(&summary)
    })?;
    Ok(group)
}

fn manufacturer_names(scope: &ReadScope<'_, '_>, run: &Run<'_>, group: &mut Group) -> TestResult {
    let mut manufacturers = run.route(Kind::Manufacturers)?;
    let count = scope.parsed.with_manufacturer_names(
        ALL,
        scope.cancel,
        |snapshot| -> TestResult<_> {
            manufacturers.callback(
                || {
                    scope.verify(
                        snapshot.build.as_ref(),
                        snapshot.availability,
                        &snapshot.coverage,
                        &snapshot.source_inventory,
                    )?;
                    routes::require_english(&snapshot.available_languages)
                },
                |digest| super::snapshot_frame(digest, &snapshot),
                |writer| {
                    for row in &snapshot.rows {
                        writer.row(&(row.record_index, row.guid.stored(), &row.name))?;
                    }
                    writer.row(&(&snapshot.public_names, &snapshot.game_texts))
                },
            )?;
            Ok(snapshot.rows.len())
        },
    )??;
    manufacturers.finish(group, count, |_| Ok(()))
}

pub(super) fn slots(
    scope: &ReadScope<'_, '_>,
    run: &Run<'_>,
    counts: &mut SlotCounts,
) -> TestResult<Group> {
    let mut group = Group::default();
    manufacturer_names(scope, run, &mut group)?;
    let mut slots = run.route(Kind::Slots)?;
    let summary = scope.parsed.visit_slot_owners_parallel(
        LoadoutOwnerSelection::Records(ALL),
        NonZeroUsize::new(WINDOW).ok_or("zero window")?,
        scope.cancel,
        |owner| {
            slots.callback(
                || {
                    counts.observe(owner);
                    Ok(())
                },
                |digest| super::snapshot_frame(digest, owner),
                |writer| write_owner(writer, owner),
            )
        },
    )?;
    receipt::verify_coverage(summary.availability, &summary.coverage)?;
    if summary.build.as_ref() != Some(scope.build)
        || counts.owners != summary.owner_count
        || counts.rows != summary.row_count
        || counts.incomplete != summary.owners_with_incomplete_dependencies
    {
        return Err("slot owner summary differs from delivered callbacks".into());
    }
    counts.dependencies_complete = summary.dependencies_complete;
    slots.finish(&mut group, counts.owners, |digest| {
        super::snapshot_frame(digest, &summary)
    })?;
    Ok(group)
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SlotCounts {
    owners: usize,
    rows: usize,
    incomplete: usize,
    occurrences: usize,
    dependencies_complete: bool,
}

impl fmt::Display for SlotCounts {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "owners={} resolvedRows={} incompleteOwners={} slotOccurrences={} dependenciesComplete={}",
            self.owners, self.rows, self.incomplete, self.occurrences, self.dependencies_complete
        )
    }
}

impl SlotCounts {
    fn observe(&mut self, owner: &SlotOwner<'_>) {
        self.owners += 1;
        self.incomplete += usize::from(!owner.dependencies_complete);
        if let Some(slots) = owner.slots {
            self.rows += 1;
            self.occurrences += slots.len();
        }
    }
}

fn write_owner(writer: &mut Writer, owner: &SlotOwner<'_>) -> TestResult {
    writer.row(&(
        owner.record_index,
        owner.entity_guid.stored(),
        owner.entity_kind,
        owner.dependencies_complete,
        owner.slots.map(<[_]>::len),
    ))?;
    for slot in owner.slots.unwrap_or_default() {
        writer.row(&(
            slot.parent,
            slot.name,
            slot.min_size,
            slot.max_size,
            slot.flags,
            slot.port_tags,
            slot.required_tags,
            slot.item_guid.as_ref().map(Guid::stored),
            slot.item_class_name,
            slot.docked_vehicle,
            slot.types().len(),
        ))?;
        for kind in slot.types() {
            writer.row(&(kind.item_type, kind.sub_types))?;
        }
    }
    Ok(())
}
