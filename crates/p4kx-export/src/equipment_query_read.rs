// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use p4kx_extraction::{
    Archive, CancelToken, CanonicalReadObserver, DataForge, DataForgeEntry, EvidenceMode, Filter,
    Language, SourceUses,
};

use super::batch::{self, Batch};
use super::owner_groups::OwnerGroups;
use super::rows::{ConfigurationFamily, Family, Projector, ReadOptions};
use super::snapshot::EquipmentSnapshot;
use crate::build::catalog_queries::unlocalized_record_query::plan::{BatchedOwners, Owner, Plan};
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_projection::{CatalogProjection, CatalogTextRegistry};
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordCoverage, CatalogRecordSelection,
};
use crate::catalog_query_session::{CatalogQuerySource, checkpoint};
use crate::catalog_table::CatalogTable;
use crate::catalog_v3::catalog_item_alignment::AlignmentOptions;
use crate::entity_selection::{self, Selected};
use crate::record_observation::RecordObservation;
use crate::source_value_catalog::ArenaPool;
use crate::texts::{TextSources, Texts};
use crate::{CatalogError, Kind};

pub(super) fn with_archive<P: Projector, T>(
    archive: &Archive,
    entry: Option<&DataForgeEntry>,
    selection: CatalogRecordSelection,
    languages: CatalogLanguageSelection<'_>,
    cancel: Option<&CancelToken>,
    inspect: impl for<'source> FnOnce(EquipmentSnapshot<'source, P::Row<'source>>) -> T,
) -> Result<T, CatalogError> {
    let session = match entry {
        Some(entry) => CatalogQuerySession::from_entry(archive, entry, languages, cancel)?,
        None => CatalogQuerySession::open(archive, languages, cancel)?,
    };
    session
        .parsed(cancel)?
        .project(cancel, |archive, entry, forge| {
            with_parsed::<P, T>(
                archive,
                entry,
                forge,
                selection,
                session.languages(),
                cancel,
                inspect,
            )
        })
}

pub(super) fn with_parsed<P: Projector, T>(
    archive: &Archive,
    entry: CatalogQuerySource<'_>,
    forge: &DataForge<'_>,
    selection: CatalogRecordSelection,
    languages: &[Language],
    cancel: Option<&CancelToken>,
    inspect: impl for<'source> FnOnce(EquipmentSnapshot<'source, P::Row<'source>>) -> T,
) -> Result<T, CatalogError> {
    Query {
        archive,
        entry,
        forge,
        selection,
        languages,
        cancel,
    }
    .run::<P, T>(None, inspect)
}

pub(super) struct Query<'query> {
    pub(super) archive: &'query Archive,
    pub(super) entry: CatalogQuerySource<'query>,
    pub(super) forge: &'query DataForge<'query>,
    pub(super) selection: CatalogRecordSelection,
    pub(super) languages: &'query [Language],
    pub(super) cancel: Option<&'query CancelToken>,
}

pub(super) struct ProjectedRows<Row> {
    pub(super) rows: Vec<Row>,
    pub(super) coverage: CatalogRecordCoverage,
}

impl<'query> Query<'query> {
    pub(super) fn run<P: Projector, T>(
        self,
        observer: Option<Arc<dyn CanonicalReadObserver>>,
        inspect: impl for<'source> FnOnce(EquipmentSnapshot<'source, P::Row<'source>>) -> T,
    ) -> Result<T, CatalogError> {
        self.run_with_item_filter::<P, T>(observer, None, inspect)
    }

    pub(super) fn run_with_item_filter<P: Projector, T>(
        self,
        observer: Option<Arc<dyn CanonicalReadObserver>>,
        item_filter: Option<&Filter>,
        inspect: impl for<'source> FnOnce(EquipmentSnapshot<'source, P::Row<'source>>) -> T,
    ) -> Result<T, CatalogError> {
        self.project::<P, T>(
            EvidenceMode::Checked,
            observer,
            item_filter,
            |batch, uses| Ok(inspect(batch.checked(self.archive, uses, self.cancel)?)),
        )
    }

