// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

#[path = "mineable_composition_query.rs"]
mod compositions;
#[path = "resource_query_dependencies.rs"]
pub(super) mod dependencies;
#[path = "mineable_element_query.rs"]
mod elements;
#[path = "mineable_entity_query.rs"]
mod entities;
use super::unlocalized_record_query::plan;
pub use crate::catalog_v3::industry_modules::mineable_breakables::{
    BreakableEntityClass, MineableBreakable, MineableBreakables,
};
pub use entities::{
    MineableBaseSignature, MineableBreakablesSnapshot, MineableEntity, MineableEntitySnapshot,
    MineableParameters, MineableRadarProperties, MineableSignature, with_mineable_breakables,
    with_mineable_breakables_from, with_mineable_entities, with_mineable_entities_from,
};
#[path = "mining_process_query.rs"]
pub mod process_api;
#[path = "mining_definition_read.rs"]
mod read;
#[path = "resource_type_query.rs"]
mod resources;
#[path = "mining_definition_rows.rs"]
mod rows;
#[path = "mining_definition_snapshot.rs"]
mod snapshot;
#[path = "mining_definition_values.rs"]
mod values;

pub use compositions::{with_mineable_compositions, with_mineable_compositions_from};
pub use elements::{with_mineable_elements, with_mineable_elements_from};
pub use resources::{with_resource_types, with_resource_types_from};
pub use snapshot::{
    MineableCompositionSnapshot, MineableElementSnapshot, MiningDefinitionSnapshot,
    ResourceTypeSnapshot,
};

#[cfg(test)]
#[path = "mining_definition_query_tests.rs"]
mod tests;
