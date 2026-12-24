// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

#[path = "mission_contract_origins.rs"]
pub(crate) mod origins;

use p4kx_extraction::{CancelToken, Guid, RecordTree, SourcedValue, StructValue};

use crate::CatalogError;
use crate::catalog_projection::CatalogProjection;
use crate::catalog_read::original::OriginalFlowFields;
use crate::catalog_text_contract::GameTextRef;
use crate::catalog_v3::mission_sources::local_contract_generator_configuration::LocalContractGeneratorConfiguration;
use crate::contract_missions::{ContractBase, ContractFaction, PickupPlace};
use crate::contract_offer::OfferedAt;
use crate::guid_text::CatalogGuid;
use crate::mission_cooldown::PreparedCooldown;
use crate::mission_facts::{Levels, PreparedFacts};
use crate::mission_generator::{ContractOccurrence, ContractOwner, ContractSelection};
use crate::mission_giver;
use crate::mission_hauling_levels::HaulingLevels;
use crate::mission_index::{Broker, MissionIndex, Template};
use crate::mission_intros::PendingContract;
use crate::mission_layers::Layer;
use crate::mission_places::{Places, Prerequisites, Where};
use crate::mission_property_set_registry::MissionPropertySetRegistry;
use crate::mission_results::link;
use crate::mission_shared::{Found, Rewards, Shared};
use crate::mission_text_inputs::{
    BrokerTexts, LayerKind, LayerTexts, TemplateTexts, TextDependencyLinks,
};
use crate::mission_titles::{self, Dependencies, Inputs, Layers, MissionTitles};
use crate::record_fields::{boolean, reference, text};
use crate::record_read::ReadError;
use crate::spawn_layers::HandlerSpawns;

/// Shared source context for deriving contract rows.
pub(crate) struct MissionEntryContext<'x, 'f> {
    pub(crate) index: &'x MissionIndex<'f>,
    pub(crate) projection: &'x CatalogProjection<'x, 'f>,
    pub(crate) places: &'x Places<'x, 'f>,
    pub(crate) cancel: Option<&'x CancelToken>,
}

/// The original authored source of one contract and its sub-contract rows.
pub(crate) struct MissionEntrySource<'t, 'f> {
    pub(crate) tree: &'t RecordTree<'f>,
    pub(crate) handler: &'t StructValue<'f>,
    pub(crate) handler_index: usize,
    pub(crate) local: Option<&'t LocalContractGeneratorConfiguration<'f>>,
    pub(crate) handler_layer: &'t Layer<'f>,
    pub(crate) handler_texts: &'t LayerTexts<'f>,
    pub(crate) handler_where: &'t Where,
    pub(crate) spawns: &'t HandlerSpawns<'t, 't, 'f>,
    pub(crate) contract: &'t StructValue<'f>,
    pub(crate) name: Option<&'f str>,
    pub(crate) property_sets: &'t MissionPropertySetRegistry<'t, 'f>,
}

