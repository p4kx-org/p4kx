// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashSet;
use std::slice;

use p4kx_extraction::{
    Archive, CancelToken, DataForge, DataForgeEntry, EvidenceMode, Language, Record, TreeBuilder,
};

use super::original_input::OriginalCatalogInput;
use crate::catalog_projection::CatalogProjection;
use crate::catalog_queries::ValuesOnly;
use crate::catalog_query_session::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogQuerySource, ParsedCatalogQueries,
    checkpoint,
};
use crate::catalog_read::original::EntryCapture;
use crate::catalog_v3::catalog_harvest_modules::harvest_provider;
use crate::catalog_v3::catalog_harvest_modules::harvest_provider_dependencies::ProviderDependencies;
use crate::catalog_v3::{mineable_composition_definition, mineable_element_definition};
use crate::entity_selection::{self, Selected};
use crate::harvest_locations::{HarvestSurvey, Objects};
use crate::mining_locations::{
    HarvestableProviderPreset, MineableComposition, MineableElement, MiningLocationCoverage,
    MiningLocationOptions, MiningLocationSnapshot, MiningLocationValues, MiningStarmapObject,
};
use crate::record_observation::RecordObservation;
use crate::starmap_containers::Placements;
use crate::{CatalogError, ExportAccountingError, Kind};

#[path = "mining_location_projection.rs"]
mod projection;
use projection::MiningProjection;

#[path = "mining_location_rows.rs"]
mod rows;

#[path = "mining_resource_rows.rs"]
mod resource_rows;

#[path = "mining_location_occurrences.rs"]
mod occurrences;
use occurrences::HarvestLocationsRead;

const DEFINITION_KINDS: [Kind; 4] = [
    Kind::MineableElements,
    Kind::MineableCompositions,
    Kind::HarvestableProviderPresets,
    Kind::StarmapObjects,
];

/// Reads the local logical mining projection without building the complete Catalog.
///
/// # Errors
///
/// Returns an input, source-evidence or cancellation error. Recoverable unreadable
/// inputs and unresolved links are reported in the returned coverage.
pub fn read_mining_locations(
    archive: &Archive,
    options: MiningLocationOptions<'_>,
) -> Result<MiningLocationSnapshot, CatalogError> {
    let languages = CatalogLanguageSelection::Selected(slice::from_ref(&options.language));
    CatalogQuerySession::open(archive, languages, options.cancel)?.read_mining_locations(options)
}

/// Reads the local mining projection using already decoded bytes from this Archive.
///
/// # Errors
///
/// Returns the same errors as [`read_mining_locations`], or
/// [`CatalogError::SourceOriginMismatch`] when the bytes came from another input.
pub fn read_mining_locations_from(
    archive: &Archive,
    entry: &DataForgeEntry,
    options: MiningLocationOptions<'_>,
) -> Result<MiningLocationSnapshot, CatalogError> {
    let languages = CatalogLanguageSelection::Selected(slice::from_ref(&options.language));
    CatalogQuerySession::from_entry(archive, entry, languages, options.cancel)?
        .read_mining_locations(options)
}

impl CatalogQuerySession<'_> {
    /// Reads the mining projection and localizes it when its requested language is selected.
    ///
    /// # Errors
    ///
    /// Returns input, source evidence or cancellation errors. Recoverable gaps appear in coverage.
    pub fn read_mining_locations(
        &self,
        options: MiningLocationOptions<'_>,
    ) -> Result<MiningLocationSnapshot, CatalogError> {
        self.parsed(options.cancel)?.read_mining_locations(options)
    }
}

impl ParsedCatalogQueries<'_> {
    /// Reads the mining projection and localizes it when its requested language is selected.
    ///
    /// # Errors
    ///
    /// Returns input, source evidence or cancellation errors. Recoverable gaps appear in coverage.
    pub fn read_mining_locations(
        &self,
        options: MiningLocationOptions<'_>,
    ) -> Result<MiningLocationSnapshot, CatalogError> {
        let languages = self.mining_languages(&options.language);
        self.project(options.cancel, |archive, entry, forge| {
            read_archive(archive, entry, forge, options, languages)
        })
    }

    fn mining_languages<'request>(&self, language: &'request Language) -> &'request [Language] {
        if self.languages().contains(language) {
            slice::from_ref(language)
        } else {
            &[]
        }
    }
}

