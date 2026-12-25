// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, CancelToken, DataForge, EvidenceMode, EvidenceStatus, Language};

use super::{DefinitionRows, WorldRows, read_world, resource_rows};
use crate::CatalogError;
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_origins::CatalogOrigins;
use crate::catalog_projection::{CatalogProjection, CatalogTextRegistry};
use crate::catalog_queries::values_only;
use crate::catalog_query_session::{self, CatalogQuerySource};
use crate::mining_locations::{
    CatalogPublicName, HarvestableLocationValue, MiningGameText, MiningLocationCoverage,
    MiningLocationIssues, MiningLocationOptions, MiningLocationSnapshot, MiningLocationValues,
    MiningResourceType,
};
use crate::texts::{TextSources, Texts};

pub(super) struct MiningProjection {
    definitions: DefinitionRows,
    world: WorldRows,
    resources: Vec<MiningResourceType>,
    public_names: Vec<CatalogPublicName>,
    game_texts: Vec<MiningGameText>,
    origins: CatalogOrigins,
    coverage: MiningLocationCoverage,
}

impl MiningProjection {
    pub(super) fn read(
        archive: &Archive,
        entry: CatalogQuerySource<'_>,
        forge: &DataForge<'_>,
        options: MiningLocationOptions<'_>,
        languages: &[Language],
        mode: EvidenceMode,
    ) -> Result<Self, CatalogError> {
        let cancel = options.cancel;
        let sources = TextSources::read_languages(archive, languages)?;
        let texts = Texts::parse(&sources)?;
        let origins = values_only::origins(mode, archive, entry, &sources)?;
        let input = OriginalCatalogInput::new(forge, &origins);
        let registry = CatalogTextRegistry::default();
        let projection = CatalogProjection::new(&texts, &input, &registry);
        let mut coverage = MiningLocationCoverage {
            language_available: sources.entry(options.language).is_some(),
            archive_inventory_incomplete: mode == EvidenceMode::Checked
                && crate::export_archive_health::inventory(archive).is_some(),
            ..MiningLocationCoverage::default()
        };
        let mut starmap_records = Vec::new();
        let definitions = DefinitionRows::read(
            &input,
            &projection,
            cancel,
            &mut coverage,
            &mut starmap_records,
        )?;
        let resources = resource_rows::read(
            &projection,
            &definitions.mineable_elements,
            cancel,
            &mut coverage,
        )?;
        let world = read_world(
            archive,
            &input,
            &projection,
            starmap_records,
            &definitions.harvestable_provider_presets,
            options,
            &mut coverage,
        )?;
        let text_rows = projection.finish_rows()?;
        Ok(Self {
            definitions,
            world,
            resources,
            public_names: text_rows.public_names.into_iter().map(Into::into).collect(),
            game_texts: text_rows.game_texts.into_iter().map(Into::into).collect(),
            origins,
            coverage,
        })
    }

    pub(super) fn checked(
        self,
        archive: &Archive,
        language: Language,
        cancel: Option<&CancelToken>,
    ) -> Result<MiningLocationSnapshot, CatalogError> {
        let source_inventory = self
            .origins
            .uses
            .finish_with(|| catalog_query_session::checkpoint(cancel))?;
        Ok(MiningLocationSnapshot {
            build: archive.build().cloned(),
            language,
            mineable_elements: self.definitions.mineable_elements,
            mineable_compositions: self.definitions.mineable_compositions,
            harvestable_provider_presets: self.definitions.harvestable_provider_presets,
            harvestable_locations: self.world.locations.logical,
            harvestable_occurrences: self.world.locations.physical,
            starmap_objects: self.world.starmap_objects,
            resource_types: self.resources,
            public_names: self.public_names,
            game_texts: self.game_texts,
            source_inventory,
            coverage: self.coverage,
        })
    }

    pub(super) fn values(self, archive: &Archive, language: Language) -> MiningLocationValues {
        let harvestable_locations = self
            .world
            .locations
            .logical
            .into_iter()
            .map(|location| HarvestableLocationValue {
                location,
                evidence: EvidenceStatus::Unassessed,
            })
            .collect();
        MiningLocationValues {
            build: archive.build().cloned(),
            language,
            mineable_elements: self.definitions.mineable_elements,
            mineable_compositions: self.definitions.mineable_compositions,
            harvestable_provider_presets: self.definitions.harvestable_provider_presets,
            harvestable_locations,
            harvestable_occurrences: self.world.locations.physical,
            starmap_objects: self.world.starmap_objects,
            resource_types: self.resources,
            public_names: self.public_names,
            game_texts: self.game_texts,
            language_available: self.coverage.language_available,
            issues: MiningLocationIssues {
                unreadable_record_headers: self.coverage.unreadable_record_headers,
                unreadable_record_bodies: self.coverage.unreadable_record_bodies,
                unresolved_resource_links: self.coverage.unresolved_resource_links,
                locations_with_unresolved_parent: self.coverage.locations_with_unresolved_parent,
                unreadable_resource_types: self.coverage.unreadable_resource_types,
                unreadable_provider_links: self.coverage.unreadable_provider_links,
                unavailable_placement_occurrences: self.coverage.unavailable_placement_occurrences,
                unreadable_harvest_containers: self.coverage.unreadable_harvest_containers,
                placements_interrupted: self.coverage.placement_inventory_incomplete,
            },
            evidence: EvidenceStatus::Unassessed,
        }
    }
}
