// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{
    Archive, Build, CancelToken, DataForge, DataForgeEntry, EvidenceMode, EvidenceStatus, Language,
    LocalizationNote, Record, SourceInventory, SourceUses, TagTreeIssues, TreeBuilder,
};

use super::values_only::{self, Batch};
use super::{
    CatalogLanguageSelection, CatalogRecordCoverage, CatalogRecordSelection, DatasetAvailability,
    ValueSelection, ValuesOnly,
};
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_projection::{CatalogProjection, CatalogTextRegistry};
use crate::catalog_query_session::{self, CatalogQuerySession, ParsedCatalogQueries};
use crate::catalog_table::CatalogTable;
use crate::catalog_text_contract::{CanonicalText, GameTextRef};
use crate::catalog_v3::tag_catalog::CapturedTags;
use crate::guid_text;
use crate::location_template::{self, MissionLocationTemplate};
use crate::record_observation::RecordObservation;
use crate::record_read::{self, RecordAdmission};
use crate::{CatalogError, Kind};

#[cfg(test)]
#[path = "mission_location_query_tests.rs"]
mod tests;

const KIND: Kind = Kind::MissionLocationTemplates;

type LocationBatch<'source> =
    Batch<'source, MissionLocationTemplate<'source>, Option<TagTreeIssues>>;

/// The selected canonical mission location templates and their source inventory.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct MissionLocationTemplateSnapshot<'source> {
    /// The installed Archive Build, when available.
    pub build: Option<Build>,
    /// Availability of the mission location template source family.
    pub availability: DatasetAvailability,
    /// The selected rows in canonical GUID order with physical ties preserved.
    pub rows: Vec<MissionLocationTemplate<'source>>,
    /// The protected name variants referenced by the selected rows.
    pub game_texts: Vec<CanonicalText<'source, GameTextRef>>,
    /// Requested locales, including those absent from the Archive.
    pub requested_languages: Vec<Language>,
    /// Requested locales whose payloads were available and read for this result.
    pub available_languages: Vec<Language>,
    /// Decoding and parsing notes from the localization inputs.
    pub localization_notes: Vec<LocalizationNote>,
    /// Tag graph observations when the query resolved a selected template.
    pub tag_issues: Option<TagTreeIssues>,
    /// Empty source inventory for this marker-only result.
    pub source_inventory: SourceInventory,
    /// Coverage of Record selection, reading and projection.
    pub coverage: CatalogRecordCoverage,
}

impl<'source> MissionLocationTemplateSnapshot<'source> {
    /// Resolves a protected name among the texts referenced by this result.
    #[must_use]
    pub fn game_text(
        &self,
        reference: &GameTextRef,
    ) -> Option<&CanonicalText<'source, GameTextRef>> {
        values_only::game_text(&self.game_texts, reference)
    }
}

/// Selected mission location templates with protected names and observed selection issues.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct MissionLocationTemplateValues<'source> {
    /// The installed Archive Build, when available.
    pub build: Option<Build>,
    /// Presence of the template Record family in the schema.
    pub availability: DatasetAvailability,
    /// Templates in canonical GUID order with physical ties preserved.
    pub rows: Vec<MissionLocationTemplate<'source>>,
    /// Protected name variants referenced by the selected templates.
    pub game_texts: Vec<CanonicalText<'source, GameTextRef>>,
    /// Requested languages, including absent locales.
    pub requested_languages: Vec<Language>,
    /// Requested languages whose locale payloads were read.
    pub available_languages: Vec<Language>,
    /// Problems encountered reading the selected translations.
    pub localization_notes: Vec<LocalizationNote>,
    /// Issues observed while resolving the Tag graph for an admitted template.
    pub tag_issues: Option<TagTreeIssues>,
    /// Physical selection failures and skipped development leftovers.
    pub selection: ValueSelection,
    /// Field and dependency assessment status.
    pub evidence: EvidenceStatus,
}

