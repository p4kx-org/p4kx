// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::RecordTree;

use super::SelectedProjection;
use crate::Kind;
use crate::catalog_v3::location_vocabulary::{self, LocationVocabularyPick};
use crate::catalog_v3::{cargo_manifest, mission_locality_definition};
use crate::mission_kinds::MissionPick;
use crate::picked::Picked;
use crate::record_observation::RecordObservation;
use crate::scan_health::ScanError;
use crate::source_fields::FieldError;

impl<'f> SelectedProjection<'_, '_, '_, 'f> {
    pub(super) fn read_mission_definition(
        &self,
        kind: Kind,
        admission: &RecordObservation<'_, 'f>,
        tree: &RecordTree<'f>,
    ) -> Result<Option<(Picked<'f>, Vec<FieldError>)>, ScanError> {
        let projection = match kind {
            Kind::MissionTypes => self.mission_type_definition(admission, tree)?,
            Kind::MissionLocalities => self.mission_locality_definition(admission, tree)?,
            Kind::FactionReputations => self.faction_reputation_definition(admission, tree)?,
            Kind::FactionIdentities => self.faction_identity_definition(admission, tree)?,
            Kind::Infractions
            | Kind::InfractionSets
            | Kind::Jurisdictions
            | Kind::SecurityNetworkManifests => self.law_definition(kind, admission, tree)?,
            Kind::ReputationContexts => self.context_definition(admission, tree)?,
            Kind::ReputationScopes => self.scope_definition(admission, tree)?,
            Kind::ReputationStandings => self.standing_definition(admission, tree)?,
            Kind::ReputationPerks => self.perk_definition(admission, tree)?,
            Kind::ReputationTriggerRecords => {
                let read = crate::catalog_v3::sandbox_trigger_record_definition::read(
                    tree,
                    &self.projection,
                    admission,
                    self.scan.options.cancel,
                )?;
                let picked = MissionPick::SandboxTriggerRecord(Box::new(read.value));
                (Picked::Mission(picked), read.notes)
            }
            Kind::ReputationRewardAmounts => {
                let read = crate::catalog_v3::reputation_reward_amount_definition::read(
                    tree,
                    self.projection.original(),
                    admission,
                    self.scan.options.cancel,
                )?;
                let picked = MissionPick::RewardAmount(Box::new(read.value));
                (Picked::Mission(picked), read.notes)
            }
            Kind::MissionScenarios => {
                let (definition, notes) = crate::catalog_v3::mission_scenario_definition::read(
                    tree,
                    &self.projection,
                    admission,
                    self.scan.options.cancel,
                )?;
                (
                    Picked::Mission(MissionPick::ScenarioDefinition(Box::new(definition))),
                    notes,
                )
            }
            _ if location_vocabulary::source_type(kind).is_some() => {
                let (value, notes) = LocationVocabularyPick::read(
                    kind,
                    tree,
                    &self.projection,
                    admission,
                    self.scan.options.cancel,
                )?;
                (Picked::LocationVocabulary(value), notes)
            }
            _ => return Ok(None),
        };
        Ok(Some(projection))
    }

    fn mission_type_definition(
        &self,
        admission: &RecordObservation<'_, 'f>,
        tree: &RecordTree<'f>,
    ) -> Result<(Picked<'f>, Vec<FieldError>), ScanError> {
        let definition = crate::mission_data::mission_type(
            tree,
            &self.projection,
            admission,
            self.scan.options.cancel,
        )?;
        Ok((
            Picked::Mission(MissionPick::Type(Box::new(definition))),
            Vec::new(),
        ))
    }

    fn mission_locality_definition(
        &self,
        admission: &RecordObservation<'_, 'f>,
        tree: &RecordTree<'f>,
    ) -> Result<(Picked<'f>, Vec<FieldError>), ScanError> {
        let (definition, notes) = mission_locality_definition::read(
            tree,
            self.projection.original(),
            admission,
            self.scan.options.cancel,
        )?;
        Ok((
            Picked::Mission(MissionPick::Locality(Box::new(definition))),
            notes,
        ))
    }

    pub(super) fn mission_item_definition(
        &self,
        admission: &RecordObservation<'_, 'f>,
        tree: &RecordTree<'f>,
    ) -> Result<(Picked<'f>, Vec<FieldError>), ScanError> {
        let (definition, notes) = crate::catalog_v3::mission_sources::item_definition::read(
            tree,
            &self.projection,
            admission,
            self.scan.options.cancel,
        )?;
        Ok((
            Picked::Mission(MissionPick::Item(Box::new(definition))),
            notes,
        ))
    }

    pub(super) fn cargo_manifest_definition(
        &self,
        admission: &RecordObservation<'_, 'f>,
        tree: &RecordTree<'f>,
    ) -> Result<(Picked<'f>, Vec<FieldError>), ScanError> {
        let (definition, notes) = cargo_manifest::read(
            tree,
            self.projection.original(),
            admission,
            self.scan.options.cancel,
        )?;
        Ok((
            Picked::Mission(MissionPick::Manifest(Box::new(definition))),
            notes,
        ))
    }

    pub(super) fn module_declaration(
        &self,
        admission: &RecordObservation<'_, 'f>,
        tree: &RecordTree<'f>,
    ) -> Result<(Picked<'f>, Vec<FieldError>), ScanError> {
        let (definition, notes) = crate::catalog_v3::mission_sources::module_declaration::read(
            tree,
            &self.projection,
            admission,
            self.scan.options.cancel,
        )?;
        Ok((
            Picked::Mission(MissionPick::ModuleDeclaration(Box::new(definition))),
            notes,
        ))
    }
}