impl ValuesOnly<'_, '_> {
    /// Reads mining definitions and placements without assessing field origins or dependencies.
    /// The result cannot certify a complete placement inventory.
    ///
    /// # Errors
    /// Returns input, Archive change or cancellation errors.
    pub fn read_mining_locations(
        &self,
        options: MiningLocationOptions<'_>,
    ) -> Result<MiningLocationValues, CatalogError> {
        let languages = self.parsed.mining_languages(&options.language);
        self.parsed
            .project(options.cancel, |archive, entry, forge| {
                let rows = MiningProjection::read(
                    archive,
                    entry,
                    forge,
                    options,
                    languages,
                    EvidenceMode::ValuesOnly,
                )?;
                Ok(rows.values(archive, options.language))
            })
    }
}

fn read_archive(
    archive: &Archive,
    entry: CatalogQuerySource<'_>,
    forge: &DataForge<'_>,
    options: MiningLocationOptions<'_>,
    languages: &[Language],
) -> Result<MiningLocationSnapshot, CatalogError> {
    let rows = MiningProjection::read(
        archive,
        entry,
        forge,
        options,
        languages,
        EvidenceMode::Checked,
    )?;
    rows.checked(archive, options.language, options.cancel)
}

struct WorldRows {
    locations: HarvestLocationsRead,
    starmap_objects: Vec<MiningStarmapObject>,
}

fn read_world<'source>(
    archive: &Archive,
    input: &'source OriginalCatalogInput<'source, 'source>,
    projection: &CatalogProjection<'_, 'source>,
    records: Vec<Record<'source>>,
    providers: &[HarvestableProviderPreset],
    options: MiningLocationOptions<'_>,
    coverage: &mut MiningLocationCoverage,
) -> Result<WorldRows, CatalogError> {
    let cancel = options.cancel;
    let capture = EntryCapture::for_input(input);
    let presets: HashSet<_> = providers
        .iter()
        .filter_map(|preset| preset.source.guid.value().copied())
        .collect();
    let survey = HarvestSurvey::new(&presets);
    let placements =
        Placements::read_for_harvest(archive, cancel, options.starmap_budget, &capture, &survey)?;
    coverage.placement_inventory_incomplete = placements.placement_routes_incomplete
        || !placements.ledger.incomplete_inventories.is_empty();
    coverage.verified_missing_placement_occurrences = placements.counts.verified_missing;
    let unverified_missing = placements
        .counts
        .missing
        .checked_sub(placements.counts.verified_missing)
        .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
    coverage.unavailable_placement_occurrences =
        unverified_missing + placements.counts.unreadable + placements.counts.malformed;
    let objects = rows::place_starmap(input, projection, records, &placements, cancel, coverage)?;
    let locations = harvest_locations(
        archive, cancel, &capture, placements, survey, &objects, coverage,
    )?;
    let starmap_objects = objects
        .into_iter()
        .map(|object| {
            checkpoint(cancel)?;
            object.into_sdk(input.origins())
        })
        .collect::<Result<_, _>>()?;
    Ok(WorldRows {
        locations,
        starmap_objects,
    })
}
#[derive(Default)]
struct DefinitionRows {
    mineable_elements: Vec<MineableElement>,
    mineable_compositions: Vec<MineableComposition>,
    harvestable_provider_presets: Vec<HarvestableProviderPreset>,
}

