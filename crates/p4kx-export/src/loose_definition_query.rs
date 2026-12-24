// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::UNIX_EPOCH;

use p4kx_extraction::{
    Archive, ArchiveWatch, Build, CancelToken, EvidenceStatus, FieldOrigin, ProvenanceMode,
    SourceInventory,
};

use super::ParsedCatalogQueries;
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_query_session;
use crate::catalog_read::loose_archive_path::Resolver;
use crate::catalog_read::loose_definition::Selection;
use crate::catalog_read::original::{
    EntryCapture, EntryReceipt, with_entry_capture_mode, with_entry_values,
};
use crate::catalog_table::{CatalogTable, DatasetAvailability};
use crate::export_archive_health;
use crate::export_entry_counts::ExportEntryCounts;
use crate::export_ledger::{ExportAccountingError, ExportLedger};
use crate::{CatalogError, CatalogOptions, ExportDiagnosticCode, Kind, export_health_entries};

#[cfg(test)]
#[path = "loose_definition_values_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "archive_definition_values_tests.rs"]
mod archive_tests;

/// A physical definition that could not be read, selected or projected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct LooseDefinitionFailure {
    /// Physical Archive Entry index, including undecidable GUID candidates.
    pub entry_index: u32,
    /// The observed failure of this document.
    pub code: ExportDiagnosticCode,
}

/// Selected original loose definitions without a source or coverage assessment.
#[derive(Debug)]
#[must_use]
#[non_exhaustive]
pub struct LooseDefinitionValues<Row> {
    /// The Build identified by the Archive, when available.
    pub build: Option<Build>,
    /// Availability of eligible physical Entries within the selection.
    pub availability: DatasetAvailability,
    /// Selected rows in physical Archive directory order, including duplicate GUIDs.
    pub rows: Vec<Row>,
    /// Observed failures in owner documents, including GUID selection candidates.
    pub failed_entries: Vec<LooseDefinitionFailure>,
    /// Field origins and selection completeness were skipped.
    pub evidence: EvidenceStatus,
}

/// Selected loose definitions with their canonical rows and physical source evidence.
#[derive(Debug)]
#[must_use]
#[non_exhaustive]
pub struct LooseDefinitionSnapshot<Row> {
    /// The Build identified by the Archive, when available.
    pub build: Option<Build>,
    /// Availability of eligible physical Entries within the selection.
    pub availability: DatasetAvailability,
    /// Selected rows in physical Archive directory order, including duplicate GUIDs.
    pub rows: Vec<Row>,
    /// The original directory coordinates used by the selection.
    pub directory: FieldOrigin,
    /// Required reads, projections and undecidable owner selection candidates.
    pub entries: ExportEntryCounts,
    /// Empty source inventory for this marker-only result.
    pub source_inventory: SourceInventory,
}

impl<Row> LooseDefinitionSnapshot<Row> {
    /// Whether the selected owner scope can prove that no matching rows were omitted.
    #[must_use]
    pub fn is_selection_complete(&self) -> bool {
        self.directory.source_set_complete()
            && self.entries.failed_required_reads == 0
            && self.entries.failed_projections == 0
            && self.entries.failed_selection_candidates == 0
    }
}

type ReadEntries<Row> = fn(
    &Archive,
    &EntryCapture<'_>,
    &mut ExportLedger,
    &CatalogOptions<'_>,
    Selection<'_>,
) -> Result<CatalogTable<Row>, CatalogError>;

type ResolvePaths<Row> = fn(
    &Archive,
    &EntryCapture<'_>,
    &mut ExportLedger,
    &CatalogOptions<'_>,
    &mut Resolver<'_, '_, '_>,
    Selection<'_>,
) -> Result<CatalogTable<Row>, CatalogError>;

pub(super) enum DefinitionRead<Row> {
    Entries(Kind, ReadEntries<Row>),
    Paths(Kind, ResolvePaths<Row>),
}

