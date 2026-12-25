// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use p4kx_assembly::{ArchiveFiles, Entities, EntityNode, LoadoutRecordReader, LoadoutResolver};
use p4kx_extraction::{CancelToken, DataForge, SourceUses, SourceValue};

use super::alignment::AlignmentLookup;
use super::issue_reporting::{LoadoutIssueReporting, ReportableLoadoutIssues};
use super::ledger::root_index::RootValues;
use super::ledger::{Capture, CompleteInspections, ResolverRejections};
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_rows::spool::checkpoint;
use crate::catalog_v3::catalog_item_alignment::ItemAlignmentRows;
use crate::contract_loadout::{EntityKind, Loadout, LoadoutPort};
use crate::export_ledger::ExportLedger;
use crate::guid_text::{self, CatalogGuid};
use crate::loadout_owner_value::LoadoutOwnerValue;
use crate::loadout_port::PortReader;
use crate::{CatalogError, CatalogReadFailure, Kind};

/// Retains the read failures and origin ledger for one resolved Loadout scan.
pub(crate) struct ResolvedRows<'source> {
    pub(crate) failures: Vec<CatalogReadFailure<'source>>,
    pub(crate) ledger: ExportLedger,
}

/// Resolves the selected original Loadouts and delivers their typed rows in Catalog order.
/// Publish accepted rows only after this function and the enclosing Archive checks succeed.
pub(crate) fn read_rows<'source>(
    files: &ArchiveFiles<'_>,
    entities: &Arc<Entities<'source>>,
    ordered: impl Iterator<Item = OrderedOwner>,
    sources: ResolverEvidence<'_>,
    input: &OriginalCatalogInput<'_, 'source>,
    cancel: Option<&CancelToken>,
    mut accept: impl FnMut(Loadout) -> Result<(), CatalogError>,
) -> Result<ResolvedRows<'source>, CatalogError> {
    if cancel.is_some_and(CancelToken::is_cancelled) {
        return Err(CatalogError::Cancelled);
    }
    let ResolverEvidence {
        seed,
        alignment,
        record_reader,
        use_compaction,
        issue_reporting,
        retention,
        mount_flags,
        complete_inspections,
        rejections,
    } = sources;
    let capture = Arc::new(
        Capture::for_input(input, seed, cancel, Kind::Loadouts)
            .with_catalog_docking(matches!(issue_reporting, LoadoutIssueReporting::Strict))
            .with_mount_flags(mount_flags)
            .with_complete_inspections(complete_inspections)
            .with_rejections(rejections),
    );
    let mut resolver =
        LoadoutResolver::with_observed_entities(Arc::clone(entities), capture.clone())
            .with_files(files)
            .stopping_at_docked_vehicles();
    if let Some(reader) = record_reader {
        resolver = resolver.with_record_cache(reader);
    }
    let retains_rows = retention.retains_rows();
    if matches!(retention, LoadoutRetention::OwnedFleet) {
        resolver = resolver.retiring_single_use_fleet_vehicles();
    }
    let mut reader =
        PortReader::with_alignment(alignment, files.archive(), entities, issue_reporting);
    let failures = resolve_ordered(
        ordered,
        cancel,
        |want| {
            let result = read_with(&mut resolver, &mut reader, entities.forge(), want, &capture);
            if retains_rows {
                reader.finish_owner()?;
            }
            Ok(result)
        },
        |mut row| {
            if retains_rows {
                release_projection_proofs(&mut row.ports);
            }
            accept(row)
        },
        |completed| use_compaction.after_owner(completed, &input.origins().uses, cancel),
    );
    drop(resolver);
    let mut ledger = capture.finish()?;
    drop(capture);
    let failures = failures?;
    ledger.inventory(Kind::Loadouts);
    Ok(ResolvedRows { failures, ledger })
}

/// An entry of `ships` or `items` whose ports are wanted.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Wanted {
    pub(crate) record_index: u32,
    pub(crate) guid: CatalogGuid,
    pub(crate) kind: EntityKind,
}

