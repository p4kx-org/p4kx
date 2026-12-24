// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{
    Archive, Build, CancelToken, DataForge, DataForgeEntry, EvidenceMode, Language,
    LocalizationNote, SourceInventory, SourceUses,
};

use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_projection::{CatalogProjection, CatalogTextRegistry};
use crate::catalog_queries::unlocalized_record_query::plan::LocalizedOwners;
use crate::catalog_queries::{
    CanonicalText, CatalogLanguageSelection, CatalogQuerySession, CatalogRecordCoverage,
    CatalogRecordSelection, DatasetAvailability, GameTextRef, ParsedCatalogQueries, PublicNameRef,
    unlocalized_record_query, values_only,
};
use crate::catalog_query_session::{CatalogQuerySource, checkpoint};
use crate::catalog_v3::starmap_definition_kinds::{
    StarmapDefinitionPick, StarmapDefinitionTables, StarmapDefinitions,
};
use crate::record_observation::RecordObservation;
use crate::{CatalogError, Kind};

pub use crate::catalog_v3::starmap_amenity_definition::StarmapAmenityDefinition;
pub use crate::catalog_v3::starmap_definition_kinds::ar_marker_configuration::ArMarkerConfiguration;
pub use crate::catalog_v3::starmap_object_definition::{
    DisplayFields, ObjectNavigation, ObjectText, RadarProperties, RadarRoomParams,
    StarmapAssetManager, StarmapAsteroidRing, StarmapLocation, StarmapObjectDefinition,
    StarmapObjectLinks, StarmapObjectOwned, StarmapQuantumTravel, VisibilityFields,
};
pub use crate::catalog_v3::starmap_preset_definition::StarmapPresetDefinition;
pub use crate::catalog_v3::starmap_type_definition::StarmapTypeDefinition;

#[path = "starmap_definition_values.rs"]
mod definition_values;
#[path = "starmap_navigation_targets.rs"]
mod navigation_targets;
pub use definition_values::StarmapDefinitionValues;
pub use navigation_targets::{
    NavigationData, NavigationRecord, NavigationSettings, NavigationTargetValues,
    NavigationTargets, NavigationType, read_navigation_targets, read_navigation_targets_from,
};

/// Selects the authored starmap definition family.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub enum StarmapDefinitionFamily {
    /// Physical starmap object definitions admitted under the PU path.
    Objects,
    /// Physical starmap object type definitions.
    Types,
    /// Physical starmap presets and their owned settings.
    Presets,
    /// Physical starmap amenity definitions.
    Amenities,
    /// Physical augmented-reality marker configurations.
    ArMarkerConfigurations,
}

impl StarmapDefinitionFamily {
    const fn kind(self) -> Kind {
        match self {
            Self::Objects => Kind::StarmapObjects,
            Self::Types => Kind::StarmapTypes,
            Self::Presets => Kind::StarmapPresets,
            Self::Amenities => Kind::StarmapAmenities,
            Self::ArMarkerConfigurations => Kind::ArMarkerConfigurations,
        }
    }

    fn rows(
        self,
        tables: StarmapDefinitionTables<'_>,
    ) -> (DatasetAvailability, StarmapDefinitionRows<'_>) {
        match self {
            Self::Objects => (
                tables.objects.availability,
                StarmapDefinitionRows::Objects(tables.objects.rows),
            ),
            Self::Types => (
                tables.types.availability,
                StarmapDefinitionRows::Types(tables.types.rows),
            ),
            Self::Presets => (
                tables.presets.availability,
                StarmapDefinitionRows::Presets(tables.presets.rows),
            ),
            Self::Amenities => (
                tables.amenities.availability,
                StarmapDefinitionRows::Amenities(tables.amenities.rows),
            ),
            Self::ArMarkerConfigurations => (
                tables.ar_marker_configurations.availability,
                StarmapDefinitionRows::ArMarkerConfigurations(tables.ar_marker_configurations.rows),
            ),
        }
    }
}

/// One authored family and a selection of physical Records within it.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct StarmapDefinitionSelection {
    /// Dataset selected for projection.
    pub family: StarmapDefinitionFamily,
    /// Physical Records selected within the dataset.
    pub records: CatalogRecordSelection,
}

