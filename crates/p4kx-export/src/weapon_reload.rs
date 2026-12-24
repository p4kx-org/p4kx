// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;

use p4kx_assembly::Entities;
use p4kx_extraction::{Archive, CancelToken, Record, SourceUses, SourcedValue};

use crate::CatalogError;
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_read::original::EntryCapture;
use crate::catalog_rows::staged::{StagedCatalogRows, StagedCatalogTable};
use crate::catalog_table::DatasetAvailability;
use crate::catalog_v3::catalog_item_components::item_definition::WeaponAttachment;
use crate::export_ledger::ExportLedger;

#[path = "weapon_reload_actor.rs"]
mod actor;
#[path = "weapon_reload_assets.rs"]
mod assets;
#[path = "weapon_reload_candidate_selection.rs"]
mod candidate_selection;
#[path = "weapon_reload_document.rs"]
mod document;
#[path = "weapon_reload_graph.rs"]
mod graph;
#[path = "weapon_reload_relation.rs"]
mod relation;
#[path = "weapon_reload_scope.rs"]
mod scope;
#[path = "weapon_reload_sources.rs"]
mod sources;

use assets::{Assets, FileSelector};
use candidate_selection::CandidateSelection;
use document::OptionDetail;
use graph::BranchLink;
use relation::FragmentMatch;
use scope::DatabaseScopes;
use sources::ActorBinding;
pub(crate) use sources::StagedWeaponAnimationSources;

#[path = "weapon_reload_coverage.rs"]
mod coverage;

pub use actor::{MotionComponent as PlayerMotionComponent, PlayerMotion};
pub use assets::{
    AssetLink as MannequinAssetLink, AssetState as MannequinAssetState,
    Controller as MannequinController, Definition as MannequinTagDefinition,
    SelectorNode as MannequinSelectorNode,
};
pub use coverage::WeaponAnimationGraphCoverage;
pub use document::{
    Branch as MannequinSubDatabase, Database as MannequinDatabase, Node as MannequinNode,
    OptionRow as MannequinFragmentOption,
};
pub use graph::{BranchLink as MannequinBranch, BranchVisit as MannequinBranchVisit};
pub use relation::{
    FragmentMatch as MannequinFragmentSelector, FragmentStatus as MannequinFragmentStatus,
};
pub use relation::{Playback, TagEvidence, TagMatch, WeaponPlayerAnimationCandidate};
pub use scope::{
    DatabaseScopes as MannequinDatabaseScopes, Declaration as MannequinDeclaration,
    Scope as MannequinScope, ScopeImport as MannequinScopeImport,
};
pub use sources::{ActorBinding as MannequinActorBinding, WeaponAnimationSources};

pub(crate) struct WeaponAnimation<'source> {
    pub(crate) sources: StagedWeaponAnimationSources<'source>,
    pub(crate) candidates: StagedCatalogTable,
}

pub(crate) fn read<'source>(
    archive: &Archive,
    entities: &Entities<'source>,
    input: &OriginalCatalogInput<'_, 'source>,
    weapons: &[WeaponAttachment<'source>],
    cancel: Option<&CancelToken>,
    ledger: &mut ExportLedger,
) -> Result<WeaponAnimation<'source>, CatalogError> {
    let scratch = std::env::temp_dir();
    let mut candidates = StagedCatalogRows::new(&scratch, cancel);
    let mut fragments = StagedCatalogRows::new(&scratch, cancel);
    let projected = if weapons.is_empty() {
        WeaponAnimationProjection::absent()
    } else {
        let players = entities.named_class_candidates("Player");
        project_graph(
            archive,
            players,
            input,
            weapons,
            cancel,
            GraphRows {
                option_detail: OptionDetail::Complete,
                candidate: |row| candidates.append(&row).map_err(CatalogError::from),
                fragment: |row| fragments.append(&row).map_err(CatalogError::from),
            },
        )?
    };
    let candidates = candidates.finish(projected.availability)?;
    let sources =
        StagedWeaponAnimationSources::new(projected.sources, fragments.finish_sequence()?);
    ledger.merge(projected.ledger);
    Ok(WeaponAnimation {
        sources,
        candidates,
    })
}

pub(crate) struct WeaponAnimationProjection<'source> {
    pub(crate) sources: WeaponAnimationSources<'source>,
    pub(crate) availability: DatasetAvailability,
    pub(crate) ledger: ExportLedger,
}

impl WeaponAnimationProjection<'_> {
    fn absent() -> Self {
        Self {
            sources: WeaponAnimationSources::default(),
            availability: DatasetAvailability::Absent,
            ledger: ExportLedger::default(),
        }
    }
}

pub(crate) fn project<'source, E: From<CatalogError>>(
    archive: &Archive,
    players: &[Record<'source>],
    input: &OriginalCatalogInput<'_, 'source>,
    weapons: &[WeaponAttachment<'_>],
    cancel: Option<&CancelToken>,
    candidate: impl FnMut(WeaponPlayerAnimationCandidate) -> Result<(), E>,
) -> Result<WeaponAnimationProjection<'source>, E> {
    if weapons.is_empty() {
        return Ok(WeaponAnimationProjection::absent());
    }
    project_graph(
        archive,
        players,
        input,
        weapons,
        cancel,
        GraphRows {
            option_detail: if input.collects_evidence() {
                OptionDetail::Complete
            } else {
                OptionDetail::Selectors
            },
            candidate,
            fragment: |_| Ok(()),
        },
    )
}