/// An owner in stable GUID order paired with its failure-reporting position.
/// Whole scans preserve the original input index. Each rejection batch restarts at zero.
pub(crate) type OrderedOwner = (usize, Wanted);

pub(crate) struct SelectedSources<'rows, 'source> {
    pub(crate) ledger: &'rows ExportLedger,
    pub(crate) alignment: &'rows ItemAlignmentRows<'source>,
    pub(crate) has_selected_items: bool,
    pub(crate) ammo_bindings:
        &'rows mut [crate::catalog_v3::catalog_ammo_bindings::AmmoBinding<'source>],
}

/// Shared origin seed and physical configuration reader for a resolved Loadout scan.
pub(crate) struct ResolverEvidence<'scope> {
    pub(crate) seed: &'scope ExportLedger,
    pub(crate) alignment: &'scope mut dyn AlignmentLookup,
    pub(crate) record_reader: Option<&'scope dyn LoadoutRecordReader>,
    pub(crate) use_compaction: UseCompaction,
    pub(crate) issue_reporting: LoadoutIssueReporting,
    pub(crate) retention: LoadoutRetention,
    pub(crate) mount_flags: super::ledger::MountFlagCapture,
    pub(crate) complete_inspections: Option<&'scope CompleteInspections<'scope>>,
    pub(crate) rejections: Option<&'scope ResolverRejections>,
}

#[derive(Clone, Copy)]
pub(crate) enum LoadoutRetention {
    Projection,
    OwnedFleet,
    MarkerFleet,
}

impl LoadoutRetention {
    pub(crate) const fn retains_rows(self) -> bool {
        !matches!(self, Self::Projection)
    }
}

/// Bounds the number of owner results or retained resolution proofs in a batch.
pub(crate) const OWNERS_PER_BATCH: usize = 32;

/// Delivers consecutive catalog-ordered batches with local failure positions.
/// Each successful callback consumes its whole batch.
pub(crate) fn with_owner_batches(
    wanted: impl Iterator<Item = Wanted>,
    mut resolve: impl FnMut(&mut dyn Iterator<Item = OrderedOwner>) -> Result<(), CatalogError>,
) -> Result<(), CatalogError> {
    let mut ordered = in_catalog_order(wanted).map(|(_, owner)| owner);
    while let Some(first) = ordered.next() {
        let rest = ordered.by_ref().take(OWNERS_PER_BATCH - 1);
        let mut batch = std::iter::once(first).chain(rest).enumerate();
        resolve(&mut batch)?;
    }
    Ok(())
}

fn release_projection_proofs(ports: &mut [LoadoutPort]) {
    for port in ports {
        port.name_proof = None;
        port.source_constraints.release_projection_proof();
        release_projection_proofs(&mut port.ports);
    }
}

#[derive(Clone, Copy)]
pub(crate) enum UseCompaction {
    AtProjectionEnd,
    BetweenCatalogBatches,
}

impl UseCompaction {
    pub(super) fn after_owner(
        self,
        completed: usize,
        uses: &SourceUses,
        cancel: Option<&CancelToken>,
    ) -> Result<(), CatalogError> {
        if matches!(self, Self::BetweenCatalogBatches) {
            crate::catalog_origins::compact_record_use_batch(uses, completed, cancel)?;
        }
        Ok(())
    }
}

/// Resolves owners in catalog order and returns failures by the supplied positions.
pub(super) fn resolve_ordered<'source>(
    ordered: impl Iterator<Item = OrderedOwner>,
    cancel: Option<&CancelToken>,
    mut read: impl FnMut(
        Wanted,
    )
        -> Result<Result<Option<Loadout>, CatalogReadFailure<'source>>, CatalogError>,
    mut accept: impl FnMut(Loadout) -> Result<(), CatalogError>,
    mut after_owner: impl FnMut(usize) -> Result<(), CatalogError>,
) -> Result<Vec<CatalogReadFailure<'source>>, CatalogError> {
    let mut failures = Vec::new();
    for (index, (position, want)) in ordered.enumerate() {
        checkpoint(cancel)?;
        match read(want)? {
            Ok(Some(entry)) => accept(entry)?,
            Ok(None) => {}
            Err(failure) => failures.push((position, failure)),
        }
        after_owner(index + 1)?;
    }
    // Equal-GUID failures are deduplicated in input order by the collector.
    failures.sort_unstable_by_key(|(position, _)| *position);
    Ok(failures.into_iter().map(|(_, failure)| failure).collect())
}

