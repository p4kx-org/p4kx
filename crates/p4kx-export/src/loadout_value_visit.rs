// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::num::NonZeroUsize;

use p4kx_assembly::{EntityNode, LoadoutError, LoadoutRecordCache};
use p4kx_extraction::EvidenceStatus;

use super::read::{Query, ResolverInputs};
use super::scope::{self, Scope, VisitScope};
use super::visit::parallel;
use super::{
    Loadout, LoadoutOwnerKind, LoadoutOwnerSelection, LoadoutValueOwner, LoadoutValueSummary, roots,
};
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_projection::{CatalogProjection, CatalogTextRegistry};
use crate::catalog_queries::{CatalogRecordCoverage, DatasetAvailability};
use crate::loadout::alignment::direct::DirectAlignment;
use crate::loadout::ledger::MountFlagCapture;
use crate::loadout::resolution::{self, Wanted};
use crate::loadout_port::PortReader;
use crate::texts::{TextSources, Texts};
use crate::{CatalogError, ExportAccountingError, Kind};

pub(super) fn read<E: From<CatalogError>>(
    query: &Query<'_>,
    selection: LoadoutOwnerSelection<'_>,
    window: NonZeroUsize,
    survey: NonZeroUsize,
    mount_flags: MountFlagCapture,
    visit: impl FnMut(LoadoutValueOwner) -> Result<(), E>,
) -> Result<LoadoutValueSummary, E> {
    let (selected, records) = roots::value_scope(query, selection, survey)?;
    read_selected(query, selected, records, window, mount_flags, visit)
}

pub(super) fn read_ship(
    query: &Query<'_>,
    record_index: u32,
) -> Result<(Option<LoadoutValueOwner>, CatalogRecordCoverage), CatalogError> {
    let selected = VisitScope {
        owners: scope::read_ship(query.forge, record_index, query.cancel)?,
        missing_record_indices: Vec::new(),
    };
    let mut ship = None;
    let summary = read_selected(
        query,
        selected,
        ResolverInputs::visit_record_cache(query.forge),
        NonZeroUsize::MIN,
        MountFlagCapture::Normalized,
        |owner| {
            if ship.replace(owner).is_some() {
                return Err(ExportAccountingError::ConflictingSourceDatum.into());
            }
            Ok::<(), CatalogError>(())
        },
    )?;
    Ok((ship, summary.selection))
}

fn read_selected<'source, E: From<CatalogError>>(
    query: &Query<'source>,
    selected: VisitScope,
    records: LoadoutRecordCache<'source>,
    window: NonZeroUsize,
    mount_flags: MountFlagCapture,
    mut visit: impl FnMut(LoadoutValueOwner) -> Result<(), E>,
) -> Result<LoadoutValueSummary, E> {
    let VisitScope {
        owners: Scope { wanted, coverage },
        missing_record_indices,
    } = selected;
    let mut summary = LoadoutValueSummary {
        build: query.archive.build().cloned(),
        availability: DatasetAvailability::Absent,
        owner_count: wanted.len(),
        row_count: 0,
        selection: coverage,
        missing_record_indices,
        failed_roots: Vec::new(),
        owners_with_issues: 0,
        evidence: EvidenceStatus::Unassessed,
    };
    if !wanted.is_empty() {
        let locales = TextSources::read_languages(query.archive, &[])?;
        let texts = Texts::parse(&locales)?;
        let mut inputs =
            ResolverInputs::for_visit(query.archive, query.forge, records, query.cancel)?;
        inputs.mount_flags = mount_flags;
        let ordered = resolution::in_catalog_order(wanted.into_iter()).map(|(_, want)| want);
        parallel::ordered_windows(
            query,
            #[cfg(feature = "verification")]
            &inputs,
            ordered,
            window,
            |want| resolve(query, &inputs, &texts, want),
            |want, owner| {
                if owner.resolution_error.is_some() {
                    summary.failed_roots.push(want.record_index);
                }
                summary.owners_with_issues += usize::from(!owner.issues().is_empty());
                summary.row_count += usize::from(owner.row.is_some());
                visit(owner)
            },
            #[cfg(feature = "verification")]
            None,
        )?;
    }
    summary.availability = query.availability(summary.row_count);
    Ok(summary)
}

fn resolve(
    query: &Query<'_>,
    inputs: &ResolverInputs<'_>,
    texts: &Texts<'_>,
    want: Wanted,
) -> Result<LoadoutValueOwner, CatalogError> {
    resolve_with(query, inputs, want, |node| {
        let origins = query.entry.record_values(query.archive)?;
        let input = OriginalCatalogInput::new(query.forge, &origins);
        let registry = CatalogTextRegistry::default();
        let projection = CatalogProjection::new(texts, &input, &registry).for_kind(Kind::Loadouts);
        let mut alignment =
            inputs.configure_alignment(DirectAlignment::new(&projection, query.cancel));
        project(query, inputs, want, node, &input, &mut alignment)
    })
}

impl Query<'_> {
    pub(in super::super) fn resolve_value_owner(
        &self,
        want: Wanted,
        input: &OriginalCatalogInput<'_, '_>,
        alignment: &mut DirectAlignment<'_>,
    ) -> Result<LoadoutValueOwner, CatalogError> {
        let inputs = ResolverInputs::new(self.archive, self.forge)
            .with_record_cache(ResolverInputs::visit_record_cache(self.forge));
        resolve_aligned(self, &inputs, want, input, alignment)
    }
}

pub(super) fn resolve_aligned(
    query: &Query<'_>,
    inputs: &ResolverInputs<'_>,
    want: Wanted,
    input: &OriginalCatalogInput<'_, '_>,
    alignment: &mut DirectAlignment<'_>,
) -> Result<LoadoutValueOwner, CatalogError> {
    resolve_with(query, inputs, want, |node| {
        project(query, inputs, want, node, input, alignment)
    })
}

fn resolve_with(
    query: &Query<'_>,
    inputs: &ResolverInputs<'_>,
    want: Wanted,
    project: impl FnOnce(&EntityNode) -> Result<Loadout, CatalogError>,
) -> Result<LoadoutValueOwner, CatalogError> {
    let mut owner = LoadoutValueOwner {
        record_index: want.record_index,
        entity_guid: want.guid.get(),
        entity_kind: want.kind,
        row: None,
        resolution_error: None,
        evidence: EvidenceStatus::Unassessed,
        portless_issues: Vec::new(),
    };
    let node = match inputs.resolve_values(want, query.cancel)? {
        Ok(node) => node,
        Err(error) => {
            owner.resolution_error = Some(error);
            return Ok(owner);
        }
    };
    if want.kind == LoadoutOwnerKind::Item && node.ports().is_empty() {
        owner.portless_issues = node.issues().iter().map(LoadoutError::kind).collect();
        owner.portless_issues.sort_unstable();
        owner.portless_issues.dedup();
        return Ok(owner);
    }
    owner.row = Some(project(&node)?);
    Ok(owner)
}

fn project(
    query: &Query<'_>,
    inputs: &ResolverInputs<'_>,
    want: Wanted,
    node: &EntityNode,
    input: &OriginalCatalogInput<'_, '_>,
    alignment: &mut DirectAlignment<'_>,
) -> Result<Loadout, CatalogError> {
    let records = inputs
        .record_reader()
        .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
    let (ports, issues) = PortReader::values(
        node,
        input,
        records,
        alignment,
        inputs.mount_flags,
        query.cancel,
    )?;
    Ok(resolution::value_row(
        want,
        node,
        &input.origins().uses,
        ports,
        issues,
    ))
}