    pub(super) fn project<P: Projector, T>(
        &self,
        mode: EvidenceMode,
        observer: Option<Arc<dyn CanonicalReadObserver>>,
        item_filter: Option<&Filter>,
        finish: impl for<'source> FnOnce(
            Batch<'source, P::Row<'source>>,
            &SourceUses,
        ) -> Result<T, CatalogError>,
    ) -> Result<T, CatalogError> {
        let mut groups = self.owner_groups(P::FAMILY, observer, item_filter)?;
        let requested = self.requested(P::FAMILY);
        let needs_languages =
            !requested.is_empty() && groups.needs_languages(self.forge, P::FAMILY, self.cancel)?;
        let mut owners = Vec::new();
        groups.fill(&mut owners, self.cancel)?;
        let selected_languages = if needs_languages && !owners.is_empty() {
            requested
        } else {
            &[]
        };
        let item_projection = matches!(P::FAMILY, Family::Items | Family::ItemSources);
        let sources = self.text_sources(P::FAMILY, !owners.is_empty(), selected_languages)?;
        checkpoint(self.cancel)?;
        let origins = batch::origins(mode, self.archive, self.entry, &sources)?;
        let input = OriginalCatalogInput::new(self.forge, &origins);
        let texts = Texts::parse(&sources)?;
        let registry = CatalogTextRegistry::default();
        let pool = self.arena_pool(P::FAMILY, &origins.uses);
        let mut projection =
            CatalogProjection::new(&texts, &input, &registry).for_kind(P::FAMILY.kind());
        projection.arenas = pool.as_ref();
        let ProjectedRows {
            mut rows,
            mut coverage,
        } = self.project_scope::<P>(&projection, groups, owners, item_filter)?;
        P::finish(&input, &mut rows, &mut coverage, self.cancel)?;
        let (public_names, game_texts) = (!item_projection)
            .then(|| projection.finish_rows())
            .transpose()?
            .map_or_else(Default::default, |rows| {
                (rows.public_names, rows.game_texts)
            });
        drop(pool);
        let batch = Batch {
            table: CatalogTable {
                availability: P::FAMILY.availability(self.forge, rows.len()),
                rows,
            },
            public_names,
            game_texts,
            requested_languages: requested.to_vec(),
            available_languages: selected_languages
                .iter()
                .copied()
                .filter(|language| sources.entry(*language).is_some())
                .collect(),
            localization_notes: texts.notes().to_vec(),
            coverage,
            dependencies: (),
        };
        finish(batch, &origins.uses)
    }

    pub(super) fn project_scope<'source, P: Projector>(
        &self,
        projection: &CatalogProjection<'_, 'source>,
        groups: OwnerGroups<'source>,
        owners: Vec<Owner<'source>>,
        item_filter: Option<&Filter>,
    ) -> Result<ProjectedRows<P::Row<'source>>, CatalogError>
    where
        'query: 'source,
    {
        projection.original().check_forge(self.forge)?;
        let options = self.read_options(P::FAMILY, item_filter)?;
        project::<P>(
            self.forge,
            groups,
            owners,
            projection,
            &options,
            self.cancel,
        )
    }

    pub(super) fn text_sources(
        &self,
        family: Family,
        has_owners: bool,
        languages: &[Language],
    ) -> Result<TextSources, CatalogError> {
        if matches!(family, Family::ItemSources | Family::Items) && has_owners {
            TextSources::read_item_languages(self.archive, &[])
        } else {
            TextSources::read_languages(self.archive, languages)
        }
    }

    pub(super) fn owner_groups(
        &self,
        family: Family,
        observer: Option<Arc<dyn CanonicalReadObserver>>,
        item_filter: Option<&Filter>,
    ) -> Result<OwnerGroups<'query>, CatalogError> {
        if matches!(family, Family::Definitions | Family::Items)
            && matches!(self.selection, CatalogRecordSelection::All)
            && observer.is_none()
            && item_filter.is_none()
        {
            return OwnerGroups::all(self.forge, Kind::Items, self.cancel);
        }
        checkpoint(self.cancel)?;
        let forge = self.forge;
        let selection = self.selection;
        let cancel = self.cancel;
        let read = |observer| Plan::read(forge, family.kind(), selection, cancel, observer);
        match family {
            Family::MagazineResolutions if item_filter.is_some() => self
                .plan_filtered_magazines(item_filter, observer)
                .map(OwnerGroups::by_index),
            Family::Definitions
            | Family::Items
            | Family::ItemSources
            | Family::InventoryContainers
            | Family::CargoLoadingGlobals
            | Family::ShopCommodityGlobals
            | Family::AmmoDefinitions
            | Family::ExplosionDefinitions
            | Family::ResourceNetworkGlobals
            | Family::ProceduralPlanetAudio
            | Family::Factions
            | Family::ContractScopes => read(observer).map(OwnerGroups::prepared),
            Family::WeaponSources | Family::ProjectileAmmo | Family::MagazineResolutions => {
                read(observer).map(OwnerGroups::by_index)
            }
            Family::Configuration(family) => BatchedOwners::read_entity_components(
                forge,
                family.source_types(),
                selection,
                cancel,
                observer,
            )
            .map(OwnerGroups::batched),
            Family::ItemEquipment(family) => BatchedOwners::read_item_components(
                forge,
                family.source_types(),
                selection,
                cancel,
                observer,
            )
            .map(OwnerGroups::batched),
            Family::Attachments
            | Family::ItemPorts
            | Family::DeclaredEquipment
            | Family::Bounds
            | Family::CargoGrids => {
                BatchedOwners::read_entities(forge, selection, cancel, observer)
                    .map(OwnerGroups::batched)
            }
            Family::Facilities => {
                BatchedOwners::read_facility_owners(forge, selection, cancel, observer)
                    .map(OwnerGroups::batched)
            }
        }
    }

    fn plan_filtered_magazines(
        &self,
        item_filter: Option<&Filter>,
        observer: Option<Arc<dyn CanonicalReadObserver>>,
    ) -> Result<Plan<'query>, CatalogError> {
        Plan::read_with(
            self.forge,
            self.selection,
            self.cancel,
            observer,
            |record, _, coverage| {
                match entity_selection::select(record, item_filter) {
                    Err(_) => coverage.unreadable_headers.push(record.index()),
                    Ok(Some(Selected::Leftover(Kind::Items))) => {
                        coverage.skipped_leftovers += 1;
                    }
                    Ok(Some(Selected::Entity(Kind::Items))) => return Ok(true),
                    Ok(_) => {}
                }
                Ok(false)
            },
        )
    }

    pub(super) fn read_options<'options>(
        &'options self,
        family: Family,
        item_filter: Option<&'options Filter>,
    ) -> Result<ReadOptions<'options>, CatalogError> {
        Ok(ReadOptions {
            loadouts: super::loadout_query::read::Query {
                archive: self.archive,
                entry: self.entry,
                forge: self.forge,
                cancel: self.cancel,
            },
            alignment: if matches!(
                family,
                Family::Attachments | Family::ItemPorts | Family::DeclaredEquipment
            ) {
                AlignmentOptions::read(self.forge, self.cancel)?
            } else {
                AlignmentOptions::default()
            },
            item_filter,
        })
    }

    fn arena_pool<'source>(&self, family: Family, uses: &SourceUses) -> Option<ArenaPool<'source>> {
        match (family, self.selection) {
            (
                Family::Configuration(ConfigurationFamily::Interactions),
                CatalogRecordSelection::All,
            ) => ArenaPool::for_snapshot(uses),
            _ => None,
        }
    }

    pub(super) const fn requested(&self, family: Family) -> &[Language] {
        if family.localized() {
            self.languages
        } else {
            &[]
        }
    }
}

