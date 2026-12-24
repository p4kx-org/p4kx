// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;

use p4kx_extraction::{Archive, CancelToken, DataForge, ProvenanceMode, Record, TreeBuilder};

use super::projection::{OwnerData, Projection};
use super::{ContractLocationBatch, ContractLocationSelection, ContractLocationVisitSummary};
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_queries::unlocalized_record_query::plan;
use crate::catalog_queries::{
    CatalogRecordCoverage, CatalogRecordSelection, DatasetAvailability, LocationQuery,
    ParsedCatalogQueries, mission_definitions,
};
use crate::catalog_query_session::{self, CatalogQuerySource};
use crate::guid_text::{CatalogGuid, GuidText};
use crate::template_tag_cache::{DeferredTemplateTags, OwnerTags};
use crate::{CatalogError, CatalogReadFailure, Kind};

#[path = "contract_location_query_values.rs"]
mod values;

const FAMILIES: [Kind; 3] = [
    Kind::Contracts,
    Kind::ContractTemplates,
    Kind::MissionBrokerEntries,
];

pub(super) fn selected<'source, P: Projection<'source>>(
    archive: &Archive,
    entry: CatalogQuerySource<'_>,
    forge: &'source DataForge<'source>,
    selection: ContractLocationSelection,
    cancel: Option<&CancelToken>,
) -> Result<P, CatalogError> {
    let admission = Admission::new(forge.record(selection.owner));
    isolated::<P>(
        archive,
        entry,
        forge,
        selection,
        admission,
        availability(forge, ContractLocationBatch::All),
        cancel,
    )
    .map(|delivery| delivery.snapshot)
}

fn availability(forge: &DataForge<'_>, batch: ContractLocationBatch<'_>) -> DatasetAvailability {
    let families: &[Kind] = match batch {
        ContractLocationBatch::CatalogTemplates => &[Kind::ContractTemplates],
        ContractLocationBatch::All | ContractLocationBatch::Selected(_) => &FAMILIES,
    };
    DatasetAvailability::from_source_declarations(forge, |name| {
        families.iter().any(|kind| kind.records().type_name == name)
    })
}

struct Delivery<Snapshot> {
    snapshot: Snapshot,
    row_count: usize,
    occurrence_count: usize,
    tag_ancestry_surveyed: bool,
}

fn isolated<'source, P: Projection<'source>>(
    archive: &Archive,
    entry: CatalogQuerySource<'_>,
    forge: &'source DataForge<'source>,
    selection: ContractLocationSelection,
    admission: Admission<'source>,
    availability: DatasetAvailability,
    cancel: Option<&CancelToken>,
) -> Result<Delivery<P>, CatalogError> {
    let origins = P::origins(entry, archive)?;
    let input = OriginalCatalogInput::new(forge, &origins);
    Reader::new(archive, forge, &input, availability, cancel).read(admission, selection)
}

struct Admission<'source> {
    owner: Option<(Record<'source>, Kind)>,
    coverage: CatalogRecordCoverage,
}

impl<'source> Admission<'source> {
    fn new(record: Option<Record<'source>>) -> Self {
        let mut coverage = CatalogRecordCoverage::default();
        let owner = record
            .and_then(|record| selected_kind(&record, &mut coverage).map(|kind| (record, kind)));
        Self { owner, coverage }
    }

    fn catalog_template(record: Record<'source>) -> Self {
        let mut coverage = CatalogRecordCoverage::default();
        let kind = Kind::ContractTemplates;
        let owner =
            mission_definitions::admits(&record, kind, CatalogRecordSelection::All, &mut coverage)
                .then_some((record, kind));
        Self { owner, coverage }
    }
}

struct Reader<'context, 'source> {
    archive: &'context Archive,
    input: &'context OriginalCatalogInput<'context, 'source>,
    tags: DeferredTemplateTags<'context, 'source>,
    availability: DatasetAvailability,
    trees: TreeBuilder<'source>,
    cancel: Option<&'context CancelToken>,
}

impl<'context, 'source> Reader<'context, 'source> {
    fn new(
        archive: &'context Archive,
        forge: &'source DataForge<'source>,
        input: &'context OriginalCatalogInput<'context, 'source>,
        availability: DatasetAvailability,
        cancel: Option<&'context CancelToken>,
    ) -> Self {
        Self {
            archive,
            input,
            tags: DeferredTemplateTags::new(forge, input, cancel),
            availability,
            trees: TreeBuilder::new(),
            cancel,
        }
    }

