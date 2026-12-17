// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, CancelToken, DataForgeEntry};

use super::{ComponentDefinitionSnapshot, Query};
use crate::CatalogError;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};
use crate::catalog_v3::component_definition_sources::{
    ActorForceReactionsRecords, ActorMovementModifiersRecords, ActorStatusEffectsRecords,
    CanvasBindingRecords, CanvasStyleRecords, UiExternalColorRecords, UiStyleRecords,
};

pub use crate::catalog_v3::catalog_independent_configurations::actor_environment::{
    ActorEffectSetup, ActorEffectTrigger, ActorEffectValue, ActorForceReactions,
    ActorMovementModifiers, ActorStat, ActorStatus, ActorStatusEffects, ExternalForceModifiers,
    SustainedForceConfig, WindForceRange, WindImpulseConfig, WindMovementModifiers,
};

pub use crate::catalog_v3::catalog_independent_configurations::canvas_bindings::{
    CanvasBindings, CanvasOperation, CanvasWidget,
};
pub use crate::catalog_v3::catalog_independent_configurations::canvas_styles::style_rules::{
    BrandStyle, StyleConditionList, StyleEntry, StyleGroup,
};
pub use crate::catalog_v3::catalog_independent_configurations::canvas_styles::ui_styles::{
    UiExternalColor, UiStyle,
};
pub use crate::catalog_v3::catalog_independent_configurations::canvas_styles::{
    CanvasStyles, CanvasWidgetStyles,
};

definition_query!(
    UiStyleRecords, UiStyle, UiStylesSnapshot, with_ui_styles,
    with_ui_styles_from, CatalogLanguageSelection::Selected(&[]);
);
definition_query!(
    UiExternalColorRecords, UiExternalColor, UiExternalColorsSnapshot, with_ui_external_colors,
    with_ui_external_colors_from, CatalogLanguageSelection::Selected(&[]);
);

definition_query!(
    ActorForceReactionsRecords, ActorForceReactions, ActorForceReactionsSnapshot, with_actor_force_reactions,
    with_actor_force_reactions_from, CatalogLanguageSelection::Selected(&[]);
);
definition_query!(
    ActorMovementModifiersRecords, ActorMovementModifiers, ActorMovementModifiersSnapshot, with_actor_movement_modifiers,
    with_actor_movement_modifiers_from, CatalogLanguageSelection::Selected(&[]);
);
definition_query!(
    ActorStatusEffectsRecords, ActorStatusEffects, ActorStatusEffectsSnapshot, with_actor_status_effects,
    with_actor_status_effects_from, CatalogLanguageSelection::Selected(&[]);
);
definition_query!(
    CanvasBindingRecords, CanvasBindings, CanvasBindingsSnapshot, with_canvas_bindings,
    with_canvas_bindings_from, CatalogLanguageSelection::Selected(&[]);
);
definition_query!(
    CanvasStyleRecords, CanvasStyles, CanvasStylesSnapshot, with_canvas_styles,
    with_canvas_styles_from, CatalogLanguageSelection::Selected(&[]);
);