fn project<'source, P: Projector>(
    forge: &'source DataForge<'source>,
    mut groups: OwnerGroups<'source>,
    mut owners: Vec<Owner<'source>>,
    projection: &CatalogProjection<'_, 'source>,
    options: &ReadOptions<'_>,
    cancel: Option<&CancelToken>,
) -> Result<ProjectedRows<P::Row<'source>>, CatalogError> {
    let mut rows = Vec::new();
    while !owners.is_empty() {
        for owner in &owners {
            rows.extend(project_owner::<P>(
                forge,
                owner,
                projection,
                options,
                &mut groups.coverage,
                cancel,
            )?);
        }
        owners.clear();
        groups.fill(&mut owners, cancel)?;
    }
    Ok(ProjectedRows {
        rows,
        coverage: groups.finish(),
    })
}

pub(super) fn project_owner<'source, P: Projector>(
    forge: &'source DataForge<'source>,
    owner: &Owner<'source>,
    projection: &CatalogProjection<'_, 'source>,
    options: &ReadOptions<'_>,
    coverage: &mut CatalogRecordCoverage,
    cancel: Option<&CancelToken>,
) -> Result<Vec<P::Row<'source>>, CatalogError> {
    checkpoint(cancel)?;
    let admission = RecordObservation::project(projection.original(), &owner.record)?;
    let read = P::read(forge, &owner.tree, projection, &admission, options, cancel)?;
    if projection.origins().uses.evidence_mode() == EvidenceMode::Checked
        && read.blocks_projection()
    {
        coverage.incomplete_fields.push(owner.record.index());
    }
    Ok(read.value)
}

#[cfg(test)]
#[path = "equipment_facility_plan_tests.rs"]
mod facility_plan_tests;
