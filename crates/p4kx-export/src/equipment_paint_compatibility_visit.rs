// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, Build, CancelToken, DataForgeEntry, FieldOrigin, SourceInventory};

use super::super::EquipmentDependencyCoverage;
use super::{ObservedPaintFleet, Paint, PaintLinkSelection, owners};
use crate::CatalogError;
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordCoverage, CatalogRecordSelection,
    DatasetAvailability, ParsedCatalogQueries,
};
use crate::catalog_query_session::checkpoint;
use crate::guid_text::CatalogGuid;
use crate::item::paint_input::OwnerScope;
use crate::paint::{PaintCandidate, ProjectedPaint};

/// One canonical Paint compatibility row with its physical owner positions.
#[derive(Debug)]
pub struct PaintCompatibilityRow<'row> {
    record_index: u32,
    projected: &'row ProjectedPaint,
}

impl<'row> PaintCompatibilityRow<'row> {
    /// Returns the original Paint Record index in the queried Build.
    #[must_use]
    pub const fn record_index(&self) -> u32 {
        self.record_index
    }

    /// Borrows the canonical Paint row and its field origins.
    #[must_use]
    pub const fn paint(&self) -> &'row Paint {
        &self.projected.row
    }

    /// Returns physical Ship Record indices in the order of the row's Ship GUIDs.
    pub fn ship_record_indices(&self) -> impl ExactSizeIterator<Item = u32> + '_ {
        self.projected.owners.iter().map(|owner| owner.record_index)
    }
}

/// Coverage and original source inventory for a completed Paint compatibility visit.
#[derive(Debug)]
#[must_use]
#[non_exhaustive]
pub struct PaintCompatibilityVisitSummary {
    /// Identified Build of the original Archive.
    pub build: Option<Build>,
    /// Whether a Paint was observed within the requested Record scope.
    pub availability: DatasetAvailability,
    /// Number of physical Paint rows passed to the visitor.
    pub row_count: usize,
    /// Selection evidence for the original Paint owners.
    pub paint_inputs: FieldOrigin,
    /// Read coverage for the requested Paint owner scope.
    pub paint_records: CatalogRecordCoverage,
    /// Read coverage for the consulted Ship Records, if a fleet was needed.
    pub ship_records: Option<CatalogRecordCoverage>,
    /// Vehicle dependencies, if a fleet was needed.
    pub vehicle_dependencies: Option<EquipmentDependencyCoverage>,
    /// Original Tag taxonomy evidence, if compatibility was evaluated.
    pub tag_inputs: Option<FieldOrigin>,
    /// Empty source inventory for this marker-only result.
    pub source_inventory: SourceInventory,
    fleet_complete: bool,
}

impl PaintCompatibilityVisitSummary {
    /// Reports whether all consulted inputs establish the requested scope.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.paint_inputs.source_set_complete() && self.fleet_complete
    }
}

/// Visits canonical Paint compatibility in GUID and physical Record order.
///
/// Stage consumer updates until the call returns and its coverage is complete.
///
/// # Errors
/// Returns Archive, source-accounting, cancellation or visitor errors.
pub fn visit_paint_compatibility<E: From<CatalogError>>(
    archive: &Archive,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    visit: impl FnMut(PaintCompatibilityRow<'_>) -> Result<(), E>,
) -> Result<PaintCompatibilityVisitSummary, E> {
    CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), cancel)?
        .visit_paint_compatibility(selection, cancel, visit)
}

/// Visits canonical Paint compatibility using a decoded Entry from the same Archive.
///
/// # Errors
/// Returns the errors of `visit_paint_compatibility` or a source-origin mismatch.
pub fn visit_paint_compatibility_from<E: From<CatalogError>>(
    archive: &Archive,
    entry: &DataForgeEntry,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    visit: impl FnMut(PaintCompatibilityRow<'_>) -> Result<(), E>,
) -> Result<PaintCompatibilityVisitSummary, E> {
    CatalogQuerySession::from_entry(
        archive,
        entry,
        CatalogLanguageSelection::Selected(&[]),
        cancel,
    )?
    .visit_paint_compatibility(selection, cancel, visit)
}

impl CatalogQuerySession<'_> {
    /// Visits selected Paint compatibility with the session's provenance mode.
    ///
    /// # Errors
    /// Returns the errors of `visit_paint_compatibility`.
    pub fn visit_paint_compatibility<E: From<CatalogError>>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        visit: impl FnMut(PaintCompatibilityRow<'_>) -> Result<(), E>,
    ) -> Result<PaintCompatibilityVisitSummary, E> {
        self.parsed(cancel)?
            .visit_paint_compatibility(selection, cancel, visit)
    }
}

