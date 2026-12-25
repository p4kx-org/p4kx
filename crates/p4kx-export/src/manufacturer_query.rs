// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{
    Archive, Build, CancelToken, DataForgeEntry, EvidenceMode, Language, LocalizationNote, Record,
    SourceInventory, SourceUses, TreeBuilder,
};

#[path = "manufacturer_names.rs"]
mod names;

use names::{Definitions, View};
pub use names::{ManufacturerName, ManufacturerNameSnapshot};

use super::unlocalized_record_query;
use super::values_only::{self, Batch};
use super::{
    CatalogLanguageSelection, CatalogRecordCoverage, CatalogRecordSelection, DatasetAvailability,
    RecordValues, ValuesOnly,
};
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_projection::{CatalogProjection, CatalogTextRegistry};
use crate::catalog_query_session::{self, CatalogQuerySession, ParsedCatalogQueries};
use crate::catalog_text_contract::{CanonicalText, GameTextRef, PublicNameRef};
use crate::guid_text::{CatalogGuid, sort_by_guid};
use crate::manufacturer::{self, ManufacturerDefinition};
use crate::record_observation::RecordObservation;
use crate::{CatalogError, Kind};

const KIND: Kind = Kind::Manufacturers;

/// Selected canonical manufacturer definitions with their texts and source inventory.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct ManufacturerSnapshot<'source, Row = ManufacturerDefinition<'source>> {
    /// The installed Archive Build, when available.
    pub build: Option<Build>,
    /// Availability of the manufacturer definition family.
    pub availability: DatasetAvailability,
    /// Definitions in canonical GUID order, retaining the physical positions for equal GUIDs.
    pub rows: Vec<Row>,
    /// Public names referenced by the selected definitions.
    pub public_names: Vec<CanonicalText<'source, PublicNameRef>>,
    /// Protected game texts referenced by the selected definitions.
    pub game_texts: Vec<CanonicalText<'source, GameTextRef>>,
    /// Requested locales including those absent from the Archive.
    pub requested_languages: Vec<Language>,
    /// Requested locales whose payloads were available and read.
    pub available_languages: Vec<Language>,
    /// Decoding and parsing notes from the localization inputs.
    pub localization_notes: Vec<LocalizationNote>,
    /// Empty source inventory for this marker-only result.
    pub source_inventory: SourceInventory,
    /// Coverage of Record selection, reading and projection.
    pub coverage: CatalogRecordCoverage,
}

impl<'source, Row> ManufacturerSnapshot<'source, Row> {
    /// Resolves a public name among the texts referenced by this snapshot.
    #[must_use]
    pub fn public_name(
        &self,
        reference: &PublicNameRef,
    ) -> Option<&CanonicalText<'source, PublicNameRef>> {
        values_only::public_name(&self.public_names, reference)
    }

    /// Resolves a protected text among the texts referenced by this snapshot.
    #[must_use]
    pub fn game_text(
        &self,
        reference: &GameTextRef,
    ) -> Option<&CanonicalText<'source, GameTextRef>> {
        values_only::game_text(&self.game_texts, reference)
    }
}

/// Supplies selected manufacturer definitions and their canonical texts to a callback.
/// Publish consumer-owned changes after this function returns successfully.
///
/// # Errors
/// Returns input, source evidence or cancellation errors.
pub fn with_manufacturers<T>(
    archive: &Archive,
    selection: CatalogRecordSelection,
    languages: CatalogLanguageSelection<'_>,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(ManufacturerSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::open(archive, languages, cancel)?
        .with_manufacturers(selection, cancel, inspect)
}

/// Supplies manufacturer definitions using an already decoded entry of the same Archive.
///
/// # Errors
/// Returns the errors of [`with_manufacturers`], or an origin mismatch for a foreign entry.
pub fn with_manufacturers_from<T>(
    archive: &Archive,
    entry: &DataForgeEntry,
    selection: CatalogRecordSelection,
    languages: CatalogLanguageSelection<'_>,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(ManufacturerSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::from_entry(archive, entry, languages, cancel)?
        .with_manufacturers(selection, cancel, inspect)
}

impl CatalogQuerySession<'_> {
    /// Supplies selected manufacturer definitions using this session's Archive and locale policy.
    ///
    /// # Errors
    /// Returns the errors of [`with_manufacturers`].
    pub fn with_manufacturers<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(ManufacturerSnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed(cancel)?
            .with_manufacturers(selection, cancel, inspect)
    }
}

impl ParsedCatalogQueries<'_> {
    /// Supplies selected manufacturer definitions using this view's parsed DataForge.
    ///
    /// # Errors
    /// Returns the errors of [`with_manufacturers`].
    pub fn with_manufacturers<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(ManufacturerSnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        with_parsed::<Definitions, T>(self, selection, cancel, inspect)
    }
}

