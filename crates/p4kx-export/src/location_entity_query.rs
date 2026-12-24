// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::convert;

use p4kx_extraction::{
    Archive, Build, CancelToken, DataForgeEntry, EvidenceMode, Filter, Language, LocalizationNote,
    SourceInventory, SourceUses,
};

use super::unlocalized_record_query;
use super::unlocalized_record_query::plan::LocalizedOwners;
use super::values_only::{self, Batch};
use super::{
    CatalogLanguageSelection, CatalogRecordCoverage, CatalogRecordSelection, RecordValues,
    ValuesOnly,
};
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_projection::{CatalogProjection, CatalogTextRegistry};
use crate::catalog_query_session::{self, CatalogQuerySession, ParsedCatalogQueries};
use crate::catalog_table::DatasetAvailability;
use crate::catalog_text_contract::{CanonicalText, GameTextRef};
use crate::catalog_v3::location_entity_declaration::{self, LocationEntityDeclaration};
use crate::catalog_v3::prepared_definition::PreparedDefinition;
use crate::source_value_catalog::SourceRecordReference;
use crate::{CatalogError, Kind};

const KIND: Kind = Kind::LocationEntityDeclarations;

/// Selected canonical location entity declarations and their source inventory.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct LocationEntityDeclarationSnapshot<'source> {
    /// The Archive Build, when available.
    pub build: Option<Build>,
    /// Availability of this source family independently of selection.
    pub availability: DatasetAvailability,
    /// Selected rows in canonical GUID and physical Record order.
    pub rows: Vec<LocationEntityDeclaration<'source>>,
    /// Protected delivery descriptions referenced by these rows.
    pub game_texts: Vec<CanonicalText<'source, GameTextRef>>,
    /// Requested locales, including those absent from the Archive.
    pub requested_languages: Vec<Language>,
    /// Requested locales whose payloads were available and read.
    pub available_languages: Vec<Language>,
    /// Notes from the selected localization inputs.
    pub localization_notes: Vec<LocalizationNote>,
    /// Empty source inventory for this marker-only result.
    pub source_inventory: SourceInventory,
    /// Coverage of Record selection, reading and projection.
    pub coverage: CatalogRecordCoverage,
}

impl<'source> LocationEntityDeclarationSnapshot<'source> {
    /// Joins a compatible resolved link from the same DataForge to a selected physical row.
    #[must_use]
    pub fn resolve(
        &self,
        reference: &SourceRecordReference<'_>,
    ) -> Option<&LocationEntityDeclaration<'source>> {
        resolve(&self.rows, reference)
    }
}

impl<'source> RecordValues<'source, LocationEntityDeclaration<'source>> {
    /// Joins a compatible resolved link from the same DataForge to a selected physical row.
    #[must_use]
    pub fn resolve(
        &self,
        reference: &SourceRecordReference<'_>,
    ) -> Option<&LocationEntityDeclaration<'source>> {
        resolve(&self.rows, reference)
    }
}

fn resolve<'rows, 'source>(
    rows: &'rows [LocationEntityDeclaration<'source>],
    reference: &SourceRecordReference<'_>,
) -> Option<&'rows LocationEntityDeclaration<'source>> {
    let index = reference.resolved_index()?;
    let guid = reference.guid();
    let guid = guid.value()?;
    rows.iter().find(|row| {
        row.source().record_index().value() == Some(&index)
            && row.source().guid().value() == Some(guid)
            && reference.target_type().value().copied()
                == Some(location_entity_declaration::SOURCE_TYPE)
    })
}

/// Supplies canonical location entity declarations without building the Catalog.
///
/// # Errors
/// Returns input, source evidence or cancellation errors.
pub fn with_location_entity_declarations<T>(
    archive: &Archive,
    selection: CatalogRecordSelection,
    filter: Option<&Filter>,
    languages: CatalogLanguageSelection<'_>,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(LocationEntityDeclarationSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::open(archive, languages, cancel)?
        .with_location_entity_declarations(selection, filter, cancel, inspect)
}

/// Supplies location entity declarations for a decoded entry from the same Archive.
///
/// # Errors
/// Returns query errors or an origin mismatch for a foreign entry.
pub fn with_location_entity_declarations_from<T>(
    archive: &Archive,
    entry: &DataForgeEntry,
    selection: CatalogRecordSelection,
    filter: Option<&Filter>,
    languages: CatalogLanguageSelection<'_>,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(LocationEntityDeclarationSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::from_entry(archive, entry, languages, cancel)?
        .with_location_entity_declarations(selection, filter, cancel, inspect)
}