impl StarmapDefinitionSelection {
    /// Creates a selection within one original starmap definition family.
    #[must_use]
    pub const fn new(family: StarmapDefinitionFamily, records: CatalogRecordSelection) -> Self {
        Self { family, records }
    }
}

/// Canonical starmap rows in GUID order, then by physical Record index.
#[derive(Debug)]
#[non_exhaustive]
pub enum StarmapDefinitionRows<'source> {
    /// Canonical authored starmap objects.
    Objects(Vec<StarmapObjectDefinition<'source>>),
    /// Canonical object type definitions.
    Types(Vec<StarmapTypeDefinition<'source>>),
    /// Canonical preset definitions.
    Presets(Vec<StarmapPresetDefinition<'source>>),
    /// Canonical amenity definitions.
    Amenities(Vec<StarmapAmenityDefinition<'source>>),
    /// Canonical augmented-reality marker configurations.
    ArMarkerConfigurations(Vec<ArMarkerConfiguration<'source>>),
}

/// One selected starmap definition dataset and its referenced source evidence.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct StarmapDefinitionSnapshot<'source> {
    /// The installed Archive Build, when available.
    pub build: Option<Build>,
    /// Availability of the selected source type declaration.
    pub availability: DatasetAvailability,
    /// Canonical rows from the selected definition family.
    pub rows: StarmapDefinitionRows<'source>,
    /// Public names referenced by the selected rows.
    pub public_names: Vec<CanonicalText<'source, PublicNameRef>>,
    /// Protected texts referenced by the selected rows.
    pub game_texts: Vec<CanonicalText<'source, GameTextRef>>,
    /// Locale policy including languages unavailable in the Archive.
    pub requested_languages: Vec<Language>,
    /// Requested languages whose localization entries were read.
    pub available_languages: Vec<Language>,
    /// Decoding and parsing notes from the consulted localization entries.
    pub localization_notes: Vec<LocalizationNote>,
    /// Empty source inventory for this marker-only result.
    pub source_inventory: SourceInventory,
    /// Coverage of selected Records and their typed fields.
    pub coverage: CatalogRecordCoverage,
}

/// Supplies selected authored starmap definitions to a callback.
/// Publish consumer-owned changes after this function returns successfully.
///
/// # Errors
/// Returns input, source evidence or cancellation errors.
pub fn with_starmap_definitions<T>(
    archive: &Archive,
    selection: StarmapDefinitionSelection,
    languages: CatalogLanguageSelection<'_>,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(StarmapDefinitionSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::open(archive, languages, cancel)?
        .with_starmap_definitions(selection, cancel, inspect)
}

/// Supplies starmap definitions using an already decoded entry of the same Archive.
///
/// # Errors
/// Returns the errors of [`with_starmap_definitions`] or an origin mismatch for a foreign entry.
pub fn with_starmap_definitions_from<T>(
    archive: &Archive,
    entry: &DataForgeEntry,
    selection: StarmapDefinitionSelection,
    languages: CatalogLanguageSelection<'_>,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(StarmapDefinitionSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::from_entry(archive, entry, languages, cancel)?
        .with_starmap_definitions(selection, cancel, inspect)
}

impl CatalogQuerySession<'_> {
    /// Supplies starmap definitions using the session's Archive and locale policy.
    ///
    /// # Errors
    /// Returns the errors of [`with_starmap_definitions`].
    pub fn with_starmap_definitions<T>(
        &self,
        selection: StarmapDefinitionSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(StarmapDefinitionSnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed(cancel)?
            .with_starmap_definitions(selection, cancel, inspect)
    }
}

impl ParsedCatalogQueries<'_> {
    /// Supplies starmap definitions from this view's parsed DataForge.
    ///
    /// # Errors
    /// Returns the errors of [`with_starmap_definitions`].
    pub fn with_starmap_definitions<T>(
        &self,
        selection: StarmapDefinitionSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(StarmapDefinitionSnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.project(cancel, |archive, entry, forge| {
            Query {
                selection,
                requested_languages: self.languages(),
                cancel,
            }
            .read(
                archive,
                entry,
                forge,
                EvidenceMode::Checked,
                |batch, uses| {
                    let source_inventory = uses.finish_with(|| checkpoint(cancel))?;
                    checkpoint(cancel)?;
                    Ok(inspect(StarmapDefinitionSnapshot {
                        build: archive.build().cloned(),
                        availability: batch.availability,
                        rows: batch.rows,
                        public_names: batch.public_names,
                        game_texts: batch.game_texts,
                        requested_languages: self.languages().to_vec(),
                        available_languages: batch.available_languages,
                        localization_notes: batch.localization_notes,
                        source_inventory,
                        coverage: batch.coverage,
                    }))
                },
            )
        })
    }
}

struct DefinitionBatch<'source> {
    availability: DatasetAvailability,
    rows: StarmapDefinitionRows<'source>,
    public_names: Vec<CanonicalText<'source, PublicNameRef>>,
    game_texts: Vec<CanonicalText<'source, GameTextRef>>,
    available_languages: Vec<Language>,
    localization_notes: Vec<LocalizationNote>,
    coverage: CatalogRecordCoverage,
}

struct Query<'query> {
    selection: StarmapDefinitionSelection,
    requested_languages: &'query [Language],
    cancel: Option<&'query CancelToken>,
}

impl Query<'_> {
    fn read<T>(
        &self,
        archive: &Archive,
        entry: CatalogQuerySource<'_>,
        forge: &DataForge<'_>,
        mode: EvidenceMode,
        finish: impl FnOnce(DefinitionBatch<'_>, &SourceUses) -> Result<T, CatalogError>,
    ) -> Result<T, CatalogError> {
        let StarmapDefinitionSelection { family, records } = self.selection;
        let kind = family.kind();
        let mut selected = Vec::new();
        let mut coverage = CatalogRecordCoverage::default();
        records.for_each(forge, self.cancel, |record| {
            if unlocalized_record_query::selected(record, kind, &mut coverage) {
                selected.push(*record);
            }
            Ok(())
        })?;
        let owners = LocalizedOwners::start(selected, coverage, self.cancel, None)?;
        let languages = if kind == Kind::ArMarkerConfigurations {
            &[]
        } else {
            owners.languages(self.requested_languages)
        };
        let localized = entry.localization(archive, languages)?;
        let sources = localized.sources();
        checkpoint(self.cancel)?;
        let origins = values_only::origins(mode, archive, entry, sources)?;
        let input = OriginalCatalogInput::new(forge, &origins).with_field_diagnostics();
        let texts = localized.parse()?;
        let registry = CatalogTextRegistry::default();
        let projection = CatalogProjection::new(&texts, &input, &registry).for_kind(kind);
        let (definitions, coverage) = self.project(kind, owners, &projection)?;
        let (availability, rows) = family.rows(definitions.into_tables(forge));
        let texts_used = projection.finish_rows()?;
        finish(
            DefinitionBatch {
                availability,
                rows,
                public_names: texts_used.public_names,
                game_texts: texts_used.game_texts,
                available_languages: languages
                    .iter()
                    .copied()
                    .filter(|language| sources.entry(*language).is_some())
                    .collect(),
                localization_notes: texts.notes().to_vec(),
                coverage,
            },
            &origins.uses,
        )
    }

    fn project<'source>(
        &self,
        kind: Kind,
        owners: LocalizedOwners<'source>,
        projection: &CatalogProjection<'_, 'source>,
    ) -> Result<(StarmapDefinitions<'source>, CatalogRecordCoverage), CatalogError> {
        let mut definitions = StarmapDefinitions::default();
        let coverage = owners.visit(self.cancel, |owner, coverage| {
            let admission = RecordObservation::project(projection.original(), &owner.record)?;
            let (row, notes) = StarmapDefinitionPick::read(
                kind,
                &owner.tree,
                projection,
                &admission,
                self.cancel,
            )?;
            if notes
                .iter()
                .any(|note| note.description().issue.blocks_projection())
            {
                coverage.incomplete_fields.push(owner.record.index());
            }
            definitions.push(row);
            Ok(())
        })?;
        definitions.order();
        Ok((definitions, coverage))
    }
}
