// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

#[cfg(test)]
use std::cell::Cell;
use std::cell::OnceCell;
use std::num::NonZeroUsize;

use p4kx_assembly::{EntityNode, LoadoutError, LoadoutRecordCache};
use p4kx_extraction::{Archive, CancelToken, DataForge, ProvenanceMode};

use super::super::dependency_coverage::{EquipmentCoverageFold, EquipmentDependencyCoverage};
pub(super) use super::resolver_inputs::ResolverInputs;
use super::{LoadoutDependencyCoverage, LoadoutOwnerSelection, LoadoutSnapshot, scope};
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_origins::CatalogOrigins;
use crate::catalog_projection::{CatalogProjection, CatalogTextRegistry};
use crate::catalog_queries::{CatalogRecordCoverage, CatalogRecordSelection, DatasetAvailability};
use crate::catalog_query_session::{CatalogQuerySource, checkpoint};
use crate::contract_loadout::Loadout;
use crate::export_ledger::ExportLedger;
use crate::loadout::Wanted;
use crate::loadout::alignment::AlignmentLookup;
use crate::loadout::alignment::direct::{CachedAlignment, DirectAlignment};
use crate::loadout::issue_reporting::LoadoutIssueReporting;
use crate::loadout::ledger::ResolverRejections;
use crate::loadout::resolution::{
    self, LoadoutRetention, OrderedOwner, ResolverEvidence, UseCompaction,
};
use crate::texts::{TextSources, Texts};
use crate::{CatalogError, Kind};

pub(in crate::build::catalog_queries::equipment) struct Query<'query> {
    pub(in crate::build::catalog_queries::equipment) archive: &'query Archive,
    pub(in crate::build::catalog_queries::equipment) entry: CatalogQuerySource<'query>,
    pub(in crate::build::catalog_queries::equipment) forge: &'query DataForge<'query>,
    pub(in crate::build::catalog_queries::equipment) cancel: Option<&'query CancelToken>,
}

#[cfg(test)]
thread_local! {
    pub(in super::super) static WEAPON_INDEX_BUILDS: Cell<usize> = const { Cell::new(0) };
}

pub(in super::super) struct WeaponLoadouts<'query> {
    query: Query<'query>,
    inputs: OnceCell<Box<ResolverInputs<'query>>>,
}

impl<'query> WeaponLoadouts<'query> {
    fn inputs(&self) -> &ResolverInputs<'query> {
        self.inputs.get_or_init(|| {
            #[cfg(test)]
            WEAPON_INDEX_BUILDS.set(WEAPON_INDEX_BUILDS.get() + 1);
            Box::new(ResolverInputs::new(self.query.archive, self.query.forge))
        })
    }

    pub(in super::super) const fn cancel(&self) -> Option<&'query CancelToken> {
        self.query.cancel
    }

    pub(in super::super) fn resolve_checked(
        &self,
        input: &OriginalCatalogInput<'_, '_>,
        want: Wanted,
        coverage: &mut CatalogRecordCoverage,
        alignment: &mut DirectAlignment<'_>,
    ) -> Result<(Vec<Loadout>, LoadoutDependencyCoverage), CatalogError> {
        self.query
            .collect_rows(input, self.inputs(), vec![want], coverage, alignment)
    }

    pub(in super::super) fn resolve_values(
        &self,
        want: Wanted,
    ) -> Result<Result<EntityNode, LoadoutError>, CatalogError> {
        self.inputs().resolve_weapon_owner(want, self.cancel())
    }
}

pub(super) enum LoadoutCoverage<'coverage> {
    Strict(&'coverage mut CatalogRecordCoverage),
    Reduced {
        coverage: &'coverage mut CatalogRecordCoverage,
        class_headers_complete: bool,
    },
}

impl LoadoutCoverage<'_> {
    const fn issue_reporting(&self) -> LoadoutIssueReporting {
        match self {
            Self::Strict(_) => LoadoutIssueReporting::Strict,
            Self::Reduced {
                class_headers_complete,
                ..
            } => LoadoutIssueReporting::Reduced {
                class_headers_complete: *class_headers_complete,
            },
        }
    }

    const fn coverage(&mut self) -> &mut CatalogRecordCoverage {
        match self {
            Self::Strict(coverage) | Self::Reduced { coverage, .. } => coverage,
        }
    }
}

