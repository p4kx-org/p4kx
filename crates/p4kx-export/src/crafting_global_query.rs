// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Direct canonical crafting sources without unrelated body discovery.

#[path = "crafting_global_query_api.rs"]
mod api;
#[path = "crafting_global_query_read.rs"]
mod read;
#[path = "crafting_global_query_snapshot.rs"]
mod snapshot;

pub use crate::catalog_v3::crafting_global::{
    CraftingBlueprintSelection, CraftingGlobalConfiguration,
};
pub use api::{with_global_params, with_global_params_from};
pub use snapshot::CraftingGlobalSnapshot;

#[path = "crafter_station_query.rs"]
mod stations;
pub use crate::catalog_queries::equipment::{
    CrafterHost, CrafterHostSnapshot, CrafterHostValues, read_crafter_hosts,
    read_crafter_hosts_from,
};
pub(in crate::build::catalog_queries) use stations::read_station;
pub use stations::{
    CrafterAttachment, CrafterAttachmentDefinition, CrafterCategoryRule, CrafterCategoryRuleKind,
    CrafterComponent, CrafterDefinition, CrafterModifier, CrafterModifierKind, CrafterModifierType,
    CrafterQueue, CrafterSnapshot, with_crafters, with_crafters_from,
};

#[path = "dismantle_process_query.rs"]
mod dismantle;
pub use dismantle::{
    DismantleBlueprint, DismantleConfiguration, DismantleProcessDefinition,
    DismantleProcessSnapshot, DismantleTime, with_dismantle_processes,
    with_dismantle_processes_from,
};

#[path = "blueprint_pool_query_api.rs"]
mod pool_api;
#[path = "blueprint_pool_query_read.rs"]
mod pool_read;
#[path = "blueprint_pool_query_snapshot.rs"]
mod pool_snapshot;

pub use crate::catalog_v3::industry_modules::blueprint_pool_definition::{
    BlueprintPoolDefinition, BlueprintPoolEntry, BlueprintPoolRef, BlueprintPoolWeights,
};
pub use crate::catalog_v3::industry_modules::blueprint_reward_source::BlueprintRewardSource;
pub use pool_api::{with_pools, with_pools_from};
pub use pool_snapshot::{BlueprintPoolSnapshot, BlueprintPoolValues};

#[cfg(test)]
#[path = "blueprint_pool_query_tests.rs"]
mod pool_tests;

#[cfg(test)]
pub(crate) use pool_tests::observe_pool_query;

#[cfg(test)]
#[path = "crafting_global_query_tests.rs"]
mod tests;

#[path = "blueprint_reward_query_api.rs"]
mod reward_api;
#[path = "blueprint_reward_query_coverage.rs"]
mod reward_coverage;
#[path = "blueprint_reward_query_read.rs"]
mod reward_read;
#[path = "blueprint_reward_query_snapshot.rs"]
mod reward_snapshot;

pub use reward_api::{with_reward_sources, with_reward_sources_from};
pub use reward_snapshot::{
    BlueprintRewardSelection, BlueprintRewardSnapshot, BlueprintRewardValues,
};

#[cfg(test)]
#[path = "blueprint_reward_query_tests.rs"]
mod reward_tests;

#[cfg(test)]
#[path = "crafting_query_evidence.rs"]
pub(crate) mod evidence;