impl<Row> DefinitionRead<Row> {
    pub(super) fn read(
        &self,
        archive: &Archive,
        selection: Selection<'_>,
        cancel: Option<&CancelToken>,
    ) -> Result<LooseDefinitionSnapshot<Row>, CatalogError> {
        let (Self::Entries(kind, _) | Self::Paths(kind, _)) = self;
        read_with_provenance_mode(
            archive,
            selection,
            cancel,
            *kind,
            ProvenanceMode::MarkersOnly,
            |capture, ledger, options| self.rows(archive, capture, ledger, options, selection),
        )
    }

    pub(super) fn values(
        &self,
        archive: &Archive,
        selection: Selection<'_>,
        cancel: Option<&CancelToken>,
    ) -> Result<LooseDefinitionValues<Row>, CatalogError> {
        read_archive_values(archive, cancel, |capture, ledger, options| {
            self.rows(archive, capture, ledger, options, selection)
        })
    }

    fn rows(
        &self,
        archive: &Archive,
        capture: &EntryCapture<'_>,
        ledger: &mut ExportLedger,
        options: &CatalogOptions<'_>,
        selection: Selection<'_>,
    ) -> Result<CatalogTable<Row>, CatalogError> {
        match self {
            Self::Entries(_, read) => read(archive, capture, ledger, options, selection),
            Self::Paths(_, read) => {
                let mut paths = Resolver::new(archive, capture, options.cancel);
                read(archive, capture, ledger, options, &mut paths, selection)
            }
        }
    }
}

pub(super) fn read_values<Row>(
    parsed: &ParsedCatalogQueries<'_>,
    cancel: Option<&CancelToken>,
    read_rows: impl FnOnce(
        &Archive,
        &OriginalCatalogInput<'_, '_>,
        &EntryCapture<'_>,
        &mut ExportLedger,
        &CatalogOptions<'_>,
    ) -> Result<CatalogTable<Row>, CatalogError>,
) -> Result<LooseDefinitionValues<Row>, CatalogError> {
    parsed.project(cancel, |archive, entry, forge| {
        let origins = entry.record_values(archive)?;
        let original = OriginalCatalogInput::new(forge, &origins);
        let capture = EntryCapture::for_input(&original);
        let (table, ledger) = project(archive, cancel, |ledger, options| {
            read_rows(archive, &original, &capture, ledger, options)
        })?;
        finish_values(archive, table, ledger)
    })
}

pub(super) fn read_archive_values<Row>(
    archive: &Archive,
    cancel: Option<&CancelToken>,
    read_rows: impl FnOnce(
        &EntryCapture<'_>,
        &mut ExportLedger,
        &CatalogOptions<'_>,
    ) -> Result<CatalogTable<Row>, CatalogError>,
) -> Result<LooseDefinitionValues<Row>, CatalogError> {
    watched(archive, cancel, || {
        with_entry_values(archive, |capture| {
            let (table, ledger) = project(archive, cancel, |ledger, options| {
                read_rows(capture, ledger, options)
            })?;
            finish_values(archive, table, ledger)
        })
    })
}

fn finish_values<Row>(
    archive: &Archive,
    table: CatalogTable<Row>,
    ledger: ExportLedger,
) -> Result<LooseDefinitionValues<Row>, CatalogError> {
    // Each physical owner contributes at most one failure, in directory order.
    let mut failed_entries = Vec::new();
    for entry in ledger.entries {
        if !entry.disposition.failed() {
            continue;
        }
        let index = entry
            .entry_index
            .ok_or(ExportAccountingError::UnboundHealthSubject)?;
        failed_entries.push(LooseDefinitionFailure {
            entry_index: u32::try_from(index)
                .map_err(|_| ExportAccountingError::CounterOverflow)?,
            code: entry
                .diagnosis
                .code
                .ok_or(ExportAccountingError::UnobservedFailure)?,
        });
    }
    Ok(LooseDefinitionValues {
        build: archive.build().cloned(),
        availability: table.availability,
        rows: table.rows,
        failed_entries,
        evidence: EvidenceStatus::Unassessed,
    })
}

