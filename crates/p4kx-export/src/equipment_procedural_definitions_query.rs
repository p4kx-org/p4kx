// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{CancelToken, DataForge, EvidenceMode, RecordTree};

use crate::CatalogError;
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_queries::unlocalized_record_query::plan::Plan;
use crate::catalog_queries::{CatalogRecordCoverage, CatalogRecordSelection};
use crate::catalog_query_session;
use crate::catalog_read::scoped_source_read::ScopedSourceRead;
use crate::catalog_table::CatalogTable;
use crate::catalog_v3::catalog_weapon_actions::RECOIL_DEFINITION;
use crate::catalog_v3::component_sources::PhysicalComponent;
use crate::catalog_v3::weapon_action_recoil_definitions::{self, WeaponActionRecoilDefinition};
use crate::catalog_v3::weapon_procedural_definitions::{
    self, ANIMATION_SOURCE_TYPE, ActorProceduralRecoilConfig, ActorProceduralRecoilModifier,
    CLIP_SOURCE_TYPE, RECOIL_CONFIG_SOURCE_TYPE, RECOIL_MODIFIERS_SOURCE_TYPE,
    WeaponProceduralAnimation, WeaponProceduralClip,
};
use crate::record_observation::RecordObservation;

type Project<'source, Row> = fn(
    &RecordTree<'source>,
    &OriginalCatalogInput<'_, 'source>,
    &RecordObservation<'_, 'source>,
    Option<&CancelToken>,
) -> Result<ScopedSourceRead<Row>, CatalogError>;

fn read<'source, Row>(
    forge: &'source DataForge<'source>,
    input: &OriginalCatalogInput<'_, 'source>,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    source_type: &str,
    project: Project<'source, Row>,
) -> Result<(CatalogTable<Row>, CatalogRecordCoverage), CatalogError> {
    let mut plan = Plan::read_type(forge, source_type, selection, cancel)?;
    let checked = input.origins().uses.evidence_mode() == EvidenceMode::Checked;
    let mut rows = Vec::with_capacity(plan.owners.len());
    for owner in plan.owners {
        catalog_query_session::checkpoint(cancel)?;
        let admission = RecordObservation::project(input, &owner.record)?;
        let read = project(&owner.tree, input, &admission, cancel)?;
        if checked && !read.selection_complete {
            plan.coverage.incomplete_fields.push(owner.record.index());
        }
        rows.push(read.value);
    }
    Ok((
        CatalogTable::new(forge, &[source_type], rows),
        plan.coverage,
    ))
}

macro_rules! definition {
    ($family:ident, $row:ident, $source_type:ident, $project:path) => {
        pub(super) struct $family;

        impl PhysicalComponent for $family {
            type Row<'source> = $row<'source>;

            fn query<'source>(
                forge: &'source DataForge<'source>,
                input: &OriginalCatalogInput<'_, 'source>,
                selection: CatalogRecordSelection,
                cancel: Option<&CancelToken>,
            ) -> Result<(CatalogTable<Self::Row<'source>>, CatalogRecordCoverage), CatalogError>
            {
                read(forge, input, selection, cancel, $source_type, $project)
            }
        }
    };
}

definition!(
    ActionRecoil,
    WeaponActionRecoilDefinition,
    RECOIL_DEFINITION,
    weapon_action_recoil_definitions::read_selected
);
definition!(
    ActorRecoilConfigs,
    ActorProceduralRecoilConfig,
    RECOIL_CONFIG_SOURCE_TYPE,
    weapon_procedural_definitions::read_recoil_config_selected
);
definition!(
    ActorRecoilModifiers,
    ActorProceduralRecoilModifier,
    RECOIL_MODIFIERS_SOURCE_TYPE,
    weapon_procedural_definitions::read_procedural_target_selected
);
definition!(
    Animations,
    WeaponProceduralAnimation,
    ANIMATION_SOURCE_TYPE,
    weapon_procedural_definitions::read_animation_selected
);
definition!(
    Clips,
    WeaponProceduralClip,
    CLIP_SOURCE_TYPE,
    weapon_procedural_definitions::read_procedural_target_selected
);