impl<'t, 'f> MissionEntrySource<'t, 'f> {
    /// Appends the entries of the contract and its sub contracts and returns how many sub
    /// contracts were left out.
    pub(crate) fn entries(
        &self,
        context: &MissionEntryContext<'_, 'f>,
        owner: &ContractOwner<'_, '_, '_, 'f>,
        out: &mut Vec<PendingContract<'f>>,
    ) -> Result<usize, ReadError> {
        let contract_where = Where::read(Some(self.contract), "additionalPrerequisites");
        let template = reference(Some(self.contract), "template").map(|guid| guid.0);
        let (template_data, broker) = self.linked_dependencies(context, template)?;
        let contract_layer = Layer::read(self.contract, LayerKind::Contract, owner.fields())?;
        let spawn_levels = self.spawns.contract(
            self.contract,
            template_data.and_then(|data| data.spawns.as_ref()),
        )?;
        let prepared_texts =
            PreparedContractTexts::read(self, owner, context, template_data, broker)?;
        let (cooldown, prepared_facts) = self.prepare_facts(owner, context)?;
        let mut origins = self.parent_origins(owner.fields(), prepared_facts.preview.origin())?;
        let shared = Shared::read(owner.fields(), self.handler, self.contract, &mut origins)?;
        let make = |sub: Option<&'t StructValue<'f>>| -> Result<PendingContract<'f>, ReadError> {
            let spawns = spawn_levels.resolve(sub)?;
            let property_set_guids = self.property_sets.links(self.handler, self.contract, sub)?;
            let sub_layer = sub
                .map(|sub| Layer::read(sub, LayerKind::SubContract, owner.fields()))
                .transpose()?;
            let levels = Levels {
                sub: sub_layer.as_ref(),
                contract: &contract_layer,
                handler: self.handler_layer,
            };
            let facts = shared.facts.facts(prepared_facts.resolve(sub)?);
            let requirements = shared.facts.requirements.row(owner.fields(), sub)?;
            let (pickup, offered_at) = self.places(sub, &contract_where, broker, context)?;
            let selection = owner.selection(sub)?;
            let (titles, contractor) =
                prepared_texts.project(selection.source.clone(), sub, owner, context)?;
            let base = self.entry(
                (sub, selection),
                &levels,
                template,
                (template_data, broker),
                (
                    &shared,
                    Found {
                        origins: origins.clone(),
                        preview: prepared_facts.preview.value().copied(),
                        pickup,
                        offered_at,
                        contractor,
                        facts,
                        cooldown: cooldown.resolve(sub)?,
                        spawns,
                        property_set_guids,
                    },
                ),
                (context, owner.fields()),
            )?;
            Ok(PendingContract {
                base,
                titles,
                requirements: requirements.intros,
                completion_selection_complete: requirements.complete,
                completion_requirements: requirements.groups,
            })
        };
        self.append_entries(out, make)
    }

    fn linked_dependencies<'context>(
        &self,
        context: &'context MissionEntryContext<'_, 'f>,
        template: Option<Guid>,
    ) -> Result<(Option<&'context Template<'f>>, Option<&'context Broker<'f>>), ReadError> {
        let template = template
            .map(|guid| context.index.lookup_template(guid))
            .transpose()?
            .flatten();
        let broker = reference(Some(self.contract), "missionBrokerEntry")
            .map(|guid| context.index.lookup_broker(guid.0))
            .transpose()?
            .flatten();
        Ok((template, broker))
    }

    fn prepare_facts<'fields, 'scope, 'read>(
        &self,
        owner: &ContractOwner<'fields, 'scope, 'read, 'f>,
        context: &MissionEntryContext<'_, 'f>,
    ) -> Result<
        (
            PreparedCooldown<'fields, 'scope, 'read, 'f>,
            PreparedFacts<'fields, 'scope, 'read, 'f>,
        ),
        ReadError,
    > {
        let fields = owner.fields();
        let cooldown = PreparedCooldown::read(fields, self.handler, self.contract)?;
        let layered = PreparedFacts::read(
            fields,
            (self.handler, self.contract),
            (context.index, context.projection.origins()),
        )?;
        Ok((cooldown, layered))
    }

    fn append_entries(
        &self,
        out: &mut Vec<PendingContract<'f>>,
        make: impl Fn(Option<&'t StructValue<'f>>) -> Result<PendingContract<'f>, ReadError>,
    ) -> Result<usize, ReadError> {
        crate::mission_generator::entries::rows(self.tree, self.contract, |sub| {
            out.push(make(sub)?);
            Ok(())
        })
    }
    /// Returns the pickup places and where the contract or its sub contract `sub` is offered.
    fn places(
        &self,
        sub: Option<&StructValue<'f>>,
        contract_where: &Where,
        broker: Option<&Broker<'f>>,
        context: &MissionEntryContext<'_, 'f>,
    ) -> Result<(Vec<PickupPlace<'f>>, OfferedAt<'f>), ReadError> {
        let own = sub.map(|sub| Where::read(Some(sub), "additionalPrerequisites"));
        context.places.locate(
            context.index,
            &Prerequisites {
                own: own.as_ref(),
                inherited: [contract_where, self.handler_where],
            },
            broker.and_then(|broker| broker.location),
        )
    }

    fn entry(
        &self,
        (sub, selection): (Option<&StructValue<'f>>, ContractSelection),
        levels: &Levels<'_, 'f>,
        template: Option<Guid>,
        (template_data, broker): (Option<&Template<'f>>, Option<&Broker<'f>>),
        (shared, found): (&Shared<'f>, Found<'f>),
        (context, fields): (
            &MissionEntryContext<'_, 'f>,
            &OriginalFlowFields<'_, '_, 'f>,
        ),
    ) -> Result<ContractBase<'f>, ReadError> {
        let (faction, rewards) = self.faction_rewards(context, fields, sub)?;
        let mission_type = selected_mission_type(levels, template_data, broker);
        let mut field_origins = found.origins;
        let (calculated, origin) = rewards.calculated_on_success;
        if fields.collects_evidence() {
            origins::add(&mut field_origins, "/hasCalculatedRewardOnSuccess", origin)?;
        }
        let standing_requirements =
            shared
                .standing
                .requirements_of(fields, sub, &mut field_origins)?;
        Ok(ContractBase {
            field_origins,
            source: selection.source,
            guid: selection.guid,
            sub_contract_guid: selection.sub_contract_guid,
            record_guid: CatalogGuid(self.tree.guid()),
            record_path: self.tree.record_path(),
            debug_name: self.name,
            handler: text(Some(self.handler), "debugName"),
            handler_index: self.handler_index,
            template_pre_show_objectives: found.preview,
            has_calculated_reward_on_success: calculated,
            handler_not_for_release: boolean(Some(self.handler), "notForRelease"),
            handler_work_in_progress: boolean(Some(self.handler), "workInProgress"),
            mission_board_availability: self
                .local
                .and_then(|row| row.mission_board_availability()?.value().copied()),
            local_generator_scope: self.local.and_then(|row| row.scope()?.value().copied()),
            template_guid: template.map(CatalogGuid),
            broker_entry_guid: reference(Some(self.contract), "missionBrokerEntry"),
            not_for_release: boolean(Some(self.contract), "notForRelease"),
            work_in_progress: boolean(Some(self.contract), "workInProgress"),
            mission_type_guid: mission_type.map(CatalogGuid),
            mission_type: mission_type_name(context, mission_type)?,
            contractor: found.contractor,
            faction,
            pickup_places: found.pickup,
            offered_at: found.offered_at,
            giver_faction: rewards.giver_faction,
            blueprint_rewards: rewards.blueprints,
            item_reward_results: rewards.item_results,
            reputation_gains: rewards.gains,
            min_standing_guid: shared.standing.min,
            max_standing_guid: shared.standing.max,
            standing_requirements,
            cooldown: found.cooldown,
            facts: found.facts,
            ship_spawns: found.spawns.ship_spawns,
            npc_spawns: found.spawns.npc_spawns,
            entity_spawns: found.spawns.entity_spawns,
            location_queries: found.spawns.location_queries,
            property_set_guids: found.property_set_guids,
            location_prerequisites: found.spawns.location_prerequisites,
            hauling_orders: HaulingLevels::of(levels, template_data, broker)
                .orders(fields, self.contract)?,
            fixed_rewards: shared.fixed_rewards.clone(),
        })
    }

    fn faction_rewards(
        &self,
        context: &MissionEntryContext<'_, 'f>,
        fields: &OriginalFlowFields<'_, '_, 'f>,
        sub: Option<&StructValue<'f>>,
    ) -> Result<(Option<ContractFaction<'f>>, Rewards<'f>), ReadError> {
        let faction = link(self.handler, "factionReputation")
            .map(|link| mission_giver::faction(link, context.index, context.projection))
            .transpose()?;
        let rewards = Rewards::read(
            (self.handler, self.contract, sub),
            faction.as_ref(),
            context.index,
            (fields, context.projection),
        )?;
        Ok((faction, rewards))
    }
}

