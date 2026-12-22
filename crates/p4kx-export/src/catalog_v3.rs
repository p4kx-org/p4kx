// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

#[path = "catalog_numeric_modules.rs"]
mod catalog_numeric_modules;
pub(crate) use catalog_numeric_modules::{
    catalog_number_capture, catalog_number_diagnostics, catalog_number_health, number_position,
    resource_float, resource_integer, resource_number, resource_value_read,
};
#[path = "durability_damage.rs"]
mod authored_damage;
#[path = "authored_explosion.rs"]
mod authored_explosion;
#[path = "durability_observed.rs"]
pub(crate) mod authored_fields;
#[path = "durability_link.rs"]
mod authored_link;
#[path = "authored_nodes.rs"]
mod authored_nodes;
#[path = "cargo_manifest.rs"]
pub(crate) mod cargo_manifest;
#[path = "catalog_harvest_modules.rs"]
pub(crate) mod catalog_harvest_modules;

#[path = "catalog_industry_modules.rs"]
pub(crate) mod industry_modules;
pub(crate) use industry_modules::{
    blueprint_category_list, blueprint_category_list_read, crafting_global,
    mineable_composition_definition, mineable_element_definition, mineable_entity_definition,
    mining_process_catalog,
};
#[path = "faction_definition.rs"]
pub(crate) mod faction_definition;
#[path = "faction_identity_definition.rs"]
pub(crate) mod faction_identity_definition;
#[path = "reputation_faction_definition.rs"]
pub(crate) mod reputation_faction_definition;
#[path = "reputation_perk.rs"]
pub(crate) mod reputation_perk;
#[path = "reputation_perk_list.rs"]
pub(crate) mod reputation_perk_list;
#[path = "reputation_relation.rs"]
pub(crate) mod reputation_relation;
#[path = "reputation_reward_amount_definition.rs"]
pub(crate) mod reputation_reward_amount_definition;
#[path = "reputation_trigger_configuration.rs"]
pub(crate) mod reputation_trigger_configuration;
#[path = "sandbox_trigger.rs"]
pub(crate) mod sandbox_trigger;
#[path = "sandbox_trigger_record_definition.rs"]
pub(crate) mod sandbox_trigger_record_definition;

#[path = "auto_spawn_class.rs"]
mod auto_spawn_class;
#[path = "auto_spawn_data.rs"]
mod auto_spawn_data;
#[path = "auto_spawn_definition.rs"]
mod auto_spawn_definition;
#[path = "catalog_placements.rs"]
pub(crate) mod catalog_placements;
#[path = "explosion_definition.rs"]
pub(crate) mod explosion_definition;
#[path = "facility_instance.rs"]
pub(crate) mod facility_instance;
#[path = "facility_loadout_placements.rs"]
pub(crate) mod facility_loadout_placements;
#[path = "flare_library.rs"]
pub(crate) mod flare_library;
#[path = "infraction_definition.rs"]
pub(crate) mod infraction_definition;
#[path = "infraction_parameters.rs"]
pub(crate) mod infraction_parameters;
#[path = "jurisdiction_definition.rs"]
pub(crate) mod jurisdiction_definition;
#[path = "law_kinds.rs"]
pub(crate) mod law_kinds;
#[path = "loadout_assortment_definition.rs"]
pub(crate) mod loadout_assortment_definition;
#[path = "loadout_position.rs"]
mod loadout_position;
#[path = "location_classification.rs"]
pub(crate) mod location_classification;
#[path = "location_entity_declaration.rs"]
pub(crate) mod location_entity_declaration;
#[path = "location_inventory_definition.rs"]
pub(crate) mod location_inventory_definition;
#[path = "location_vocabulary.rs"]
pub(crate) mod location_vocabulary;
#[path = "location_vocabulary_definition.rs"]
pub(crate) mod location_vocabulary_definition;
#[path = "mission_locality_definition.rs"]
pub(crate) mod mission_locality_definition;
#[path = "mission_scenario_definition.rs"]
pub(crate) mod mission_scenario_definition;
#[path = "npc_spawn_definition.rs"]
mod npc_spawn_definition;
#[path = "npc_spawn_definitions.rs"]
pub(crate) mod npc_spawn_definitions;
#[path = "prepared_definition.rs"]
pub(crate) mod prepared_definition;
#[path = "radar_audio_configuration.rs"]
pub(crate) mod radar_audio_configuration;
#[path = "radar_cross_section.rs"]
pub(crate) mod radar_cross_section;
#[path = "reputation_blackboard.rs"]
pub(crate) mod reputation_blackboard;
#[path = "reputation_context_definition.rs"]
pub(crate) mod reputation_context_definition;
#[path = "reputation_scope_definition.rs"]
pub(crate) mod reputation_scope_definition;
#[path = "reputation_standing_definition.rs"]
pub(crate) mod reputation_standing_definition;
#[path = "starmap_amenity_definition.rs"]
pub(crate) mod starmap_amenity_definition;
#[path = "starmap_definition_kinds.rs"]
pub(crate) mod starmap_definition_kinds;
#[path = "starmap_display.rs"]
mod starmap_display;
#[path = "starmap_navigation.rs"]
mod starmap_navigation;
#[path = "starmap_object_definition.rs"]
pub(crate) mod starmap_object_definition;
#[path = "starmap_object_links.rs"]
mod starmap_object_links;
#[path = "starmap_object_owned.rs"]
mod starmap_object_owned;
#[path = "starmap_placement.rs"]
pub(crate) mod starmap_placement;
#[path = "starmap_preset_definition.rs"]
pub(crate) mod starmap_preset_definition;
#[path = "starmap_radar.rs"]
mod starmap_radar;
#[path = "starmap_type_definition.rs"]
pub(crate) mod starmap_type_definition;
#[path = "starmap_visibility.rs"]
mod starmap_visibility;
#[path = "subsumption_event.rs"]
pub(crate) mod subsumption_event;

