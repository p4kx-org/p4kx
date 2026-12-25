// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use p4kx_assembly::{ArchiveFiles, Entities, EntityNode, LoadoutResolver, VehicleImplementation};
use p4kx_extraction::{CancelToken, EvidenceStatus, RecordTree};

use super::super::variants;
use super::{Owner, OwnerGroups, Query, checkpoint};
use crate::Playability;
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_origins::CatalogOrigins;
use crate::catalog_projection::{CatalogProjection, CatalogTextRegistry};
use crate::catalog_queries::ship_index::{ShipIndexValue, ShipIndexValues, ShipValues};
use crate::catalog_queries::ship_source_values::{
    ShipMassValue, ShipSourceValue, ShipSourceValues,
};
use crate::catalog_queries::{CatalogRecordCoverage, DatasetAvailability, ValueSelection};
use crate::catalog_v3::authored_fields::ship_source_read::{self, Direct, SourceFields, index};
use crate::loadout::ledger::tag_words;
use crate::playability_rules::{Evidence, ShipDependencies};
use crate::record_observation::RecordObservation;
use crate::ship_base::{GridValues, PhysicalMeasurements};
use crate::{CatalogError, Kind, record_fields};

#[cfg(test)]
#[path = "equipment_ship_comparison_tests.rs"]
mod comparison_tests;

impl Query<'_> {
    pub(in super::super) fn run_index_values<T>(
        self,
        inspect: impl FnOnce(ShipIndexValues<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.run_values::<Index, T>(inspect, |_, _, _| Ok(()))
    }

    pub(in super::super) fn run_source_values<T>(
        self,
        inspect: impl FnOnce(ShipSourceValues<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.run_values::<Sources, T>(inspect, |_, _, _| Ok(()))
    }

    pub(in super::super) fn run_ship_values<T>(
        self,
        inspect: impl FnOnce(ShipSourceValues<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.run_values::<Sources, T>(inspect, |query, input, rows| {
            variants::project_values(query.archive, input, rows, query.cancel)
        })
    }

    fn run_values<P: Profile, T>(
        self,
        inspect: impl FnOnce(Snapshot<'_, P>) -> T,
        finish: impl FnOnce(
            &Self,
            &OriginalCatalogInput<'_, '_>,
            &mut [P::Row<'_>],
        ) -> Result<(), CatalogError>,
    ) -> Result<T, CatalogError> {
        checkpoint(self.cancel)?;
        let localized;
        let mut groups = self.owners()?;
        let mut owners = Vec::new();
        groups.fill(&mut owners, self.cancel)?;
        let mut result = ShipValues {
            game_texts: Vec::new(),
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
            self.project_values::<P>(&mut groups, owners, &projection, &mut result)?;
            finish(&self, &input, &mut result.rows)?;
            let rows = projection.finish_rows()?;
            result.public_names = rows.public_names;
            result.game_texts = rows.game_texts;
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

    fn project_values<'source, P: Profile>(
        &self,
        groups: &mut OwnerGroups<'source>,
        mut owners: Vec<Owner<'source>>,
        projection: &CatalogProjection<'_, 'source>,
        result: &mut Snapshot<'source, P>,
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
                let admission = RecordObservation::project(input, &owner.record)?;
                let fields = P::read(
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
                result.rows.push(P::row(
                    fields,
                    &owner.tree,
                    &root,
                    &mut grids,
                    input,
                    self.cancel,
                )?);
            }
            owners.clear();
            groups.fill(&mut owners, self.cancel)?;
        }
        Ok(())
    }
}

type Snapshot<'source, P> = ShipValues<'source, <P as Profile>::Row<'source>>;

trait Profile {
    type Fields<'source>;
    type Row<'source>;

    fn read<'source>(
        tree: &RecordTree<'source>,
        projection: &CatalogProjection<'_, 'source>,
        admission: &RecordObservation<'_, 'source>,
        evidence: &Evidence,
        cancel: Option<&CancelToken>,
    ) -> Result<Self::Fields<'source>, CatalogError>;
    fn row<'source, 'grid>(
        fields: Self::Fields<'source>,
        tree: &RecordTree<'source>,
        root: &EntityNode,
        grids: &mut GridValues<'grid>,
        input: &OriginalCatalogInput<'grid, 'grid>,
        cancel: Option<&CancelToken>,
    ) -> Result<Self::Row<'source>, CatalogError>;
}

struct Index;

impl Profile for Index {
    type Fields<'source> = index::IndexFields<'source, Option<Playability>>;
    type Row<'source> = ShipIndexValue<'source>;

    fn read<'source>(
        tree: &RecordTree<'source>,
        projection: &CatalogProjection<'_, 'source>,
        admission: &RecordObservation<'_, 'source>,
        evidence: &Evidence,
        cancel: Option<&CancelToken>,
    ) -> Result<Self::Fields<'source>, CatalogError> {
        index::values(tree, projection, admission, evidence, cancel)
    }

    fn row<'source, 'grid>(
        fields: Self::Fields<'source>,
        tree: &RecordTree<'source>,
        root: &EntityNode,
        grids: &mut GridValues<'grid>,
        input: &OriginalCatalogInput<'grid, 'grid>,
        cancel: Option<&CancelToken>,
    ) -> Result<Self::Row<'source>, CatalogError> {
        Ok(ShipIndexValue {
            record_index: tree.record_index(),
            guid: tree.guid(),
            class_name: record_fields::class_name(tree),
            name: fields.name,
            manufacturer_guid: fields.manufacturer_guid,
            attachment_tags: fields.attachment_tags,
            playability: fields.details,
            cargo: grids.read(root, input, cancel, None)?,
            evidence: EvidenceStatus::Unassessed,
        })
    }
}

