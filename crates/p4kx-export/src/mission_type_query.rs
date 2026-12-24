// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{
    Archive, Build, CancelToken, DataForgeEntry, EvidenceMode, Language, LocalizationNote,
    SourceInventory, SourceUses,
};

use super::unlocalized_record_query::plan::Plan;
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
use crate::mission_data;
use crate::record_observation::RecordObservation;
use crate::{CatalogError, Kind};

pub use crate::contract_mission_data::MissionType;

/// Selected mission types and their protected text and source evidence.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct MissionTypeSnapshot<'source> {
    /// The installed Archive Build, when available.
    pub build: Option<Build>,
    /// Availability of the original `MissionType` family.
    pub availability: DatasetAvailability,
    /// Canonical definitions in GUID order with physical ties preserved.
    pub rows: Vec<MissionType<'source>>,
    /// Protected names referenced by the selected definitions.
    pub game_texts: Vec<CanonicalText<'source, GameTextRef>>,
    /// Requested languages, including those absent from the Archive.
    pub requested_languages: Vec<Language>,
    /// Requested languages whose locale entries were read.
    pub available_languages: Vec<Language>,
    /// Decoding and parsing notes from the localization inputs.
    pub localization_notes: Vec<LocalizationNote>,
    /// Empty source inventory for this marker-only result.
    pub source_inventory: SourceInventory,
    /// Coverage of selected Records and their typed fields.
    pub coverage: CatalogRecordCoverage,
}

impl<'source> MissionTypeSnapshot<'source> {
    /// Resolves a protected name within the selected text rows.
    #[must_use]
    pub fn game_text(
        &self,
        reference: &GameTextRef,
    ) -> Option<&CanonicalText<'source, GameTextRef>> {
        values_only::game_text(&self.game_texts, reference)
    }
}

/// Supplies selected authored mission types to a callback.
/// Publish consumer-owned changes after this function returns successfully.
///
/// # Errors
/// Returns input, source evidence or cancellation errors.
pub fn with_mission_types<T>(
    archive: &Archive,
    selection: CatalogRecordSelection,
    languages: CatalogLanguageSelection<'_>,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(MissionTypeSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::open(archive, languages, cancel)?
        .with_mission_types(selection, cancel, inspect)
}

/// Supplies mission types using an already decoded entry of the same Archive.
///
/// # Errors
/// Returns the errors of [`with_mission_types`] or an origin mismatch for a foreign entry.
pub fn with_mission_types_from<T>(
    archive: &Archive,
    entry: &DataForgeEntry,
    selection: CatalogRecordSelection,
    languages: CatalogLanguageSelection<'_>,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(MissionTypeSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::from_entry(archive, entry, languages, cancel)?
        .with_mission_types(selection, cancel, inspect)
}

impl CatalogQuerySession<'_> {
    /// Supplies mission types using the session's Archive and locale policy.
    ///
    /// # Errors
    /// Returns the errors of [`with_mission_types`].
    pub fn with_mission_types<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(MissionTypeSnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed(cancel)?
            .with_mission_types(selection, cancel, inspect)
    }
}

impl ParsedCatalogQueries<'_> {
    /// Supplies mission types from this view's parsed DataForge.
    ///
    /// # Errors
    /// Returns the errors of [`with_mission_types`].
    pub fn with_mission_types<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(MissionTypeSnapshot<'_>) -> T,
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
                Ok(inspect(MissionTypeSnapshot {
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
    /// Supplies mission types and protected names without field origins or dependency assessment.
    ///
    /// # Errors
    /// Returns input, Archive-change or cancellation errors.
    pub fn with_mission_types<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(RecordValues<'_, MissionType<'_>>) -> T,
    ) -> Result<T, CatalogError> {
        project(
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

fn project<T>(
    parsed: &ParsedCatalogQueries<'_>,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    mode: EvidenceMode,
    finish: impl FnOnce(Batch<'_, MissionType<'_>>, &Archive, &SourceUses) -> Result<T, CatalogError>,
) -> Result<T, CatalogError> {
    parsed.project(cancel, |archive, entry, forge| {
        let requested_languages = parsed.languages();
        let kind = Kind::MissionTypes;
        let Plan { owners, coverage } = Plan::read(forge, kind, selection, cancel, None)?;
        let languages = if owners.is_empty() {
            &[]
        } else {
            requested_languages
        };
        catalog_query_session::checkpoint(cancel)?;
        let localized = entry.localization(archive, languages)?;
        let sources = localized.sources();
        catalog_query_session::checkpoint(cancel)?;
        let origins = values_only::origins(mode, archive, entry, sources)?;
        let input = OriginalCatalogInput::new(forge, &origins);
        let texts = localized.parse()?;
        let registry = CatalogTextRegistry::default();
        let projection = CatalogProjection::new(&texts, &input, &registry).for_kind(kind);
        let mut rows = Vec::with_capacity(owners.len());
        for owner in owners {
            catalog_query_session::checkpoint(cancel)?;
            let admission = RecordObservation::project(&input, &owner.record)?;
            rows.push(mission_data::mission_type(
                &owner.tree,
                &projection,
                &admission,
                cancel,
            )?);
        }
        let table = MissionType::table(forge, rows);
        let canonical = projection.finish_rows()?;
        let batch = Batch {
            table,
            public_names: canonical.public_names,
            game_texts: canonical.game_texts,
            requested_languages: requested_languages.to_vec(),
            available_languages: languages
                .iter()
                .copied()
                .filter(|language| sources.entry(*language).is_some())
                .collect(),
            localization_notes: texts.into_notes(),
            coverage,
            dependencies: (),
        };
        finish(batch, archive, &origins.uses)
    })
}
