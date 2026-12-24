// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, CancelToken, DataForge, EvidenceStatus};

use super::{
    LootDocumentAdmission, LootDocumentCoverage, LootDocumentQuery, LootDocumentReachability,
    LootDocumentSelection, LootDocumentSnapshot,
};
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_queries::DatasetAvailability;
use crate::catalog_queries::loot::{self, LootDocumentValues, LootReadIssues};
use crate::catalog_query_session::{CatalogQuerySource, checkpoint};
use crate::catalog_read::original::EntryCapture;
use crate::export_entry_counts::ExportEntryCounts;
use crate::export_entry_ledger::ArchiveEntryObservation;
use crate::loot_containers::admission::{self, RecordPaths};
use crate::loot_entxml::documents::LootEntityContainerDocument;
use crate::loot_walk::{self, DocumentVisit, SelectedDocument};
use crate::starmap_containers::{PlacementScope, Placements};
use crate::starmap_index::Index;
use crate::starmap_parse::PlacementSurvey;
use crate::{CatalogError, ExportAccountingError, Kind};

pub(super) fn run(
    archive: &Archive,
    entry: CatalogQuerySource<'_>,
    forge: &DataForge<'_>,
    query: LootDocumentQuery<'_>,
    cancel: Option<&CancelToken>,
) -> Result<LootDocumentSnapshot, CatalogError> {
    let origins = entry.records(archive)?;
    let original = OriginalCatalogInput::new(forge, &origins);
    let admission = admission::scan(forge, &origins, query.catalog_filter, cancel)?;
    read(
        archive,
        query,
        admission,
        cancel,
        &EntryCapture::for_input(&original),
    )
}

pub(in super::super) fn values(
    archive: &Archive,
    entry: CatalogQuerySource<'_>,
    forge: &DataForge<'_>,
    query: LootDocumentQuery<'_>,
    cancel: Option<&CancelToken>,
) -> Result<LootDocumentValues, CatalogError> {
    let origins = entry.record_values(archive)?;
    let input = OriginalCatalogInput::new(forge, &origins);
    let admission = admission::scan(forge, &origins, query.catalog_filter, cancel)?;
    let mut result = LootDocumentValues {
        build: archive.build().cloned(),
        selection: query.selection,
        admission_record: admission.record,
        rows: Vec::new(),
        visited_loot_containers: 0,
        reached_container: false,
        issues: LootReadIssues {
            unreadable_admission: admission.first_unreadable,
            ..LootReadIssues::default()
        },
        evidence: EvidenceStatus::Unassessed,
    };
    if admission.status == LootDocumentAdmission::Selected {
        result.rows = read_selected(
            archive,
            query,
            cancel,
            &EntryCapture::for_input(&input),
            Inspection::Values(&mut result),
        )?;
    }
    checkpoint(cancel)?;
    Ok(result)
}

fn read(
    archive: &Archive,
    query: LootDocumentQuery<'_>,
    admission: RecordPaths,
    cancel: Option<&CancelToken>,
    capture: &EntryCapture<'_>,
) -> Result<LootDocumentSnapshot, CatalogError> {
    let directory_complete = archive.root_directory_entry_count().is_some()
        && crate::export_archive_health::inventory(archive).is_none();
    let mut coverage = LootDocumentCoverage {
        directory_complete,
        admission: admission.status,
        admission_record: admission.record,
        reachability: reachability(
            query.selection,
            false,
            admission.status == LootDocumentAdmission::Absent,
        ),
        placements_complete: false,
        documents_complete: admission.status == LootDocumentAdmission::Absent,
        visited_loot_containers: 0,
        placement_entries: ExportEntryCounts::default(),
        loot_entries: ExportEntryCounts::default(),
    };
    let rows = if coverage.admission == LootDocumentAdmission::Selected {
        read_selected(
            archive,
            query,
            cancel,
            capture,
            Inspection::Checked(&mut coverage),
        )?
    } else {
        Vec::new()
    };
    let availability = if !rows.is_empty() {
        DatasetAvailability::Available
    } else if coverage.documents_complete {
        DatasetAvailability::Absent
    } else {
        DatasetAvailability::Unavailable
    };
    checkpoint(cancel)?;
    let source_inventory = capture.source_uses().finish_with(|| checkpoint(cancel))?;
    Ok(LootDocumentSnapshot {
        build: archive.build().cloned(),
        selection: query.selection,
        availability,
        rows,
        coverage,
        source_inventory,
    })
}