struct Sources;

impl Profile for Sources {
    type Fields<'source> = SourceFields<'source, Direct<'source>>;
    type Row<'source> = ShipSourceValue<'source>;

    fn read<'source>(
        tree: &RecordTree<'source>,
        projection: &CatalogProjection<'_, 'source>,
        admission: &RecordObservation<'_, 'source>,
        evidence: &Evidence,
        cancel: Option<&CancelToken>,
    ) -> Result<Self::Fields<'source>, CatalogError> {
        ship_source_read::values(tree, projection, admission, evidence, cancel)
    }

    fn row<'source, 'grid>(
        fields: Self::Fields<'source>,
        tree: &RecordTree<'source>,
        root: &EntityNode,
        grids: &mut GridValues<'grid>,
        input: &OriginalCatalogInput<'grid, 'grid>,
        cancel: Option<&CancelToken>,
    ) -> Result<Self::Row<'source>, CatalogError> {
        let vehicle = root.vehicle();
        let measured = PhysicalMeasurements::read(tree, vehicle, fields.details.physics_mass);
        let tag_source = vehicle.filter(|selected| !selected.modification_failed());
        let mut mounts = Vec::new();
        let cargo = grids.read(root, input, cancel, Some(&mut mounts))?;
        let presentation = fields.presentation;
        Ok(ShipSourceValue {
            source: fields.header,
            name: presentation.name,
            description: presentation.description,
            role: presentation.role,
            career: presentation.career,
            radar_properties: fields.radar_properties,
            crew_size: fields.crew_size,
            vehicle_manufacturer: presentation.vehicle_manufacturer,
            attachment_manufacturer: presentation.attachment_manufacturer,
            vehicle_definition: fields.details.definition,
            definition_prefix_complete: fields.details.definition_prefix_complete,
            variant: None,
            vehicle_kind: measured.kind,
            size: presentation.size,
            item_port_tags: tag_source
                .and_then(|v| v.item_port_tags_source().0)
                .map(tag_words),
            required_item_tags: tag_source
                .and_then(|v| v.required_item_tags_source().0)
                .map(tag_words),
            mass: measured.mass.map(|(kg, basis)| ShipMassValue { kg, basis }),
            hull_health: measured.hull_health,
            running_gear: vehicle
                .and_then(VehicleImplementation::running_gear)
                .cloned()
                .map(Box::new),
            cargo,
            mounts,
            insurance: fields.insurance,
            playability: fields.details.playability,
            playability_inputs: fields.playability_inputs,
            evidence: EvidenceStatus::Unassessed,
        })
    }
}