    fn read<P: Projection<'source>>(
        &mut self,
        admission: Admission<'source>,
        selection: ContractLocationSelection,
    ) -> Result<Delivery<P>, CatalogError> {
        let Admission {
            owner,
            mut coverage,
        } = admission;
        let tags = OwnerTags::new(&self.tags);
        let mut result = Content {
            rows: BTreeMap::new(),
            occurrences: Vec::new(),
            failures: Vec::new(),
        };
        let mut owner_guid = None;
        if let Some((record, kind)) = owner {
            owner_guid = Some(CatalogGuid(record.guid()));
            if let Some(owner) = plan::read_owner(&mut self.trees, &record, &mut coverage)? {
                values::read::<P>(
                    &owner,
                    kind,
                    self.input,
                    &tags,
                    selection.content,
                    &mut result,
                    self.cancel,
                )?;
                if self.input.collects_evidence() && !result.failures.is_empty() {
                    coverage.incomplete_fields.push(record.index());
                }
            }
        }
        let surveyed = tags.failures();
        if let Some(failures) = surveyed {
            result.failures.extend_from_slice(failures);
        }
        result.occurrences.sort_unstable_by_key(P::ordinal);
        let data = OwnerData {
            build: self.archive.build().cloned(),
            availability: self.availability,
            record_index: selection.owner,
            owner_guid,
            rows: result.rows.into_values().collect(),
            occurrences: result.occurrences,
            coverage,
            failures: result.failures,
            tag_ancestry_surveyed: surveyed.is_some(),
        };
        Ok(Delivery {
            row_count: data.rows.len(),
            occurrence_count: data.occurrences.len(),
            tag_ancestry_surveyed: data.tag_ancestry_surveyed,
            snapshot: P::finish(data, &self.input.origins().uses, self.cancel)?,
        })
    }
}

pub(super) fn visit<'source, P: Projection<'source>, E: From<CatalogError>>(
    parsed: &ParsedCatalogQueries<'_>,
    archive: &Archive,
    entry: CatalogQuerySource<'_>,
    forge: &'source DataForge<'source>,
    batch: ContractLocationBatch<'_>,
    cancel: Option<&CancelToken>,
    mut visit: impl FnMut(&P) -> Result<(), E>,
) -> Result<ContractLocationVisitSummary, E> {
    let origins = P::origins(entry, archive)?;
    let input = OriginalCatalogInput::new(forge, &origins);
    let availability = availability(forge, batch);
    let mut reader = Reader::new(archive, forge, &input, availability, cancel);
    let mut summary = ContractLocationVisitSummary {
        build: archive.build().cloned(),
        availability: reader.availability,
        owner_count: 0,
        row_count: 0,
        occurrence_count: 0,
        tag_demand_count: 0,
    };
    let deliver =
        |selection: ContractLocationSelection, admission: Admission<'source>| -> Result<(), E> {
            // A full evidence inventory belongs exclusively to its original owner.
            let row = if origins.uses.provenance_mode() == ProvenanceMode::MarkersOnly {
                reader.read::<P>(admission, selection)?
            } else {
                isolated(
                    archive,
                    entry,
                    forge,
                    selection,
                    admission,
                    availability,
                    cancel,
                )?
            };
            parsed.check_archive()?;
            visit(&row.snapshot)?;
            parsed.check_archive()?;
            catalog_query_session::checkpoint(cancel)?;
            summary.owner_count += 1;
            summary.row_count += row.row_count;
            summary.occurrence_count += row.occurrence_count;
            summary.tag_demand_count += usize::from(row.tag_ancestry_surveyed);
            Ok(())
        };
    visit_owners(forge, batch, cancel, deliver)?;
    Ok(summary)
}

fn visit_owners<'source, E: From<CatalogError>>(
    forge: &'source DataForge<'source>,
    batch: ContractLocationBatch<'_>,
    cancel: Option<&CancelToken>,
    mut deliver: impl FnMut(ContractLocationSelection, Admission<'source>) -> Result<(), E>,
) -> Result<(), E> {
    match batch {
        ContractLocationBatch::All | ContractLocationBatch::CatalogTemplates => {
            for record in forge.records() {
                catalog_query_session::checkpoint(cancel)?;
                let admission = if matches!(batch, ContractLocationBatch::CatalogTemplates) {
                    Admission::catalog_template(record)
                } else {
                    Admission::new(Some(record))
                };
                if admission.owner.is_some() || !admission.coverage.unreadable_headers.is_empty() {
                    deliver(ContractLocationSelection::owner(record.index()), admission)?;
                }
            }
        }
        ContractLocationBatch::Selected(selections) => {
            for &selection in selections {
                catalog_query_session::checkpoint(cancel)?;
                deliver(selection, Admission::new(forge.record(selection.owner)))?;
            }
        }
    }
    Ok(())
}

fn selected_kind(record: &Record<'_>, coverage: &mut CatalogRecordCoverage) -> Option<Kind> {
    let Ok(name) = record.type_name() else {
        if record.record_path().map_or(true, |path| {
            FAMILIES
                .iter()
                .any(|kind| kind.records().matches_path(path))
        }) {
            coverage.unreadable_headers.push(record.index());
        }
        return None;
    };
    let kind = FAMILIES
        .into_iter()
        .find(|kind| kind.records().type_name == name)?;
    plan::rule_allows(record, kind.records(), coverage).then_some(kind)
}

struct Content<'source, Occurrence> {
    rows: BTreeMap<GuidText, LocationQuery>,
    occurrences: Vec<Occurrence>,
    failures: Vec<CatalogReadFailure<'source>>,
}