enum Inspection<'read> {
    Checked(&'read mut LootDocumentCoverage),
    Values(&'read mut LootDocumentValues),
}

fn read_selected(
    archive: &Archive,
    query: LootDocumentQuery<'_>,
    cancel: Option<&CancelToken>,
    capture: &EntryCapture<'_>,
    mut inspection: Inspection<'_>,
) -> Result<Vec<LootEntityContainerDocument>, CatalogError> {
    let selected = match selection(archive, query.selection)? {
        Selection::All => None,
        Selection::Physical(document) => Some(document),
        Selection::Missing => {
            if let Inspection::Checked(coverage) = inspection {
                let observed_count = capture
                    .source_uses()
                    .observe_root_directory_entry_count(archive)?
                    .is_some();
                coverage.documents_complete = observed_count && coverage.directory_complete;
                coverage.reachability =
                    reachability(query.selection, false, coverage.documents_complete);
            }
            return Ok(Vec::new());
        }
    };
    checkpoint(cancel)?;
    let index = Index::new(archive);
    let placements = Placements::read_loot_seeds(
        archive,
        &index,
        cancel,
        query.placement_budget,
        capture,
        PlacementScope::RecordSelection,
    )?;
    inspection.placements(
        placements.loot_survey.as_ref(),
        placements.placement_routes_incomplete,
        placements.ledger.entries,
    )?;
    let mut rows = Vec::new();
    let walked = loot_walk::visit_documents(
        archive,
        &index,
        placements.opened.iter().map(|seed| seed.entry),
        cancel,
        capture,
        Some(DocumentVisit {
            selected,
            visit: |entry, document: LootEntityContainerDocument| {
                rows.push(((entry, document.physical_index()?), document));
                Ok(())
            },
        }),
    )?;
    inspection.finish(query.selection, walked)?;
    rows.sort_unstable_by_key(|(key, _)| *key);
    Ok(rows.into_iter().map(|(_, row)| row).collect())
}

impl Inspection<'_> {
    fn placements(
        &mut self,
        survey: Option<&PlacementSurvey>,
        interrupted: bool,
        entries: Vec<ArchiveEntryObservation>,
    ) -> Result<(), CatalogError> {
        match self {
            Self::Values(values) => {
                values.issues.interrupted_placements = interrupted;
                values.issues.retain_failures(entries)?;
            }
            Self::Checked(coverage) => {
                coverage.placement_entries = loot::entry_counts(entries, Kind::StarmapObjects)?;
                coverage.placements_complete = coverage.directory_complete
                    && survey.is_some_and(PlacementSurvey::is_complete)
                    && loot::entries_complete(coverage.placement_entries);
            }
        }
        Ok(())
    }

    fn finish(
        self,
        selection: LootDocumentSelection,
        walked: loot_walk::Walked,
    ) -> Result<(), CatalogError> {
        match self {
            Self::Values(values) => {
                values.visited_loot_containers = walked.summaries.len();
                values.reached_container = walked.found_owner;
                values.issues.retain_failures(walked.ledger.entries)?;
            }
            Self::Checked(coverage) => {
                coverage.visited_loot_containers = walked.summaries.len();
                coverage.loot_entries =
                    loot::entry_counts(walked.ledger.entries, Kind::LootContainers)?;
                let exhausted = coverage.placements_complete
                    && walked.routes_complete
                    && loot::entries_complete(coverage.loot_entries);
                coverage.reachability = reachability(selection, walked.found_owner, exhausted);
                coverage.documents_complete =
                    walked.documents_complete && (walked.found_owner || exhausted);
            }
        }
        Ok(())
    }
}

enum Selection {
    All,
    Physical(SelectedDocument),
    Missing,
}

fn selection(
    archive: &Archive,
    selection: LootDocumentSelection,
) -> Result<Selection, CatalogError> {
    let (outer, nested) = match selection {
        LootDocumentSelection::All => return Ok(Selection::All),
        LootDocumentSelection::Container {
            container_entry_index,
        } => (container_entry_index, None),
        LootDocumentSelection::Document {
            container_entry_index,
            document_entry_index,
        } => (container_entry_index, Some(document_entry_index)),
    };
    let outer = usize::try_from(outer).map_err(|_| ExportAccountingError::CounterOverflow)?;
    let document = nested
        .map(usize::try_from)
        .transpose()
        .map_err(|_| ExportAccountingError::CounterOverflow)?;
    let Some(entry) = archive.entries().get(outer) else {
        return Ok(Selection::Missing);
    };
    if entry.index() != outer {
        return Err(ExportAccountingError::ConflictingSourceDatum.into());
    }
    Ok(Selection::Physical(SelectedDocument {
        container_position: outer,
        entity_index: document,
    }))
}

const fn reachability(
    selection: LootDocumentSelection,
    reached: bool,
    exhausted: bool,
) -> LootDocumentReachability {
    if matches!(selection, LootDocumentSelection::All) {
        LootDocumentReachability::Enumeration
    } else if reached {
        LootDocumentReachability::Reached
    } else if exhausted {
        LootDocumentReachability::NotReached
    } else {
        LootDocumentReachability::Unavailable
    }
}
