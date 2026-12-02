// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::RecordTree;

use super::projection::SelectedProjection;
use crate::Kind;
use crate::catalog_v3::cargo_globals;
use crate::catalog_v3::law_kinds::LawPick;
use crate::catalog_v3::location_vocabulary::{self, LocationVocabularyPick};
use crate::catalog_v3::medical::medical_tier_config;
use crate::catalog_v3::mineable_element_definition;
use crate::catalog_v3::npc_spawn_definitions::NpcSpawnDefinitionsPick;
use crate::catalog_v3::procedural_planet_audio;
use crate::catalog_v3::starmap_definition_kinds::StarmapDefinitionPick;
use crate::mission_kinds::MissionPick;
use crate::picked::Picked;
use crate::record_observation::RecordObservation;
use crate::scan_health::ScanError;
use crate::source_fields::FieldError;

#[path = "scan_definition_projection/mining_definition.rs"]
mod mining_definition;
#[path = "scan_definition_projection/mission_definition.rs"]
mod mission_definition;
impl<'f> SelectedProjection<'_, '_, '_, 'f> {
    pub(super) fn read_definition(
        &self,
        kind: Kind,
        admission: &RecordObservation<'_, 'f>,
        tree: &RecordTree<'f>,
    ) -> Result<Option<(Picked<'f>, Vec<FieldError>)>, ScanError> {
        Ok(Some(match kind {
            Kind::ExplosionDefinitions => self.explosion_definition(admission, tree)?,
            Kind::InventoryContainers => self.inventory_definition(admission, tree)?,
            Kind::MedicalItemTierConfigs => self.medical_definition(admission, tree)?,
            Kind::ProceduralPlanetAudio => self.planet_audio(admission, tree)?,
            Kind::ResourceNetworkGlobals => self.resource_network_global(admission, tree)?,
            Kind::CargoLoadingGlobals | Kind::ShopCommodityGlobals => cargo_globals::read(
                kind,
                tree,
                &self.projection,
                admission,
                self.scan.options.cancel,
            )?,
            Kind::Factions => self.faction_definition(admission, tree)?,
            Kind::LoadoutAssortments => self.loadout_assortment(admission, tree)?,
            Kind::StarmapTypes | Kind::StarmapPresets | Kind::StarmapAmenities => {
                self.starmap_definition(kind, admission, tree)?
            }
            Kind::NpcArchetypes
            | Kind::NpcClassPools
            | Kind::AutoSpawns
            | Kind::AutoSpawnSets
            | Kind::EncounterIndices => self.npc_spawn_definition(kind, admission, tree)?,
            Kind::BlueprintCategoryLists => self.blueprint_category_list(admission, tree)?,
            Kind::BlueprintCategories => {
                let read = crate::blueprint_category::read(
                    tree,
                    self.scan.original,
                    admission,
                    self.scan.options.cancel,
                )?;
                (Picked::BlueprintCategory(read.value), read.notes)
            }
            Kind::Manufacturers => {
                let read = crate::manufacturer::read(
                    tree,
                    &self.projection,
                    admission,
                    self.scan.options.cancel,
                )?;
                (Picked::Manufacturer(Box::new(read.value)), read.notes)
            }
            Kind::ResourceTypes => self.resource_type_definition(admission, tree)?,
            Kind::ResourceGroups => self.resource_group(admission, tree)?,
            Kind::MineableElements => self.mineable_element(admission, tree)?,
            Kind::RefiningProcesses | Kind::MineableCompositions | Kind::MiningGlobalParams => {
                self.mining_definition(kind, admission, tree)?
            }
            Kind::MissionModuleDeclarations => self.module_declaration(admission, tree)?,
            Kind::MissionItems => self.mission_item_definition(admission, tree)?,
            Kind::CargoManifests => self.cargo_manifest_definition(admission, tree)?,
            _ => return self.read_mission_definition(kind, admission, tree),
        }))
    }

    fn mineable_element(
        &self,
        admission: &RecordObservation<'_, 'f>,
        tree: &RecordTree<'f>,
    ) -> Result<(Picked<'f>, Vec<FieldError>), ScanError> {
        let (value, notes) = mineable_element_definition::read(
            tree,
            &self.projection,
            admission,
            self.scan.options.cancel,
        )?;
        Ok((Picked::Mineable(Box::new(value)), notes))
    }
    fn blueprint_category_list(
        &self,
        admission: &RecordObservation<'_, 'f>,
        tree: &RecordTree<'f>,
    ) -> Result<(Picked<'f>, Vec<FieldError>), ScanError> {
        let read = crate::catalog_v3::blueprint_category_list_read::read(
            tree,
            self.scan.original,
            admission,
            self.scan.options.cancel,
        )?;
        Ok((Picked::BlueprintCategoryList(read.value), read.notes))
    }

    fn resource_type_definition(
        &self,
        admission: &RecordObservation<'_, 'f>,
        tree: &RecordTree<'f>,
    ) -> Result<(Picked<'f>, Vec<FieldError>), ScanError> {
        let read = crate::resource_read::read(
            tree,
            &self.projection,
            self.scan.groups.all_of_resource(&tree.guid()),
            admission,
            self.scan.options.cancel,
        )?;
        Ok((Picked::ResourceType(Box::new(read.value)), read.notes))
    }

    fn faction_identity_definition(
        &self,
        admission: &RecordObservation<'_, 'f>,
        tree: &RecordTree<'f>,
    ) -> Result<(Picked<'f>, Vec<FieldError>), ScanError> {
        let (value, notes) = crate::catalog_v3::faction_identity_definition::read(
            tree,
            &self.projection,
            admission,
            self.scan.options.cancel,
        )?;
        Ok((Picked::FactionIdentity(Box::new(value)), notes))
    }
    fn loadout_assortment(
        &self,
        admission: &RecordObservation<'_, 'f>,
        tree: &RecordTree<'f>,
    ) -> Result<(Picked<'f>, Vec<FieldError>), ScanError> {
        let read = crate::catalog_v3::loadout_assortment_definition::read(
            tree,
            self.projection.original(),
            admission,
            self.scan.options.cancel,
        )?;
        Ok((Picked::LoadoutAssortment(Box::new(read.value)), read.notes))
    }

    fn npc_spawn_definition(
        &self,
        kind: Kind,
        admission: &RecordObservation<'_, 'f>,
        tree: &RecordTree<'f>,
    ) -> Result<(Picked<'f>, Vec<FieldError>), ScanError> {
        let (value, notes) = NpcSpawnDefinitionsPick::read(
            kind,
            tree,
            self.projection.original(),
            admission,
            self.scan.options.cancel,
        )?;
        Ok((Picked::NpcSpawnDefinitions(value), notes))
    }

    fn planet_audio(
        &self,
        admission: &RecordObservation<'_, 'f>,
        tree: &RecordTree<'f>,
    ) -> Result<(Picked<'f>, Vec<FieldError>), ScanError> {
        let (value, notes) = procedural_planet_audio::read(
            tree,
            &self.projection,
            admission,
            self.scan.options.cancel,
        )?;
        Ok((Picked::ProceduralPlanetAudio(Box::new(value)), notes))
    }

    fn medical_definition(
        &self,
        admission: &RecordObservation<'_, 'f>,
        tree: &RecordTree<'f>,
    ) -> Result<(Picked<'f>, Vec<FieldError>), ScanError> {
        let (value, notes) = medical_tier_config::read(
            tree,
            self.projection.original(),
            admission,
            self.scan.options.cancel,
        )?;
        Ok((Picked::MedicalItemTierConfig(Box::new(value)), notes))
    }

    fn read_mission_definition(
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

    fn starmap_definition(
        &self,
        kind: Kind,
        admission: &RecordObservation<'_, 'f>,
        tree: &RecordTree<'f>,
    ) -> Result<(Picked<'f>, Vec<FieldError>), ScanError> {
        let (value, notes) = StarmapDefinitionPick::read(
            kind,
            tree,
            &self.projection,
            admission,
            self.scan.options.cancel,
        )?;
        Ok((Picked::StarmapDefinition(value), notes))
    }

    fn law_definition(
        &self,
        kind: Kind,
        admission: &RecordObservation<'_, 'f>,
        tree: &RecordTree<'f>,
    ) -> Result<(Picked<'f>, Vec<FieldError>), ScanError> {
        let (value, notes) = LawPick::read(
            kind,
            tree,
            &self.projection,
            admission,
            self.scan.options.cancel,
        )?;
        Ok((Picked::Law(value), notes))
    }

    fn explosion_definition(
        &self,
        admission: &RecordObservation<'_, 'f>,
        tree: &RecordTree<'f>,
    ) -> Result<(Picked<'f>, Vec<FieldError>), ScanError> {
        let read = crate::catalog_v3::explosion_definition::read(
            tree,
            &self.projection,
            admission,
            self.scan.options.cancel,
        )?;
        Ok((
            Picked::ExplosionDefinition(Box::new(read.value)),
            read.notes,
        ))
    }

    fn inventory_definition(
        &self,
        admission: &RecordObservation<'_, 'f>,
        tree: &RecordTree<'f>,
    ) -> Result<(Picked<'f>, Vec<FieldError>), ScanError> {
        let (value, notes) = crate::catalog_v3::inventory_container_definition::read(
            tree,
            &self.projection,
            admission,
            self.scan.options.cancel,
        )?;
        Ok((Picked::InventoryContainer(Box::new(value)), notes))
    }

    fn faction_definition(
        &self,
        admission: &RecordObservation<'_, 'f>,
        tree: &RecordTree<'f>,
    ) -> Result<(Picked<'f>, Vec<FieldError>), ScanError> {
        let read = crate::catalog_v3::faction_definition::read(
            tree,
            &self.projection,
            admission,
            self.scan.options.cancel,
        )?;
        Ok((Picked::Faction(Box::new(read.value)), read.notes))
    }

    fn context_definition(
        &self,
        admission: &RecordObservation<'_, 'f>,
        tree: &RecordTree<'f>,
    ) -> Result<(Picked<'f>, Vec<FieldError>), ScanError> {
        let read = crate::catalog_v3::reputation_context_definition::read(
            tree,
            &self.projection,
            admission,
            self.scan.options.cancel,
        )?;
        let picked = MissionPick::Context(Box::new(read.value));
        Ok((Picked::Mission(picked), read.notes))
    }

    fn scope_definition(
        &self,
        admission: &RecordObservation<'_, 'f>,
        tree: &RecordTree<'f>,
    ) -> Result<(Picked<'f>, Vec<FieldError>), ScanError> {
        let read = crate::catalog_v3::reputation_scope_definition::read(
            tree,
            &self.projection,
            admission,
            self.scan.options.cancel,
        )?;
        let picked = MissionPick::Scope(Box::new(read.value));
        Ok((Picked::Mission(picked), read.notes))
    }

    fn standing_definition(
        &self,
        admission: &RecordObservation<'_, 'f>,
        tree: &RecordTree<'f>,
    ) -> Result<(Picked<'f>, Vec<FieldError>), ScanError> {
        let read = crate::catalog_v3::reputation_standing_definition::read(
            tree,
            &self.projection,
            admission,
            self.scan.options.cancel,
        )?;
        let picked = MissionPick::Standing(Box::new(read.value));
        Ok((Picked::Mission(picked), read.notes))
    }

    fn perk_definition(
        &self,
        admission: &RecordObservation<'_, 'f>,
        tree: &RecordTree<'f>,
    ) -> Result<(Picked<'f>, Vec<FieldError>), ScanError> {
        let read = crate::catalog_v3::reputation_perk_list::read(
            tree,
            &self.projection,
            admission,
            self.scan.options.cancel,
        )?;
        let picked = MissionPick::Perks(Box::new(read.value));
        Ok((Picked::Mission(picked), read.notes))
    }

    fn faction_reputation_definition(
        &self,
        admission: &RecordObservation<'_, 'f>,
        tree: &RecordTree<'f>,
    ) -> Result<(Picked<'f>, Vec<FieldError>), ScanError> {
        let read = crate::catalog_v3::reputation_faction_definition::read(
            tree,
            &self.projection,
            admission,
            self.scan.options.cancel,
        )?;
        let picked = MissionPick::Faction(Box::new(read.value));
        Ok((Picked::Mission(picked), read.notes))
    }
}