#[path = "ammo_definition.rs"]
pub(crate) mod ammo_definition;
#[path = "ammo_presentation.rs"]
mod ammo_presentation;
#[path = "authored_ammo_inputs.rs"]
mod authored_ammo_inputs;
#[path = "authored_effect_resource.rs"]
mod authored_effect_resource;
#[path = "authored_projectile.rs"]
mod authored_projectile;
#[path = "authored_rgb.rs"]
mod authored_rgb;
pub(crate) mod cargo_globals;
#[path = "cargo_source.rs"]
pub(crate) mod cargo_source;
#[path = "catalog_ammo_bindings.rs"]
pub(crate) mod catalog_ammo_bindings;
#[path = "catalog_ammo_containers.rs"]
pub(crate) mod catalog_ammo_containers;
#[path = "catalog_capacity.rs"]
pub(crate) mod catalog_capacity;
#[path = "catalog_declarations.rs"]
pub(crate) mod catalog_declarations;
#[path = "catalog_emp.rs"]
pub(crate) mod catalog_emp;
#[path = "catalog_entity_component_read.rs"]
mod catalog_entity_component_read;
#[path = "catalog_entity_configurations.rs"]
pub(crate) mod catalog_entity_configurations;
#[path = "catalog_explosives.rs"]
pub(crate) mod catalog_explosives;
#[path = "catalog_facility.rs"]
pub(crate) mod catalog_facility;
#[path = "catalog_fuel.rs"]
mod catalog_fuel;
#[path = "catalog_fuel_configurations.rs"]
mod catalog_fuel_configurations;
#[path = "catalog_hacking_chips.rs"]
pub(crate) mod catalog_hacking_chips;
#[path = "catalog_independent_configurations.rs"]
pub(crate) mod catalog_independent_configurations;
#[path = "catalog_interactions.rs"]
pub(crate) mod catalog_interactions;
#[path = "catalog_item_alignment.rs"]
pub(crate) mod catalog_item_alignment;
#[path = "catalog_item_components.rs"]
pub(crate) mod catalog_item_components;
#[path = "catalog_jump_drive.rs"]
pub(crate) mod catalog_jump_drive;
#[path = "catalog_mission_board.rs"]
pub(crate) mod catalog_mission_board;
#[path = "catalog_quantum_drive.rs"]
pub(crate) mod catalog_quantum_drive;
#[path = "catalog_quantum_interdiction.rs"]
pub(crate) mod catalog_quantum_interdiction;
#[path = "catalog_radar_options.rs"]
pub(crate) mod catalog_radar_options;
#[path = "catalog_resource_component.rs"]
mod catalog_resource_component;
#[path = "catalog_resource_connection.rs"]
mod catalog_resource_connection;
#[path = "catalog_resource_container.rs"]
mod catalog_resource_container;
#[path = "catalog_resource_control_parameter.rs"]
mod catalog_resource_control_parameter;
#[path = "catalog_resource_delta.rs"]
mod catalog_resource_delta;
#[path = "catalog_resource_delta_amount.rs"]
mod catalog_resource_delta_amount;
#[path = "catalog_resource_flow_unit.rs"]
mod catalog_resource_flow_unit;
#[path = "catalog_resource_heat_connection.rs"]
mod catalog_resource_heat_connection;
#[path = "catalog_resource_network_configuration.rs"]
pub(crate) mod catalog_resource_network_configuration;
#[path = "catalog_resource_network_read.rs"]
pub(crate) mod catalog_resource_network_read;
#[path = "catalog_resource_power_connection.rs"]
mod catalog_resource_power_connection;
#[path = "catalog_resource_power_ranges.rs"]
mod catalog_resource_power_ranges;
#[path = "catalog_resource_signature.rs"]
mod catalog_resource_signature;
#[path = "catalog_resource_state.rs"]
mod catalog_resource_state;
#[path = "catalog_seat.rs"]
mod catalog_seat;
#[path = "catalog_seat_ejection.rs"]
mod catalog_seat_ejection;
#[path = "catalog_shield_generator.rs"]
pub(crate) mod catalog_shield_generator;
#[path = "catalog_unit_source.rs"]
pub(crate) mod catalog_unit_source;
#[path = "catalog_component_sources.rs"]
pub(crate) mod component_sources;
#[path = "procedural_planet_audio.rs"]
pub(crate) mod procedural_planet_audio;
#[path = "weapon_procedural_definitions.rs"]
pub(crate) mod weapon_procedural_definitions;