impl<'source> MissionLocationTemplateValues<'source> {
    /// Resolves a protected name among the texts referenced by these templates.
    #[must_use]
    pub fn game_text(
        &self,
        reference: &GameTextRef,
    ) -> Option<&CanonicalText<'source, GameTextRef>> {
        values_only::game_text(&self.game_texts, reference)
    }
}

/// Supplies the selected authored mission location templates to a callback.
/// Publish consumer-owned changes after this function returns successfully.
///
/// # Errors
/// Returns input, source evidence or cancellation errors.
pub fn with_mission_location_templates<T>(
    archive: &Archive,
    selection: CatalogRecordSelection,
    languages: CatalogLanguageSelection<'_>,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(MissionLocationTemplateSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::open(archive, languages, cancel)?
        .with_mission_location_templates(selection, cancel, inspect)
}

/// Supplies mission location templates for an already decoded entry of the same Archive.
///
/// # Errors
/// Returns the errors of [`with_mission_location_templates`] or an origin mismatch for a foreign entry.
pub fn with_mission_location_templates_from<T>(
    archive: &Archive,
    entry: &DataForgeEntry,
    selection: CatalogRecordSelection,
    languages: CatalogLanguageSelection<'_>,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(MissionLocationTemplateSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::from_entry(archive, entry, languages, cancel)?
        .with_mission_location_templates(selection, cancel, inspect)
}

impl CatalogQuerySession<'_> {
    /// Supplies mission location templates using this session's Archive and locale policy.
    ///
    /// # Errors
    /// Returns the errors of [`with_mission_location_templates`].
    pub fn with_mission_location_templates<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(MissionLocationTemplateSnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed(cancel)?
            .with_mission_location_templates(selection, cancel, inspect)
    }
}

impl ParsedCatalogQueries<'_> {
    /// Supplies mission location templates using this view's parsed DataForge.
    ///
    /// # Errors
    /// Returns the errors of [`with_mission_location_templates`].
    pub fn with_mission_location_templates<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(MissionLocationTemplateSnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        project(
            self,
            selection,
            cancel,
            EvidenceMode::Checked,
            |batch, archive, uses| {
                let source_inventory =
                    uses.finish_with(|| catalog_query_session::checkpoint(cancel))?;
                catalog_query_session::checkpoint(cancel)?;
                Ok(inspect(MissionLocationTemplateSnapshot {
                    build: archive.build().cloned(),
                    availability: batch.table.availability,
                    rows: batch.table.rows,
                    game_texts: batch.game_texts,
                    requested_languages: batch.requested_languages,
                    available_languages: batch.available_languages,
                    localization_notes: batch.localization_notes,
                    tag_issues: batch.dependencies,
                    source_inventory,
                    coverage: batch.coverage,
                }))
            },
        )
    }
}

impl ValuesOnly<'_, '_> {
    /// Supplies authored templates, resolved Tag operands and protected names without field evidence.
    ///
    /// # Errors
    /// Returns input, Archive-change or cancellation errors.
    pub fn with_mission_location_templates<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(MissionLocationTemplateValues<'_>) -> T,
    ) -> Result<T, CatalogError> {
        project(
            self.parsed,
            selection,
            cancel,
            EvidenceMode::ValuesOnly,
            |batch, archive, _| {
                catalog_query_session::checkpoint(cancel)?;
                Ok(inspect(MissionLocationTemplateValues {
                    build: archive.build().cloned(),
                    availability: batch.table.availability,
                    rows: batch.table.rows,
                    game_texts: batch.game_texts,
                    requested_languages: batch.requested_languages,
                    available_languages: batch.available_languages,
                    localization_notes: batch.localization_notes,
                    tag_issues: batch.dependencies,
                    selection: ValueSelection::physical(batch.coverage),
                    evidence: EvidenceStatus::Unassessed,
                }))
            },
        )
    }
}