pub(super) fn project<Row>(
    archive: &Archive,
    cancel: Option<&CancelToken>,
    read_rows: impl FnOnce(
        &mut ExportLedger,
        &CatalogOptions<'_>,
    ) -> Result<CatalogTable<Row>, CatalogError>,
) -> Result<(CatalogTable<Row>, ExportLedger), CatalogError> {
    let mut ledger = ExportLedger {
        archive_inventory_problem: export_archive_health::inventory(archive),
        ..ExportLedger::default()
    };
    let mut options = CatalogOptions::new(UNIX_EPOCH);
    options.cancel = cancel;
    let table = read_rows(&mut ledger, &options)?;
    Ok((table, ledger))
}

pub(super) fn read_with_provenance_mode<Row>(
    archive: &Archive,
    selection: Selection<'_>,
    cancel: Option<&CancelToken>,
    kind: Kind,
    provenance_mode: ProvenanceMode,
    read_rows: impl FnOnce(
        &EntryCapture<'_>,
        &mut ExportLedger,
        &CatalogOptions<'_>,
    ) -> Result<CatalogTable<Row>, CatalogError>,
) -> Result<LooseDefinitionSnapshot<Row>, CatalogError> {
    watched(archive, cancel, || {
        with_entry_capture_mode(archive, provenance_mode, |capture| {
            let (table, ledger) = project(archive, cancel, |ledger, options| {
                read_rows(capture, ledger, options)
            })?;
            finish(archive, capture, selection, cancel, kind, table, ledger)
        })
    })
}

fn watched<T>(
    archive: &Archive,
    cancel: Option<&CancelToken>,
    read: impl FnOnce() -> Result<T, CatalogError>,
) -> Result<T, CatalogError> {
    catalog_query_session::checkpoint(cancel)?;
    let watch = ArchiveWatch::new(archive);
    watch.check()?;
    let snapshot = read();
    watch.check()?;
    catalog_query_session::checkpoint(cancel)?;
    snapshot
}

pub(super) fn finish<Row>(
    archive: &Archive,
    capture: &EntryCapture<'_>,
    selection: Selection<'_>,
    cancel: Option<&CancelToken>,
    kind: Kind,
    table: CatalogTable<Row>,
    ledger: ExportLedger,
) -> Result<LooseDefinitionSnapshot<Row>, CatalogError> {
    let directory = directory_origin(
        archive,
        capture,
        selection,
        ledger.archive_inventory_problem.is_none(),
    )?;
    let observed = export_health_entries::compile(ledger.entries)?;
    let entries = export_health_entries::counts(kind, &observed.sources)?;
    let source_inventory = capture
        .source_uses()
        .finish_with(|| catalog_query_session::checkpoint(cancel))?;
    Ok(LooseDefinitionSnapshot {
        build: archive.build().cloned(),
        availability: table.availability,
        rows: table.rows,
        directory,
        entries,
        source_inventory,
    })
}

fn directory_origin(
    archive: &Archive,
    capture: &EntryCapture<'_>,
    selection: Selection<'_>,
    inventory_complete: bool,
) -> Result<FieldOrigin, CatalogError> {
    let registry = capture.source_uses();
    let proof = if matches!(selection, Selection::EntryIndex(_)) {
        if let [entry] = selection.entries(archive) {
            let receipt = EntryReceipt::outer(capture, archive, entry)?;
            let reference = receipt.physical_reference(capture)?;
            let (uses, complete) = reference.contributions();
            return Ok(registry.origin(uses, complete));
        }
        registry.observe_root_directory_entry_count(archive)?
    } else {
        registry.observe_root_directory_paths(archive)?
    };
    Ok(registry.origin(proof.as_slice(), proof.is_some() && inventory_complete))
}
