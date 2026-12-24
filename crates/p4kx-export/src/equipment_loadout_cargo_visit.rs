// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::num::NonZeroUsize;

use p4kx_assembly::ENTITY_TYPE;
use p4kx_extraction::{CancelToken, DataForge};

use super::read::{LoadoutCoverage, Query};
use super::{LoadoutOwnerSelection, LoadoutVisitSummary, roots, visit as loadout_visit};
use crate::CatalogError;
use crate::catalog_queries::{CatalogRecordSelection, ParsedCatalogQueries};
use crate::catalog_query_session::checkpoint;
use crate::catalog_v3::facility_instance::{FacilityConfiguration, FacilityInstance};
use crate::catalog_v3::facility_loadout_placements;
use crate::contract_loadout::{EntityKind, Loadout};
use crate::loadout::Wanted;

pub(crate) struct ReducedLoadoutOwner<'source> {
    pub(crate) root: Wanted,
    pub(crate) row: Option<&'source Loadout>,
    pub(crate) placements: &'source [FacilityInstance],
}

impl ParsedCatalogQueries<'_> {
    pub(crate) fn visit_reduced_loadouts<E: From<CatalogError>>(
        &self,
        cancel: Option<&CancelToken>,
        configurations: impl FnMut(u32) -> Result<Vec<FacilityConfiguration>, CatalogError>,
        visit: impl FnMut(ReducedLoadoutOwner<'_>) -> Result<(), E>,
    ) -> Result<LoadoutVisitSummary, E> {
        self.project_fallible(cancel, |archive, entry, forge| {
            project(
                &Query {
                    archive,
                    entry,
                    forge,
                    cancel,
                },
                configurations,
                visit,
            )
        })
    }
}

fn project<E: From<CatalogError>>(
    query: &Query<'_>,
    mut configurations: impl FnMut(u32) -> Result<Vec<FacilityConfiguration>, CatalogError>,
    mut visit: impl FnMut(ReducedLoadoutOwner<'_>) -> Result<(), E>,
) -> Result<LoadoutVisitSummary, E> {
    let class_headers_complete = class_headers_complete(query.forge, query.cancel)?;
    let selection = LoadoutOwnerSelection::Records(CatalogRecordSelection::All);
    roots::with_ordered_roots(
        query,
        selection,
        NonZeroUsize::MIN,
        |inputs, texts, owners, summary| {
            for root in owners {
                checkpoint(query.cancel)?;
                let ((owner, placements), _) = loadout_visit::with_resolved_owner(
                    query,
                    inputs,
                    texts,
                    root,
                    LoadoutCoverage::Reduced {
                        coverage: &mut summary.coverage,
                        class_headers_complete,
                    },
                    |input, _, owner| {
                        let placements = match (root.kind, owner.row.as_ref()) {
                            (EntityKind::Ship, Some(row)) => {
                                facility_loadout_placements::project_loadout(
                                    row,
                                    input.origins(),
                                    query.cancel,
                                    &mut configurations,
                                )?
                            }
                            (EntityKind::Ship, None) | (EntityKind::Item, _) => Vec::new(),
                        };
                        Ok((owner, placements))
                    },
                )?;
                checkpoint(query.cancel)?;
                visit(ReducedLoadoutOwner {
                    root,
                    row: owner.row.as_ref(),
                    placements: &placements,
                })?;
                summary.record_owner(owner.row.is_some(), &owner.dependencies);
            }
            Ok(())
        },
    )
}

fn class_headers_complete(
    forge: &DataForge<'_>,
    cancel: Option<&CancelToken>,
) -> Result<bool, CatalogError> {
    for record in forge.records() {
        checkpoint(cancel)?;
        match record.type_name() {
            Ok(ENTITY_TYPE) if record.name().is_err() => return Ok(false),
            Err(_) => return Ok(false),
            Ok(_) => {}
        }
    }
    Ok(true)
}

#[cfg(test)]
#[path = "equipment_loadout_cargo_visit_tests.rs"]
mod tests;