impl<'query> Query<'query> {
    pub(in super::super) const fn for_weapons(self) -> WeaponLoadouts<'query> {
        WeaponLoadouts {
            query: self,
            inputs: OnceCell::new(),
        }
    }

    pub(super) fn run(
        self,
        selection: CatalogRecordSelection,
    ) -> Result<LoadoutSnapshot, CatalogError> {
        let retention = match (selection, self.entry.provenance_mode()) {
            (CatalogRecordSelection::All, ProvenanceMode::MarkersOnly) => {
                LoadoutRetention::MarkerFleet
            }
            (CatalogRecordSelection::All, _) => LoadoutRetention::OwnedFleet,
            _ => LoadoutRetention::Projection,
        };
        let (
            scope::Scope {
                wanted,
                mut coverage,
            },
            records,
        ) = if matches!(retention, LoadoutRetention::MarkerFleet) {
            let mut records = ResolverInputs::visit_record_cache(self.forge);
            let admission = scope::admit(
                self.forge,
                LoadoutOwnerSelection::Records(selection),
                self.cancel,
                NonZeroUsize::MIN,
                Some(&mut records),
            )?;
            (admission.selected.owners, Some(records))
        } else {
            (scope::read(self.forge, selection, self.cancel)?, None)
        };
        let origins = self.entry.records(self.archive)?;
        let (rows, dependencies) =
            self.resolve_with_retention(&origins, wanted, &mut coverage, retention, records)?;
        scope::finish_coverage(&mut coverage);
        let source_inventory = origins.uses.finish_with(|| checkpoint(self.cancel))?;
        checkpoint(self.cancel)?;
        let availability = self.availability(rows.len());
        Ok(LoadoutSnapshot {
            build: self.archive.build().cloned(),
            availability,
            rows,
            source_inventory,
            coverage,
            dependencies,
        })
    }

    pub(super) fn availability(&self, row_count: usize) -> DatasetAvailability {
        if row_count == 0 {
            DatasetAvailability::from_source_declarations(self.forge, |name| {
                name == p4kx_assembly::ENTITY_TYPE
            })
        } else {
            DatasetAvailability::Available
        }
    }

    pub(in crate::build::catalog_queries::equipment) fn resolve(
        &self,
        origins: &CatalogOrigins,
        wanted: Vec<Wanted>,
        coverage: &mut CatalogRecordCoverage,
    ) -> Result<(Vec<Loadout>, LoadoutDependencyCoverage), CatalogError> {
        self.resolve_with_retention(
            origins,
            wanted,
            coverage,
            LoadoutRetention::Projection,
            None,
        )
    }

    fn resolve_with_retention(
        &self,
        origins: &CatalogOrigins,
        wanted: Vec<Wanted>,
        coverage: &mut CatalogRecordCoverage,
        retention: LoadoutRetention,
        records: Option<LoadoutRecordCache<'query>>,
    ) -> Result<(Vec<Loadout>, LoadoutDependencyCoverage), CatalogError> {
        checkpoint(self.cancel)?;
        let input = OriginalCatalogInput::new(self.forge, origins);
        let locale = TextSources::read_languages(self.archive, &[])?;
        let texts = Texts::parse(&locale)?;
        let registry = CatalogTextRegistry::default();
        let projection = CatalogProjection::new(&texts, &input, &registry).for_kind(Kind::Loadouts);
        let mut inputs = match records {
            Some(records) if !wanted.is_empty() => {
                ResolverInputs::for_visit(self.archive, self.forge, records, self.cancel)?
                    .with_marker_reuse(
                        self.entry.provenance_mode(),
                        LoadoutOwnerSelection::Records(CatalogRecordSelection::All),
                    )
            }
            _ => ResolverInputs::new(self.archive, self.forge),
        };
        inputs.retention = retention;
        let mut alignment =
            inputs.configure_alignment(DirectAlignment::new(&projection, self.cancel));
        self.collect_rows(&input, &inputs, wanted, coverage, &mut alignment)
    }

    pub(in crate::build::catalog_queries::equipment) fn resolve_rows(
        &self,
        input: &OriginalCatalogInput<'_, '_>,
        wanted: Vec<Wanted>,
        coverage: &mut CatalogRecordCoverage,
        alignment: &mut DirectAlignment<'_>,
    ) -> Result<(Vec<Loadout>, LoadoutDependencyCoverage), CatalogError> {
        self.collect_rows(
            input,
            &ResolverInputs::new(self.archive, self.forge),
            wanted,
            coverage,
            alignment,
        )
    }

    fn collect_rows(
        &self,
        input: &OriginalCatalogInput<'_, '_>,
        inputs: &ResolverInputs<'_>,
        wanted: Vec<Wanted>,
        coverage: &mut CatalogRecordCoverage,
        alignment: &mut DirectAlignment<'_>,
    ) -> Result<(Vec<Loadout>, LoadoutDependencyCoverage), CatalogError> {
        if wanted.is_empty() {
            let mut resolver = EquipmentDependencyCoverage::default();
            resolver.finish(self.archive, &ExportLedger::default())?;
            return Ok((
                Vec::new(),
                LoadoutDependencyCoverage {
                    resolver,
                    alignment: Vec::new(),
                },
            ));
        }
        let mut rows = Vec::new();
        let dependencies = self.resolve_prepared_rows(
            input,
            inputs,
            wanted.into_iter(),
            LoadoutCoverage::Strict(coverage),
            alignment,
            |row| {
                rows.push(row);
                Ok(())
            },
        )?;
        Ok((rows, dependencies))
    }

    pub(super) fn resolve_prepared_rows(
        &self,
        input: &OriginalCatalogInput<'_, '_>,
        sources: &ResolverInputs<'_>,
        wanted: impl Iterator<Item = Wanted>,
        coverage: LoadoutCoverage<'_>,
        alignment: &mut DirectAlignment<'_>,
        accept: impl FnMut(Loadout) -> Result<(), CatalogError>,
    ) -> Result<LoadoutDependencyCoverage, CatalogError> {
        let (resolver, alignment) = if let Some(caches) = &sources.alignment_cache {
            caches.with_cache(|cache| {
                let mut cached = if sources.retention.retains_rows() {
                    CachedAlignment::for_fleet(alignment, cache)
                } else {
                    CachedAlignment::new(alignment, cache)
                };
                let resolver =
                    self.resolve_prepared(input, sources, wanted, coverage, &mut cached, accept)?;
                Ok((resolver, cached.dependencies()))
            })?
        } else {
            let resolver =
                self.resolve_prepared(input, sources, wanted, coverage, alignment, accept)?;
            (resolver, alignment.dependencies().collect())
        };
        Ok(LoadoutDependencyCoverage {
            resolver,
            alignment,
        })
    }

    fn resolve_prepared(
        &self,
        input: &OriginalCatalogInput<'_, '_>,
        sources: &ResolverInputs<'_>,
        wanted: impl Iterator<Item = Wanted>,
        mut coverage: LoadoutCoverage<'_>,
        alignment: &mut dyn AlignmentLookup,
        mut accept: impl FnMut(Loadout) -> Result<(), CatalogError>,
    ) -> Result<EquipmentDependencyCoverage, CatalogError> {
        let mut resolver = EquipmentDependencyCoverage::default();
        let seed = ExportLedger::default();
        let issue_reporting = coverage.issue_reporting();
        let coverage = coverage.coverage();
        let mut fold = EquipmentCoverageFold::default();
        let rejections = matches!(sources.retention, LoadoutRetention::MarkerFleet)
            .then(ResolverRejections::default);
        let mut resolve = |ordered: &mut dyn Iterator<Item = OrderedOwner>| {
            let read = resolution::read_rows(
                &sources.files,
                &sources.entities,
                ordered,
                ResolverEvidence {
                    mount_flags: sources.mount_flags,
                    seed: &seed,
                    alignment,
                    record_reader: sources.record_reader(),
                    use_compaction: UseCompaction::AtProjectionEnd,
                    issue_reporting,
                    retention: sources.retention,
                    complete_inspections: sources.complete_inspections.as_ref(),
                    rejections: rejections.as_ref(),
                },
                input,
                self.cancel,
                |row| {
                    if (!row.port_inventory_complete || !row.issues.is_empty())
                        && row.reportable_issues.is_none()
                    {
                        coverage.incomplete_fields.push(row.root_record_index);
                    }
                    accept(row)
                },
            )?;
            for failure in read.failures {
                let index = failure.record().index();
                coverage.incomplete_fields.push(index);
                resolver.record_failure(index);
            }
            fold.observe(&read.ledger)
        };
        if rejections.is_some() {
            resolution::with_owner_batches(wanted, resolve)?;
        } else {
            resolve(&mut resolution::in_catalog_order(wanted))?;
        }
        fold.finish(self.archive, &mut resolver)?;
        Ok(resolver)
    }
}
