// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, CancelToken, DataForge};

use super::{
    admission,
    ancestor_resolution::AncestorFacts,
    project,
    scoped::{DocumentCallback, placement_targets},
};
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_queries::CatalogRecordCoverage;
use crate::catalog_queries::loot::{
    LootContainer, LootContainerCoverage, LootDocumentAdmission, LootReadIssues, entry_counts,
};
use crate::catalog_query_session::checkpoint;
use crate::catalog_read::original::EntryCapture;
use crate::export_entry_counts::ExportEntryCounts;
use crate::loot_walk::{self, DocumentVisit};
use crate::starmap_containers::Placements;
use crate::starmap_index::Index;
use crate::starmap_parse::PlacementSurvey;
use crate::{CatalogError, Kind, StarmapTraversalBudget};

pub(crate) struct ContainerList {
    pub(crate) rows: Vec<LootContainer>,
    pub(crate) coverage: LootContainerCoverage,
    pub(crate) issues: LootReadIssues,
}

impl ContainerList {
    fn new(paths: &admission::RecordPaths) -> Self {
        Self {
            rows: Vec::new(),
            coverage: initial_coverage(paths.status),
            issues: LootReadIssues {
                unreadable_admission: paths.first_unreadable,
                ..LootReadIssues::default()
            },
        }
    }
}

pub(crate) fn read_all<'source>(
    archive: &Archive,
    forge: &'source DataForge<'source>,
    input: &OriginalCatalogInput<'_, 'source>,
    budget: StarmapTraversalBudget,
    cancel: Option<&CancelToken>,
) -> Result<ContainerList, CatalogError> {
    let paths = admission::scan(forge, input.origins(), None, cancel)?;
    let mut result = ContainerList::new(&paths);
    if paths.status != LootDocumentAdmission::Selected {
        return Ok(result);
    }
    let coverage = &mut result.coverage;
    let capture = EntryCapture::for_input(input);
    let targets = placement_targets(forge, None, &mut coverage.selection, cancel)?;
    checkpoint(cancel)?;
    let index = Index::new(archive);
    let placements =
        Placements::read_for_objects(archive, &index, cancel, budget, &capture, &targets)?;
    result.issues.interrupted_placements = placements.placement_routes_incomplete;
    let mut walked = loot_walk::visit_documents(
        archive,
        &index,
        placements.opened.iter().map(|seed| seed.entry),
        cancel,
        &capture,
        None::<DocumentVisit<DocumentCallback>>,
    )?;
    coverage.visited_containers = walked.summaries.len();
    let facts = AncestorFacts::read(
        forge,
        input,
        placements.opened.iter().filter_map(|seed| seed.under),
        &placements,
        None,
        cancel,
    )?;
    let projected = project(
        archive,
        &index,
        &placements.opened,
        &facts.objects(),
        cancel,
        &capture,
        &walked.summaries,
    )?;
    checkpoint(cancel)?;
    coverage.ancestors = facts.coverage;
    coverage.unreadable_containers = projected.unreadable.len();
    coverage.ambiguous_documents = projected.several.len();
    walked.ledger.merge(projected.ledger);
    if input.collects_evidence() {
        coverage.links_complete = walked.routes_complete;
        coverage.placements_complete = placements
            .loot_survey
            .as_ref()
            .is_some_and(PlacementSurvey::is_complete);
        coverage.placement_entries = entry_counts(placements.ledger.entries, Kind::StarmapObjects)?;
        coverage.loot_entries = entry_counts(walked.ledger.entries, Kind::LootContainers)?;
    } else {
        result.issues.retain_failures(placements.ledger.entries)?;
        result.issues.retain_failures(walked.ledger.entries)?;
    }
    result.rows = projected.containers;
    Ok(result)
}

fn initial_coverage(admission: LootDocumentAdmission) -> LootContainerCoverage {
    LootContainerCoverage {
        admission,
        placements_complete: false,
        links_complete: false,
        selection: CatalogRecordCoverage::default(),
        ancestors: CatalogRecordCoverage::default(),
        placement_entries: ExportEntryCounts::default(),
        loot_entries: ExportEntryCounts::default(),
        visited_containers: 0,
        unreadable_containers: 0,
        ambiguous_documents: 0,
    }
}