impl DefinitionRows {
    fn read<'source>(
        input: &'source OriginalCatalogInput<'source, 'source>,
        projection: &CatalogProjection<'_, 'source>,
        cancel: Option<&CancelToken>,
        coverage: &mut MiningLocationCoverage,
        starmap_records: &mut Vec<Record<'source>>,
    ) -> Result<Self, CatalogError> {
        let mut out = Self::default();
        let mut trees = TreeBuilder::new();
        let providers = ProviderDependencies::default();
        for record in input.forge().records() {
            checkpoint(cancel)?;
            let kind = match selected_kind(&record) {
                Ok(Some(kind)) => kind,
                Ok(None) => continue,
                Err(_) => {
                    coverage.unreadable_record_headers += 1;
                    continue;
                }
            };
            if kind == Kind::StarmapObjects {
                starmap_records.push(record);
                continue;
            }
            let Ok(tree) = trees.build(&record) else {
                coverage.unreadable_record_bodies += 1;
                continue;
            };
            let admission = RecordObservation::project(input, &record)?;
            match kind {
                Kind::MineableElements => {
                    let (row, notes) =
                        mineable_element_definition::read(&tree, projection, &admission, cancel)?;
                    coverage.unreadable_mining_fields += notes.len();
                    out.mineable_elements.push(row);
                }
                Kind::MineableCompositions => {
                    let read = mineable_composition_definition::read(
                        &tree,
                        &projection.for_kind(kind),
                        &admission,
                        cancel,
                    )?;
                    coverage.unreadable_text_fields += read.unreadable_text_fields;
                    coverage.unreadable_mining_fields +=
                        read.notes.len() - read.unreadable_text_fields;
                    out.mineable_compositions.push(read.value);
                }
                Kind::HarvestableProviderPresets => {
                    let (row, notes) = harvest_provider::read(
                        &tree,
                        input.forge(),
                        input,
                        &admission,
                        cancel,
                        &providers,
                    )?;
                    coverage.unreadable_mining_fields += notes.len();
                    out.harvestable_provider_presets.push(row);
                }
                _ => return Err(ExportAccountingError::ConflictingSourceDatum.into()),
            }
        }
        coverage.unreadable_provider_links = providers.unreadable_count()?;
        out.order();
        Ok(out)
    }

    fn order(&mut self) {
        MineableElement::order(&mut self.mineable_elements);
        MineableComposition::order(&mut self.mineable_compositions);
        HarvestableProviderPreset::order(&mut self.harvestable_provider_presets);
    }
}

fn selected_kind(record: &Record<'_>) -> Result<Option<Kind>, p4kx_extraction::DataForgeError> {
    let path = record.record_path()?;
    if !DEFINITION_KINDS
        .into_iter()
        .any(|kind| kind.records().matches_path(path))
    {
        return Ok(None);
    }
    Ok(match entity_selection::select(record, None)? {
        Some(Selected::Entity(kind)) if DEFINITION_KINDS.contains(&kind) => Some(kind),
        _ => None,
    })
}

fn harvest_locations(
    archive: &Archive,
    cancel: Option<&CancelToken>,
    capture: &EntryCapture<'_>,
    mut placements: Placements,
    survey: HarvestSurvey<'_>,
    starmap_objects: &[rows::PlacedObject<'_>],
    coverage: &mut MiningLocationCoverage,
) -> Result<HarvestLocationsRead, CatalogError> {
    let opened = std::mem::take(&mut placements.opened);
    let routed = std::mem::take(&mut placements.harvest_occurrences);
    drop(placements);
    let objects = Objects::new(starmap_objects.iter().map(|row| &row.object));
    let (located, positives) = survey.finish(archive, &opened, &objects, cancel, capture)?;
    coverage.unreadable_harvest_containers = located.unreadable.len();
    coverage.locations_with_unresolved_parent =
        located.without_object.iter().map(|(_, count)| count).sum();
    let physical = occurrences::project(
        archive, capture, cancel, &routed, &opened, &positives, &objects,
    )?;
    Ok(HarvestLocationsRead {
        logical: located.locations,
        physical,
    })
}

#[cfg(test)]
#[path = "mining_location_reader_tests.rs"]
mod tests;