#[path = "catalog_weapon_actions.rs"]
pub(crate) mod catalog_weapon_actions;
#[path = "catalog_weapon_magazine_slots.rs"]
mod catalog_weapon_magazine_slots;
#[path = "catalog_weapon_projectile_ammo.rs"]
pub(crate) mod catalog_weapon_projectile_ammo;
#[path = "component_definition_sources.rs"]
pub(crate) mod component_definition_sources;
#[path = "interactable_configuration.rs"]
pub(crate) mod interactable_configuration;
#[path = "interaction_conditions.rs"]
pub(crate) mod interaction_conditions;
#[path = "interaction_point.rs"]
pub(crate) mod interaction_point;
#[path = "interaction_source.rs"]
mod interaction_source;
#[path = "interaction_state.rs"]
pub(crate) mod interaction_state;
#[path = "interaction_state_edges.rs"]
pub(crate) mod interaction_state_edges;
#[path = "interaction_state_type.rs"]
pub(crate) mod interaction_state_type;
#[path = "interaction_task.rs"]
mod interaction_task;
#[path = "inventory_container_definition.rs"]
pub(crate) mod inventory_container_definition;
#[path = "inventory_container_type.rs"]
pub(crate) mod inventory_container_type;
#[path = "inventory_dimensions.rs"]
pub(crate) mod inventory_dimensions;
#[path = "inventory_entity_configurations.rs"]
pub(crate) mod inventory_entity_configurations;
#[path = "inventory_grid_cell.rs"]
mod inventory_grid_cell;
#[path = "inventory_item_occupancy.rs"]
pub(crate) mod inventory_item_occupancy;
#[path = "inventory_item_type_filter.rs"]
pub(crate) mod inventory_item_type_filter;
#[path = "inventory_open_container.rs"]
pub(crate) mod inventory_open_container;
#[path = "inventory_owner_bounds.rs"]
pub(crate) mod inventory_owner_bounds;
#[path = "inventory_owner_storage.rs"]
pub(crate) mod inventory_owner_storage;
#[path = "item_alignment_options.rs"]
mod item_alignment_options;
#[path = "item_component_owner.rs"]
mod item_component_owner;
#[path = "jump_drive_definitions.rs"]
mod jump_drive_definitions;
#[path = "medical/mod.rs"]
pub(crate) mod medical;
#[path = "mission_sources.rs"]
pub(crate) mod mission_sources;
#[path = "network_endpoint.rs"]
mod network_endpoint;
#[path = "ordnance_fields.rs"]
mod ordnance_fields;
#[path = "port_restrictions.rs"]
mod port_restrictions;
#[path = "projectile_range.rs"]
mod projectile_range;
#[path = "quantum_boost.rs"]
mod quantum_boost;
#[path = "quantum_fields.rs"]
mod quantum_fields;
#[path = "quantum_heat.rs"]
mod quantum_heat;
#[path = "quantum_profile.rs"]
mod quantum_profile;
#[path = "referenced_definition_read.rs"]
mod referenced_definition_read;
#[path = "resource_network_links.rs"]
mod resource_network_links;
#[path = "resource_network_placements.rs"]
pub(crate) mod resource_network_placements;
#[path = "resource_topology_declarations.rs"]
mod resource_topology_declarations;
#[path = "resource_topology_index.rs"]
mod resource_topology_index;
#[path = "resource_topology_projection.rs"]
pub(crate) mod resource_topology_projection;
#[path = "room_associations.rs"]
mod room_associations;
#[path = "sensor_mine.rs"]
mod sensor_mine;
#[path = "shared_interaction.rs"]
pub(crate) mod shared_interaction;
#[path = "weapon_action_recoil_definitions.rs"]
pub(crate) mod weapon_action_recoil_definitions;