fn project<T>(
    parsed: &ParsedCatalogQueries<'_>,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    mode: EvidenceMode,
    finish: impl FnOnce(LocationBatch<'_>, &Archive, &SourceUses) -> Result<T, CatalogError>,
) -> Result<T, CatalogError> {
    parsed.project(cancel, |archive, entry, forge| {
        let mut coverage = CatalogRecordCoverage::default();
        let records = selected(forge, selection, &mut coverage, cancel)?;
        catalog_query_session::checkpoint(cancel)?;
        let requested_languages = parsed.languages();
        let selected_languages = if records.is_empty() {
            &[]
        } else {
            requested_languages
        };
        let localized = entry.localization(archive, selected_languages)?;
        let sources = localized.sources();
        catalog_query_session::checkpoint(cancel)?;
        let origins = values_only::origins(mode, archive, entry, sources)?;
        let input = OriginalCatalogInput::new(forge, &origins);
        let texts = localized.parse()?;
        let registry = CatalogTextRegistry::default();
        let projection = CatalogProjection::new(&texts, &input, &registry).for_kind(KIND);
        let (rows, issues) = if records.is_empty() {
            (Vec::new(), None)
        } else {
            let tags = CapturedTags::for_mission_locations(forge, &input, cancel)?;
            let rows = read_selected(records, &projection, &tags, &mut coverage, cancel)?;
            (rows, Some(tags.tree().issues()))
        };
        let table = CatalogTable::new(forge, &[KIND.records().type_name], rows);
        let text_rows = projection.finish_rows()?;
        let available_languages = selected_languages
            .iter()
            .copied()
            .filter(|language| sources.entry(*language).is_some())
            .collect();
        finish(
            Batch {
                table,
                public_names: text_rows.public_names,
                game_texts: text_rows.game_texts,
                requested_languages: requested_languages.to_vec(),
                available_languages,
                localization_notes: texts.notes().to_vec(),
                coverage,
                dependencies: issues,
            },
            archive,
            &origins.uses,
        )
    })
}

fn selected<'source>(
    forge: &'source DataForge<'source>,
    selection: CatalogRecordSelection,
    coverage: &mut CatalogRecordCoverage,
    cancel: Option<&CancelToken>,
) -> Result<Vec<Record<'source>>, CatalogError> {
    let mut records = Vec::new();
    selection.for_each(forge, cancel, |record| {
        match record_read::classify(record, KIND) {
            Ok(RecordAdmission::Selected) => records.push(*record),
            Ok(RecordAdmission::Leftover) => coverage.skipped_leftovers += 1,
            Ok(RecordAdmission::Other) => {}
            Err(_) => coverage.unreadable_headers.push(record.index()),
        }
        Ok(())
    })?;
    Ok(records)
}

fn read_selected<'source>(
    records: Vec<Record<'source>>,
    projection: &CatalogProjection<'_, 'source>,
    tags: &CapturedTags<'_, 'source>,
    coverage: &mut CatalogRecordCoverage,
    cancel: Option<&CancelToken>,
) -> Result<Vec<MissionLocationTemplate<'source>>, CatalogError> {
    let mut trees = TreeBuilder::new();
    let mut rows = Vec::with_capacity(records.len());
    for record in records {
        catalog_query_session::checkpoint(cancel)?;
        let Ok(tree) = trees.build(&record) else {
            coverage.unreadable_bodies.push(record.index());
            continue;
        };
        let admission = RecordObservation::project(projection.original(), &record)?;
        let decoded = location_template::template(projection, &admission, &tree, tags, cancel)?;
        if projection.original().collects_evidence()
            && decoded
                .notes
                .iter()
                .any(|note| note.description().issue.blocks_projection())
        {
            coverage.incomplete_fields.push(record.index());
        }
        rows.push(decoded.value);
    }
    guid_text::sort_by_guid(&mut rows, |row| row.guid);
    Ok(rows)
}
