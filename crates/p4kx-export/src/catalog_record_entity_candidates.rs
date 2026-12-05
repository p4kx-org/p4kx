// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use p4kx_extraction::{CancelToken, CanonicalReadObserver, DataForge, Record, TreeBuilder};

use super::{BatchedOwners, COMPONENTS, Owner, Plan, component_filter};
use crate::catalog_queries::{CatalogRecordCoverage, CatalogRecordSelection};
use crate::catalog_query_session::checkpoint;
use crate::entity_selection::{self, Selected};
use crate::scan::{CRAFTER_FIELD, CRAFTER_STRUCT};
use crate::{CatalogError, Kind};

impl<'source> BatchedOwners<'source> {
    pub(in crate::build::catalog_queries) fn read_facility_owners(
        forge: &'source DataForge<'source>,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        observer: Option<Arc<dyn CanonicalReadObserver>>,
    ) -> Result<Self, CatalogError> {
        checkpoint(cancel)?;
        let probe = forge.checked_pointer_probe(
            COMPONENTS,
            crate::catalog_v3::catalog_facility::CANDIDATE_TYPES,
        );
        let mut regular = entity_candidates(forge, None, component_filter(forge, [probe]));
        let panels = crate::catalog_v3::catalog_facility::GatewayProbe::new(forge);
        Self::select(
            forge,
            selection,
            cancel,
            observer,
            |record, trees, coverage| {
                let failures = coverage.unreadable_headers.len();
                if regular(record, trees, coverage)? {
                    return Ok(true);
                }
                if coverage.unreadable_headers.len() != failures {
                    return Ok(false);
                }
                match panels.matches(record, trees) {
                    Ok(selected) => Ok(selected),
                    Err(p4kx_extraction::DataForgeError::ObservationStopped) => {
                        Err(CatalogError::Cancelled)
                    }
                    Err(_) => {
                        coverage.unreadable_bodies.push(record.index());
                        Ok(false)
                    }
                }
            },
        )
    }
}

impl<'source> Plan<'source> {
    pub(in crate::build::catalog_queries) fn visit_entities<E: From<CatalogError>>(
        forge: &'source DataForge<'source>,
        selection: CatalogRecordSelection,
        kinds: Option<&'static [Kind]>,
        cancel: Option<&CancelToken>,
        visit: impl FnMut(Owner<'source>, &mut CatalogRecordCoverage) -> Result<(), E>,
    ) -> Result<CatalogRecordCoverage, E> {
        Self::visit_with(
            forge,
            selection,
            cancel,
            None,
            entity_candidates(forge, kinds, |_, _| true),
            visit,
        )
    }
}

pub(super) fn entity_candidates<'source, Candidate>(
    forge: &'source DataForge<'source>,
    kinds: Option<&'static [Kind]>,
    mut may_match: Candidate,
) -> impl FnMut(
    &Record<'source>,
    &mut TreeBuilder<'source>,
    &mut CatalogRecordCoverage,
) -> Result<bool, CatalogError>
+ use<'source, Candidate>
where
    Candidate: FnMut(&Record<'source>, &mut TreeBuilder<'source>) -> bool,
{
    let crafter = forge.pointer_probe(CRAFTER_FIELD, CRAFTER_STRUCT);
    move |record, trees, coverage| {
        let classified = record.type_name().and_then(|source_type| {
            if source_type == p4kx_assembly::ENTITY_TYPE {
                entity_selection::select(record, None)
            } else {
                Ok(None)
            }
        });
        match classified {
            Err(_) => coverage.unreadable_headers.push(record.index()),
            Ok(Some(Selected::Leftover(kind)))
                if kinds.is_none_or(|kinds| kinds.contains(&kind)) =>
            {
                coverage.skipped_leftovers += 1;
            }
            Ok(Some(Selected::Entity(kind))) if kinds.is_none_or(|kinds| kinds.contains(&kind)) => {
                if kind != Kind::Crafters {
                    return Ok(may_match(record, trees));
                }
                match crafter
                    .as_ref()
                    .map_or(Ok(false), |probe| trees.holds(probe, record))
                {
                    Ok(holds) => return Ok(holds && may_match(record, trees)),
                    Err(_) => coverage.unreadable_headers.push(record.index()),
                }
            }
            Ok(_) => {}
        }
        Ok(false)
    }
}