fn mission_type_name(
    context: &MissionEntryContext<'_, '_>,
    mission_type: Option<Guid>,
) -> Result<Option<SourcedValue<GameTextRef>>, ReadError> {
    let key = mission_type
        .map(|guid| context.index.lookup_mission_type_name(guid))
        .transpose()?
        .flatten();
    Ok(key
        .map(|key| context.projection.finish_protected_key(key.clone()))
        .transpose()?)
}

struct PreparedContractTexts<'read, 'source> {
    handler: &'read LayerTexts<'source>,
    contract: LayerTexts<'source>,
    links: TextDependencyLinks,
    template: Option<&'read TemplateTexts<'source>>,
    broker: Option<&'read BrokerTexts<'source>>,
}

impl<'read, 'source> PreparedContractTexts<'read, 'source> {
    fn read(
        source: &MissionEntrySource<'read, 'source>,
        owner: &ContractOwner<'_, '_, '_, 'source>,
        context: &MissionEntryContext<'_, 'source>,
        template: Option<&'read Template<'source>>,
        broker: Option<&'read Broker<'source>>,
    ) -> Result<Self, CatalogError> {
        let origins = context.projection.origins();
        let contract_texts = LayerTexts::read(
            owner.fields(),
            origins,
            source.contract,
            LayerKind::Contract,
        )?;
        let links = TextDependencyLinks::read(owner.fields(), origins, source.contract)?;
        Ok(Self {
            handler: source.handler_texts,
            contract: contract_texts,
            links,
            template: template.and_then(|template| template.texts.as_ref()),
            broker: broker.and_then(|broker| broker.texts.as_ref()),
        })
    }

    fn project(
        &self,
        occurrence: ContractOccurrence,
        sub: Option<&StructValue<'source>>,
        owner: &ContractOwner<'_, '_, '_, 'source>,
        context: &MissionEntryContext<'_, 'source>,
    ) -> Result<(MissionTitles<'source>, SourcedValue<GameTextRef>), ReadError> {
        let origins = context.projection.origins();
        let sub_texts = sub
            .map(|sub| LayerTexts::read(owner.fields(), origins, sub, LayerKind::SubContract))
            .transpose()?;
        let layers = Layers {
            sub: sub_texts.as_ref(),
            contract: &self.contract,
            handler: self.handler,
        };
        let dependencies = Dependencies {
            template: self.template,
            broker: self.broker,
            links: &self.links,
        };
        let inputs = Inputs {
            projection: context.projection,
            index: context.index,
            cancel: context.cancel,
        };
        let titles = mission_titles::titles(occurrence, &layers, &dependencies, &inputs)?;
        let contractor = mission_titles::contractor(&layers, context.projection)?;
        Ok((titles, contractor))
    }
}

fn selected_mission_type(
    levels: &Levels<'_, '_>,
    template: Option<&Template<'_>>,
    broker: Option<&Broker<'_>>,
) -> Option<Guid> {
    levels
        .iter()
        .find_map(|level| level.mission_type)
        .or_else(|| template.and_then(|template| template.mission_type))
        .or_else(|| broker.and_then(|broker| broker.mission_type))
}