pub(crate) fn in_catalog_order(
    wanted: impl Iterator<Item = Wanted>,
) -> impl Iterator<Item = OrderedOwner> {
    // Defer sorting until the resolver has checked cancellation.
    std::iter::once_with(move || {
        let mut indexed = wanted.enumerate();
        let (single, ordered) = if matches!(indexed.size_hint().1, Some(0..=1)) {
            (indexed.next(), Vec::new())
        } else {
            let mut ordered: Vec<_> = indexed.collect();
            guid_text::sort_by_guid(&mut ordered, |(_, want)| want.guid);
            (None, ordered)
        };
        single.into_iter().chain(ordered)
    })
    .flatten()
}

pub(super) fn read_with<'f: 'worker, 'worker>(
    resolver: &mut LoadoutResolver<'worker>,
    reader: &mut PortReader<'_>,
    forge: &'f DataForge<'f>,
    want: Wanted,
    capture: &Capture<'_>,
) -> Result<Option<Loadout>, CatalogReadFailure<'f>> {
    let Some(record) = forge
        .record(want.record_index)
        .filter(|record| record.guid() == want.guid.0)
    else {
        capture.missing_root();
        return Ok(None);
    };
    if let Err(error) = capture.begin_loadout_vehicles() {
        capture.record_error(error);
        return Ok(None);
    }
    let node = match resolver.resolve(&record) {
        Ok(node) => node,
        Err(error) => {
            capture.root(&record, want.kind, Err(&error));
            return Err(CatalogReadFailure::of_loadout(&record, &error));
        }
    };
    capture.root(&record, want.kind, Ok(&node));
    let ports = match reader.root_ports(&node, capture, want.kind) {
        Ok(ports) => ports,
        Err(error) => {
            capture.record_error(error);
            return Ok(None);
        }
    };
    let reportable_issues = match reader.reportable_issues(want.kind, &node, capture) {
        Ok(gap) => gap,
        Err(error) => {
            capture.record_error(error);
            return Ok(None);
        }
    };
    let issues = reader.take_issues();
    if want.kind == EntityKind::Item && ports.is_empty() && !reader.retains_portless_item(&issues) {
        return Ok(None);
    }
    let root = match capture.root_values(&record, want.kind) {
        Ok(root) => root,
        Err(error) => {
            capture.record_error(error);
            return Ok(None);
        }
    };
    Ok(Some(resolved_row(
        want,
        &node,
        root,
        ports,
        issues,
        reportable_issues,
    )))
}

pub(crate) fn value_row(
    want: Wanted,
    node: &EntityNode,
    sources: &SourceUses,
    ports: Vec<LoadoutPort>,
    issues: Vec<&'static str>,
) -> Loadout {
    let identity = || sources.value(SourceValue::Present(()), &[], false);
    let root = RootValues {
        index: sources.value(SourceValue::Present(want.record_index), &[], false),
        guid: LoadoutOwnerValue::new(want.guid, identity()),
        kind: LoadoutOwnerValue::new(want.kind, identity()),
    };
    resolved_row(want, node, root, ports, issues, None)
}

fn resolved_row(
    want: Wanted,
    node: &EntityNode,
    root: RootValues,
    ports: Vec<LoadoutPort>,
    issues: Vec<&'static str>,
    reportable_issues: Option<ReportableLoadoutIssues>,
) -> Loadout {
    Loadout {
        root_record_index: want.record_index,
        source_record_index: root.index,
        port_inventory_complete: node.issues().is_empty(),
        missing_vehicle_implementation: node.issues().iter().any(|issue| {
            matches!(
                issue,
                p4kx_assembly::LoadoutError::MissingVehicleImplementation { .. }
            )
        }),
        reportable_issues,
        entity_guid: root.guid,
        entity_kind: root.kind,
        issues,
        ports,
    }
}
