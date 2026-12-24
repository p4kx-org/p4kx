// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use p4kx_assembly::{ArchiveFiles, Entities, LoadoutResolver};
use p4kx_extraction::{CancelToken, EvidenceStatus};

use super::{Owner, OwnerGroups, Query, checkpoint};
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_origins::CatalogOrigins;
use crate::catalog_projection::{CatalogProjection, CatalogTextRegistry};
use crate::catalog_queries::ship_index::{ShipIndexValue, ShipIndexValues};
use crate::catalog_queries::{CatalogRecordCoverage, DatasetAvailability, ValueSelection};
use crate::catalog_v3::authored_fields::ship_source_read::index;
use crate::playability_rules::ShipDependencies;
use crate::record_observation::RecordObservation;
use crate::ship_base::GridValues;
use crate::{CatalogError, Kind, record_fields};

impl Query<'_> {
    pub(in super::super) fn run_index_values<T>(
        self,
        inspect: impl FnOnce(ShipIndexValues<'_>) -> T,
    ) -> Result<T, CatalogError> {
        checkpoint(self.cancel)?;
        let localized;
        let mut groups = self.owners()?;
        let mut owners = Vec::new();
        groups.fill(&mut owners, self.cancel)?;
        let mut result = ShipIndexValues {
            build: self.archive.build().cloned(),
            availability: DatasetAvailability::Available,
            requested_languages: self.languages.to_vec(),
            available_languages: Vec::new(),
            public_names: Vec::new(),
            localization_notes: Vec::new(),
            rows: Vec::new(),
            failed_roots: Vec::new(),
            selection: ValueSelection::physical(CatalogRecordCoverage::default()),
            evidence: EvidenceStatus::Unassessed,
        };
        if !owners.is_empty() {
            localized = self.entry.localization(self.archive, self.languages)?;
            let sources = localized.sources();
            checkpoint(self.cancel)?;
            let origins =
                CatalogOrigins::for_text_values(self.archive, self.entry.entry(), sources)?;
            let input = OriginalCatalogInput::new(self.forge, &origins);
            let texts = localized.parse()?;
            let registry = CatalogTextRegistry::default();
            let projection =
                CatalogProjection::new(&texts, &input, &registry).for_kind(Kind::Ships);
            self.project_values(&mut groups, owners, &projection, &mut result)?;
            result.public_names = projection.finish_public_names()?;
            result.available_languages = self
                .languages
                .iter()
                .copied()
                .filter(|language| sources.entry(*language).is_some())
                .collect();
            result.localization_notes = texts.notes().to_vec();
        }
        if result.rows.is_empty() {
            result.availability = self.declared_availability();
        }
        result.selection = ValueSelection::physical(groups.finish());
        checkpoint(self.cancel)?;
        Ok(inspect(result))
    }

    fn project_values<'source>(
        &self,
        groups: &mut OwnerGroups<'source>,
        mut owners: Vec<Owner<'source>>,
        projection: &CatalogProjection<'_, 'source>,
        result: &mut ShipIndexValues<'source>,
    ) -> Result<(), CatalogError> {
        let input = projection.original();
        let files = ArchiveFiles::new(self.archive);
        let entities = Arc::new(Entities::new(self.forge));
        let stop = || self.cancel.is_some_and(CancelToken::is_cancelled);
        let mut resolver = LoadoutResolver::with_entities(entities)
            .with_files(&files)
            .stopping_at_docked_vehicles();
        if self.cancel.is_some() {
            resolver = resolver.with_stop(&stop);
        }
        if groups.is_batched() {
            resolver = resolver.retiring_single_use_fleet_vehicles();
        }
        let mut grids = GridValues::default();
        let mut dependencies = ShipDependencies::new(input);
        while !owners.is_empty() {
            dependencies.prepare(owners.iter().map(|owner| &owner.tree), self.cancel)?;
            for owner in &owners {
                checkpoint(self.cancel)?;
                let record_index = owner.record.index();
                let admission = RecordObservation::capture(input, &owner.record)?;
                let fields = index::values(
                    &owner.tree,
                    projection,
                    &admission,
                    dependencies.evidence(),
                    self.cancel,
                )?;
                let loadout = resolver.resolve_tree(&owner.record, &owner.tree);
                checkpoint(self.cancel)?;
                let Ok(root) = loadout else {
                    result.failed_roots.push(record_index);
                    continue;
                };
                let cargo = grids.read(&root, input, self.cancel)?;
                result.rows.push(ShipIndexValue {
                    record_index,
                    guid: owner.tree.guid(),
                    class_name: record_fields::class_name(&owner.tree),
                    name: fields.name,
                    manufacturer_guid: fields.manufacturer_guid,
                    attachment_tags: fields.attachment_tags,
                    playability: fields.details,
                    cargo,
                    evidence: EvidenceStatus::Unassessed,
                });
            }
            owners.clear();
            groups.fill(&mut owners, self.cancel)?;
        }
        Ok(())
    }
}