impl ParsedCatalogQueries<'_> {
    /// Visits selected Paint compatibility in the already parsed DataForge.
    ///
    /// # Errors
    /// Returns the errors of `visit_paint_compatibility`.
    pub fn visit_paint_compatibility<E: From<CatalogError>>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        visit: impl FnMut(PaintCompatibilityRow<'_>) -> Result<(), E>,
    ) -> Result<PaintCompatibilityVisitSummary, E> {
        self.visit_paint_links(PaintLinkSelection::Paints(selection), cancel, visit)
    }
}

pub(super) fn visit_scope<'source, E: From<CatalogError>>(
    archive: &'source Archive,
    input: &'source OriginalCatalogInput<'source, 'source>,
    selection: PaintLinkSelection,
    cancel: Option<&CancelToken>,
    mut visit: impl FnMut(PaintCompatibilityRow<'_>) -> Result<(), E>,
) -> Result<PaintCompatibilityVisitSummary, E> {
    let owners::Survey {
        mut candidates,
        origin: paint_inputs,
        records: paint_records,
    } = owners::read(input, selection.owners(), OwnerScope::Observed, cancel)?;
    candidates.retain(|owner| selection.selects_appearance(owner.inputs.appearance.as_deref()));
    let mut row_count = 0;
    let fleet = if candidates.is_empty() {
        None
    } else {
        let paints = ordered_candidates(&mut candidates)?;
        let fleet = ObservedPaintFleet::read(archive, input, cancel)?;
        fleet.visit(&paints, cancel, |record_index, projected| {
            let row = PaintCompatibilityRow {
                record_index,
                projected,
            };
            if matches!(selection, PaintLinkSelection::Vehicle(_)) && !selection.matches(&row) {
                return Ok(());
            }
            row_count += 1;
            visit(row)
        })?;
        Some(fleet)
    };
    let fleet_complete = fleet.as_ref().is_none_or(|fleet| fleet.complete);
    let availability = if row_count > 0 {
        DatasetAvailability::Available
    } else if paint_inputs.source_set_complete() && fleet_complete {
        DatasetAvailability::Absent
    } else {
        DatasetAvailability::Unavailable
    };
    let (ship_records, vehicle_dependencies, tag_inputs) = match fleet {
        Some(fleet) => (
            Some(fleet.records),
            Some(fleet.dependencies),
            Some(fleet.tag_inputs),
        ),
        None => (None, None, None),
    };
    checkpoint(cancel)?;
    Ok(PaintCompatibilityVisitSummary {
        build: archive.build().cloned(),
        availability,
        row_count,
        paint_inputs,
        paint_records,
        ship_records,
        vehicle_dependencies,
        tag_inputs,
        source_inventory: input.origins().uses.finish_with(|| checkpoint(cancel))?,
        fleet_complete,
    })
}

fn ordered_candidates<'owner, 'source>(
    candidates: &'owner mut [owners::Owner<'source>],
) -> Result<Vec<PaintCandidate<'owner, 'source>>, CatalogError> {
    candidates.sort_by_cached_key(|owner| {
        (
            owner.inputs.guid.value().copied().map(CatalogGuid::text),
            owner.index,
        )
    });
    candidates
        .iter()
        .map(|owner| {
            PaintCandidate::from_authored(
                owner.index,
                &owner.inputs.guid,
                &owner.inputs.tags,
                &owner.inputs.required_tags,
            )
            .map(|candidate| {
                candidate
                    .with_compatibility_origin(&owner.inputs.origin)
                    .with_appearance(owner.inputs.appearance.as_ref())
            })
        })
        .collect()
}