pub(crate) fn project_sources<'source>(
    archive: &Archive,
    players: &[Record<'source>],
    input: &OriginalCatalogInput<'_, 'source>,
    cancel: Option<&CancelToken>,
) -> Result<WeaponAnimationProjection<'source>, CatalogError> {
    let mut fragment_selectors = Vec::new();
    let mut projected = project_graph(
        archive,
        players,
        input,
        &[],
        cancel,
        GraphRows {
            option_detail: OptionDetail::Complete,
            candidate: |_| Ok::<_, CatalogError>(()),
            fragment: |row| {
                fragment_selectors.push(row);
                Ok(())
            },
        },
    )?;
    projected.sources.fragment_selectors = fragment_selectors;
    Ok(projected)
}

struct GraphRows<Candidate, Fragment> {
    option_detail: OptionDetail,
    candidate: Candidate,
    fragment: Fragment,
}

fn project_graph<'source, E: From<CatalogError>>(
    archive: &Archive,
    players: &[Record<'source>],
    input: &OriginalCatalogInput<'_, 'source>,
    weapons: &[WeaponAttachment<'_>],
    cancel: Option<&CancelToken>,
    mut rows: GraphRows<
        impl FnMut(WeaponPlayerAnimationCandidate) -> Result<(), E>,
        impl FnMut(FragmentMatch) -> Result<(), E>,
    >,
) -> Result<WeaponAnimationProjection<'source>, E> {
    let entry = EntryCapture::for_input(input);
    let mut assets = Assets::new(archive, &entry, rows.option_detail, cancel);
    let sources = entry.source_uses();
    let player = actor::read(players, input, cancel)?;
    let actor_bindings = bindings(&player, &mut assets)?;
    let roots = actor_bindings
        .iter()
        .filter_map(|row| row.database.source.clone())
        .collect::<Vec<_>>();
    let branches = graph::walk(&mut assets, roots, sources, cancel)?;
    let scopes = scope::databases(&mut assets, sources, cancel)?;
    build_rows(
        &actor_bindings,
        &branches,
        &scopes,
        &assets,
        weapons,
        (sources, cancel),
        &mut rows,
    )?;
    let available = if assets.databases.is_empty() {
        DatasetAvailability::Unavailable
    } else {
        DatasetAvailability::Available
    };
    Ok(WeaponAnimationProjection {
        sources: WeaponAnimationSources {
            player: Some(player),
            actor_bindings,
            controllers: assets.controllers.into_values().collect(),
            databases: assets.databases.into_values().collect(),
            tag_definitions: assets.definitions.into_values().collect(),
            scopes,
            branches,
            fragment_selectors: Vec::new(),
        },
        availability: available,
        ledger: assets.ledger,
    })
}

fn bindings(
    player: &SourcedValue<Vec<PlayerMotion<'_>>>,
    assets: &mut Assets<'_, '_, '_>,
) -> Result<Vec<ActorBinding>, CatalogError> {
    let Some([actor]) = player.value().map(Vec::as_slice) else {
        return Ok(Vec::new());
    };
    actor
        .components
        .value()
        .into_iter()
        .flatten()
        .filter_map(|slot| slot.value().and_then(Option::as_ref))
        .map(|component| {
            Ok(ActorBinding {
                record: actor.source.record_index.clone(),
                component: component.ordinal.clone(),
                controller: assets.select(&component.action_controller, FileSelector::Direct)?,
                database: assets.select(&component.anim_database_3p, FileSelector::Direct)?,
            })
        })
        .collect()
}

fn build_rows<E: From<CatalogError>>(
    actors: &[ActorBinding],
    branches: &[BranchLink],
    scopes: &[DatabaseScopes],
    assets: &Assets<'_, '_, '_>,
    weapons: &[WeaponAttachment<'_>],
    (sources, cancel): (&SourceUses, Option<&CancelToken>),
    rows: &mut GraphRows<
        impl FnMut(WeaponPlayerAnimationCandidate) -> Result<(), E>,
        impl FnMut(FragmentMatch) -> Result<(), E>,
    >,
) -> Result<(), E> {
    let scope_by_entry = scopes
        .iter()
        .map(|scope| (&scope.database, scope))
        .collect::<BTreeMap<_, _>>();
    let candidates = (!weapons.is_empty())
        .then(|| CandidateSelection::new(actors, branches, weapons, sources, cancel));
    for edge in branches {
        document::check_cancel(cancel)?;
        let target = edge.target.source.as_ref();
        let database = target.and_then(|target| assets.databases.get(target));
        let scope = target
            .and_then(|target| scope_by_entry.get(target))
            .copied();
        let fragments = relation::fragments(
            edge,
            scope_by_entry.get(&edge.source).copied(),
            scope,
            database.map(|database| database.options.as_slice()),
            sources,
        )?;
        if edge.is_resolved()
            && let (Some(database), Some(scope), Some(target), Some(candidates)) =
                (database, scope, target, candidates.as_ref())
        {
            candidates.visit(
                edge,
                target,
                database,
                scope,
                &fragments,
                &mut rows.candidate,
            )?;
        }
        fragments.into_iter().try_for_each(&mut rows.fragment)?;
    }
    Ok(())
}