#[path = "catalog_durability.rs"]
pub(crate) mod catalog_durability;
#[path = "catalog_vehicle_armor.rs"]
mod catalog_vehicle_armor;
#[path = "degradation_curve.rs"]
mod degradation_curve;
#[path = "tag_catalog.rs"]
pub(crate) mod tag_catalog;
#[path = "vehicle_armor_damage.rs"]
mod vehicle_armor_damage;
#[path = "vehicle_armor_resistance.rs"]
mod vehicle_armor_resistance;

#[path = "catalog_definitions.rs"]
pub(crate) mod catalog_definitions;
#[path = "catalog_origins.rs"]
pub(crate) mod catalog_origins;
#[path = "catalog_projection.rs"]
pub(crate) mod catalog_projection;
#[path = "catalog_read.rs"]
pub(crate) mod catalog_read;
#[path = "catalog_record_reference.rs"]
pub(crate) mod catalog_record_reference;
#[path = "catalog_text_contract.rs"]
pub(crate) mod catalog_text_contract;
#[path = "catalog_text_forms.rs"]
pub(crate) mod catalog_text_forms;
#[path = "gameplay_property_catalog.rs"]
pub(crate) mod gameplay_property_catalog;
#[path = "loot_definition_catalog.rs"]
pub(crate) mod loot_definition_catalog;
#[path = "quality_bands_read.rs"]
pub(crate) mod quality_bands_read;
#[path = "quality_curve_source_read.rs"]
pub(crate) mod quality_curve_source_read;
#[path = "quality_source.rs"]
pub(crate) mod quality_source;
#[path = "quality_source_read.rs"]
pub(crate) mod quality_source_read;
#[path = "catalog_resource_modules.rs"]
mod resource_modules;
pub(crate) use resource_modules::{
    resource_density_read, resource_density_source, resource_group, resource_group_catalog,
    resource_group_read, resource_memberships, resource_property_contract, resource_property_read,
    resource_raw_policy, resource_read, resource_type_contract,
};
#[path = "source_value_catalog.rs"]
pub(crate) mod source_value_catalog;

#[path = "catalog_projections.rs"]
pub(crate) mod catalog_projections;
#[path = "weapon_combat_base.rs"]
pub(crate) mod weapon_combat_base;

#[path = "catalog_table.rs"]
pub(crate) mod catalog_table;
#[path = "catalog_commodity_modules.rs"]
mod commodity_modules;
pub(crate) use commodity_modules::{
    commodity, commodity_authoring_contract, commodity_authoring_inputs, commodity_authoring_read,
    commodity_backfill, commodity_binding_read, commodity_contract, commodity_inputs,
    commodity_presentation, commodity_resource, commodity_resource_presentation, commodity_source,
    commodity_text_choice, commodity_text_input,
};

#[path = "canonical_record_header.rs"]
pub(crate) mod canonical_record_header;
#[path = "export_health_capture.rs"]
pub(crate) mod export_health_capture;
#[path = "record_header_field.rs"]
pub(crate) mod record_header_field;
#[path = "source_header.rs"]
pub(crate) mod source_header;
