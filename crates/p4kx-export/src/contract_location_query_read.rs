// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;

use p4kx_extraction::{Archive, CancelToken, DataForge, Record, TreeBuilder};

use super::{ContractLocationOccurrence, ContractLocationSelection, ContractLocationSnapshot};
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_queries::unlocalized_record_query::plan::{read_owner, rule_allows};
use crate::catalog_queries::{CatalogRecordCoverage, DatasetAvailability, LocationQuery};
use crate::catalog_query_session::{CatalogQuerySource, checkpoint};
use crate::guid_text::{CatalogGuid, GuidText};
use crate::template_tag_cache::DeferredTemplateTags;
use crate::{CatalogError, CatalogReadFailure, Kind};

#[path = "contract_location_query_values.rs"]
mod values;

const FAMILIES: [Kind; 3] = [
    Kind::Contracts,
    Kind::ContractTemplates,
    Kind::MissionBrokerEntries,
];

pub(super) fn selected<'source>(
    archive: &Archive,
    entry: CatalogQuerySource<'_>,
    forge: &'source DataForge<'source>,
    selection: ContractLocationSelection,
    cancel: Option<&CancelToken>,
) -> Result<ContractLocationSnapshot<'source>, CatalogError> {
    let origins = entry.records(archive)?;
    let input = OriginalCatalogInput::new(forge, &origins);
    let tags = DeferredTemplateTags::new(forge, &input, cancel);
    let mut coverage = CatalogRecordCoverage::default();
    let mut result = Content::default();
    let mut owner_guid = None;
    if let Some(record) = forge.record(selection.owner)
        && let Some(kind) = selected_kind(&record, &mut coverage)
    {
        owner_guid = Some(CatalogGuid(record.guid()));
        if let Some(owner) = read_owner(&mut TreeBuilder::new(), &record, &mut coverage)? {
            values::read(
                &owner,
                kind,
                &input,
                &tags,
                selection.content,
                &mut result,
                cancel,
            )?;
            if !result.failures.is_empty() {
                coverage.incomplete_fields.push(record.index());
            }
        }
    }
    let tag_ancestry_surveyed = tags.was_read();
    result.failures.extend(tags.into_failures());
    result
        .occurrences
        .sort_unstable_by_key(|row| row.value_ordinal);
    let source_inventory = origins.uses.finish_with(|| checkpoint(cancel))?;
    checkpoint(cancel)?;
    Ok(ContractLocationSnapshot {
        build: archive.build().cloned(),
        availability: DatasetAvailability::from_source_declarations(forge, |name| {
            FAMILIES.iter().any(|kind| kind.records().type_name == name)
        }),
        record_index: selection.owner,
        owner_guid,
        rows: result.rows.into_values().collect(),
        occurrences: result.occurrences,
        coverage,
        failures: result.failures,
        tag_ancestry_surveyed,
        source_inventory,
    })
}

fn selected_kind(record: &Record<'_>, coverage: &mut CatalogRecordCoverage) -> Option<Kind> {
    let kind = match record.type_name() {
        Ok(name) => FAMILIES
            .into_iter()
            .find(|kind| kind.records().type_name == name)?,
        Err(_) => {
            if record.record_path().map_or(true, |path| {
                FAMILIES
                    .iter()
                    .any(|kind| kind.records().matches_path(path))
            }) {
                coverage.unreadable_headers.push(record.index());
            }
            return None;
        }
    };
    rule_allows(record, kind.records(), coverage).then_some(kind)
}

#[derive(Default)]
struct Content<'source> {
    rows: BTreeMap<GuidText, LocationQuery>,
    occurrences: Vec<ContractLocationOccurrence>,
    failures: Vec<CatalogReadFailure<'source>>,
}