impl ValuesOnly<'_, '_> {
    /// Supplies selected manufacturer definitions and texts without an evidence assessment.
    ///
    /// # Errors
    /// Returns input, Archive-change or cancellation errors.
    pub fn with_manufacturers<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl for<'source> FnOnce(RecordValues<'source, ManufacturerDefinition<'source>>) -> T,
    ) -> Result<T, CatalogError> {
        self.manufacturer_values::<Definitions, T>(selection, cancel, inspect)
    }

    /// Supplies selected identities and full names without an evidence assessment.
    ///
    /// # Errors
    /// Returns input, Archive-change or cancellation errors.
    pub fn with_manufacturer_names<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(RecordValues<'_, ManufacturerName>) -> T,
    ) -> Result<T, CatalogError> {
        self.manufacturer_values::<names::Names, T>(selection, cancel, inspect)
    }

    fn manufacturer_values<V: View, T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl for<'source> FnOnce(RecordValues<'source, V::Row<'source>>) -> T,
    ) -> Result<T, CatalogError> {
        project::<V, T>(
            self.parsed,
            selection,
            cancel,
            EvidenceMode::ValuesOnly,
            |batch, archive, _| {
                Ok(inspect(batch.values(
                    archive,
                    cancel,
                    std::convert::identity,
                )?))
            },
        )
    }
}

fn with_parsed<V: View, T>(
    parsed: &ParsedCatalogQueries<'_>,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    inspect: impl for<'source> FnOnce(ManufacturerSnapshot<'source, V::Row<'source>>) -> T,
) -> Result<T, CatalogError> {
    project::<V, T>(
        parsed,
        selection,
        cancel,
        EvidenceMode::Checked,
        |batch, archive, uses| {
            let source_inventory =
                uses.finish_with(|| catalog_query_session::checkpoint(cancel))?;
            catalog_query_session::checkpoint(cancel)?;
            Ok(inspect(ManufacturerSnapshot {
                build: archive.build().cloned(),
                availability: batch.table.availability,
                rows: batch.table.rows,
                public_names: batch.public_names,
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

fn project<V: View, T>(
    parsed: &ParsedCatalogQueries<'_>,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    mode: EvidenceMode,
    finish: impl for<'source> FnOnce(
        Batch<'source, V::Row<'source>>,
        &Archive,
        &SourceUses,
    ) -> Result<T, CatalogError>,
) -> Result<T, CatalogError> {
    parsed.project(cancel, |archive, entry, forge| {
        let requested_languages = parsed.languages();
        let mut coverage = CatalogRecordCoverage::default();
        let mut records = Vec::new();
        selection.for_each(forge, cancel, |record| {
            if unlocalized_record_query::selected(record, KIND, &mut coverage) {
                records.push(*record);
            }
            Ok(())
        })?;
        catalog_query_session::checkpoint(cancel)?;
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
        let rows = read_selected::<V>(records, &projection, &mut coverage, cancel)?;
        let table = manufacturer::selected_table(forge, rows);
        let canonical_texts = projection.finish_rows()?;
        let available_languages = selected_languages
            .iter()
            .copied()
            .filter(|language| sources.entry(*language).is_some())
            .collect();
        finish(
            Batch {
                table,
                public_names: canonical_texts.public_names,
                game_texts: canonical_texts.game_texts,
                requested_languages: requested_languages.to_vec(),
                available_languages,
                localization_notes: texts.notes().to_vec(),
                coverage,
                dependencies: (),
            },
            archive,
            &origins.uses,
        )
    })
}

fn read_selected<'source, V: View>(
    records: Vec<Record<'source>>,
    projection: &CatalogProjection<'_, 'source>,
    coverage: &mut CatalogRecordCoverage,
    cancel: Option<&CancelToken>,
) -> Result<Vec<V::Row<'source>>, CatalogError> {
    let mut trees = TreeBuilder::new();
    let mut rows = Vec::new();
    for record in records {
        catalog_query_session::checkpoint(cancel)?;
        let Ok(tree) = trees.build(&record) else {
            coverage.unreadable_bodies.push(record.index());
            continue;
        };
        let admission = RecordObservation::project(projection.original(), &record)?;
        let decoded = V::read(&tree, projection, &admission, cancel)?;
        if projection.origins().uses.evidence_mode() == EvidenceMode::Checked
            && decoded
                .notes
                .iter()
                .any(|note| note.description().issue.blocks_projection())
        {
            coverage.incomplete_fields.push(record.index());
        }
        rows.push((CatalogGuid(tree.guid()), decoded.value));
    }
    sort_by_guid(&mut rows, |(guid, _)| *guid);
    Ok(rows.into_iter().map(|(_, row)| row).collect())
}