impl CatalogQuerySession<'_> {
    /// Supplies location entity declarations using this session's Archive and locale policy.
    ///
    /// # Errors
    /// Returns input, source evidence or cancellation errors.
    pub fn with_location_entity_declarations<T>(
        &self,
        selection: CatalogRecordSelection,
        filter: Option<&Filter>,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(LocationEntityDeclarationSnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed(cancel)?
            .with_location_entity_declarations(selection, filter, cancel, inspect)
    }
}

impl ParsedCatalogQueries<'_> {
    /// Supplies location entity declarations using this view's parsed DataForge.
    ///
    /// # Errors
    /// Returns input, source evidence or cancellation errors.
    pub fn with_location_entity_declarations<T>(
        &self,
        selection: CatalogRecordSelection,
        filter: Option<&Filter>,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(LocationEntityDeclarationSnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        project(
            self,
            selection,
            filter,
            cancel,
            EvidenceMode::Checked,
            |batch, archive, uses| {
                let source_inventory =
                    uses.finish_with(|| catalog_query_session::checkpoint(cancel))?;
                catalog_query_session::checkpoint(cancel)?;
                Ok(inspect(LocationEntityDeclarationSnapshot {
                    build: archive.build().cloned(),
                    availability: batch.table.availability,
                    rows: batch.table.rows,
                    game_texts: batch.game_texts,
                    requested_languages: batch.requested_languages,
                    available_languages: batch.available_languages,
                    localization_notes: batch.localization_notes,
                    source_inventory,
                    coverage: batch.coverage,
                }))
            },
        )
    }
}

impl ValuesOnly<'_, '_> {
    /// Supplies authored location entities and protected descriptions without a dependency audit.
    ///
    /// # Errors
    /// Returns input, localization, Archive-change or cancellation errors.
    pub fn with_location_entity_declarations<T>(
        &self,
        selection: CatalogRecordSelection,
        filter: Option<&Filter>,
        cancel: Option<&CancelToken>,
        inspect: impl for<'source> FnOnce(
            RecordValues<'source, LocationEntityDeclaration<'source>>,
        ) -> T,
    ) -> Result<T, CatalogError> {
        project(
            self.parsed,
            selection,
            filter,
            cancel,
            EvidenceMode::ValuesOnly,
            |batch, archive, _| Ok(inspect(batch.values(archive, cancel, convert::identity)?)),
        )
    }
}

type EntityBatch<'source> = Batch<'source, LocationEntityDeclaration<'source>>;

fn project<T>(
    parsed: &ParsedCatalogQueries<'_>,
    selection: CatalogRecordSelection,
    filter: Option<&Filter>,
    cancel: Option<&CancelToken>,
    mode: EvidenceMode,
    finish: impl FnOnce(EntityBatch<'_>, &Archive, &SourceUses) -> Result<T, CatalogError>,
) -> Result<T, CatalogError> {
    parsed.project(cancel, |archive, entry, forge| {
        let mut records = Vec::new();
        let mut coverage = CatalogRecordCoverage::default();
        selection.for_each(forge, cancel, |record| {
            catalog_query_session::checkpoint(cancel)?;
            if unlocalized_record_query::selected(record, KIND, &mut coverage)
                && filter.is_none_or(|filter| {
                    record.record_path().is_ok_and(|path| filter.matches(path))
                })
            {
                records.push(*record);
            }
            Ok(())
        })?;
        let owners = LocalizedOwners::start(records, coverage, cancel, None)?;
        let requested_languages = parsed.languages();
        let selected_languages = owners.languages(requested_languages);
        let localized = entry.localization(archive, selected_languages)?;
        let sources = localized.sources();
        catalog_query_session::checkpoint(cancel)?;
        let origins = values_only::origins(mode, archive, entry, sources)?;
        let input = OriginalCatalogInput::new(forge, &origins);
        let texts = localized.parse()?;
        let registry = CatalogTextRegistry::default();
        let projection = CatalogProjection::new(&texts, &input, &registry).for_kind(KIND);
        let (mut prepared, coverage) = owners.project(cancel, |owner, coverage| {
            owner.project(&input, coverage, |tree, admission| {
                location_entity_declaration::prepare(tree, &projection, admission, cancel)
            })
        })?;
        PreparedDefinition::order(&mut prepared);
        let table =
            PreparedDefinition::table(forge, location_entity_declaration::SOURCE_TYPE, prepared);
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
                localization_notes: texts.into_notes(),
                coverage,
                dependencies: (),
            },
            archive,
            &origins.uses,
        )
    })
}
