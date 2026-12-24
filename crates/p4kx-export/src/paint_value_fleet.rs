// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use p4kx_assembly::{self, ArchiveFiles, LoadoutError, PaintPort};
use p4kx_extraction::{Archive, CancelToken, Record, RecordTree, TagTreeIssues, TreeBuilder};

use super::{owners, record_inputs};
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_queries::equipment::EquipmentEntryFailure;
use crate::catalog_queries::equipment::dependency_coverage::EquipmentCoverageFold;
use crate::catalog_queries::{CatalogRecordCoverage, ValueSelection};
use crate::catalog_query_session;
use crate::catalog_read::original::OriginalFlowFields;
use crate::catalog_v3::tag_catalog::{self, CapturedTags};
use crate::guid_text::CatalogGuid;
use crate::loadout::ledger::VehicleValueReads;
use crate::paint::{PaintOwner, PaintValueMatches};
use crate::paint_port::{self, record};
use crate::{CatalogError, Kind};

/// Physical failures encountered while matching Paints to Ships.
#[derive(Debug)]
#[non_exhaustive]
pub struct PaintFleetValues {
    /// Physical selection failures and development leftovers among Ships.
    pub ship_records: ValueSelection,
    /// Problems seen while resolving Tag ancestry.
    pub tag_issues: TagTreeIssues,
    /// Physical Tag Records with failed reads.
    pub failed_tag_records: Vec<u32>,
    /// Ship Record indices with unreadable vehicle selectors or failed vehicle reads.
    pub failed_vehicles: Vec<u32>,
    /// Failed file reads and projections in first-observed order.
    pub failed_entries: Vec<EquipmentEntryFailure>,
}

pub(super) struct Fleet<'source> {
    pub(super) tags: CapturedTags<'source, 'source>,
    pub(super) matches: PaintValueMatches,
    pub(super) diagnostics: PaintFleetValues,
}

impl<'source> Fleet<'source> {
    pub(super) fn read(
        archive: &'source Archive,
        input: &'source OriginalCatalogInput<'source, 'source>,
        cancel: Option<&CancelToken>,
    ) -> Result<Self, CatalogError> {
        let tag_catalog::TagContextRead {
            context: tags,
            failures,
        } = tag_catalog::read_context(input.forge(), input, cancel)?;
        let mut records = CatalogRecordCoverage::default();
        let mut trees = TreeBuilder::new();
        let mut matches = PaintValueMatches::default();
        let mut vehicles = Vehicles::new(archive, input, cancel);
        for ship in input.forge().records() {
            catalog_query_session::checkpoint(cancel)?;
            if ship
                .record_path()
                .is_ok_and(|path| !Kind::Ships.matches_record_path(path))
            {
                continue;
            }
            if !owners::admitted(input, &ship, Kind::Ships, &mut records)?.0 {
                continue;
            }
            let Some(tree) = owners::read_tree(input, &mut trees, &ship, &mut records)? else {
                continue;
            };
            let mut ports: Vec<_> = record::values(&tree).collect();
            vehicles.append_ports(input, &ship, &tree, &mut ports, cancel)?;
            if !ports.is_empty() {
                let owner = PaintOwner {
                    record_index: ship.index(),
                    guid: CatalogGuid(ship.guid()),
                };
                matches.add(owner, ports, record::lowered_tags(&tree));
            }
        }
        let mut fold = EquipmentCoverageFold::default();
        fold.observe(&vehicles.observer.finish()?)?;
        Ok(Self {
            diagnostics: PaintFleetValues {
                ship_records: ValueSelection::physical(records),
                tag_issues: tags.tree().issues(),
                failed_tag_records: failures
                    .iter()
                    .map(|failure| failure.record().index())
                    .collect(),
                failed_vehicles: vehicles.failed,
                failed_entries: fold.take_failed_entries().collect(),
            },
            matches,
            tags,
        })
    }
}

struct Vehicles<'source> {
    files: ArchiveFiles<'source>,
    observer: Arc<VehicleValueReads<'source>>,
    failed: Vec<u32>,
}

impl<'source> Vehicles<'source> {
    fn new(
        archive: &'source Archive,
        input: &'source OriginalCatalogInput<'source, 'source>,
        cancel: Option<&CancelToken>,
    ) -> Self {
        Self {
            files: ArchiveFiles::new(archive),
            observer: Arc::new(VehicleValueReads::new(input, cancel)),
            failed: Vec::new(),
        }
    }

    fn append_ports(
        &mut self,
        input: &OriginalCatalogInput<'_, 'source>,
        ship: &Record<'source>,
        tree: &RecordTree<'source>,
        ports: &mut Vec<PaintPort>,
        cancel: Option<&CancelToken>,
    ) -> Result<(), CatalogError> {
        let selectors = record_inputs::vehicle_selectors(tree);
        if selectors.failed || tree.errors().next().is_some() {
            let scope = input.record_scope(ship, tree)?;
            let fields = OriginalFlowFields::read(&scope, cancel)?;
            record_inputs::observe(tree, &fields)?;
        }
        let result = if selectors.has_vehicle {
            catalog_query_session::checkpoint(cancel)?;
            p4kx_assembly::read_observed_vehicle_tree(
                input.forge(),
                ship,
                tree,
                &self.files,
                self.observer.clone(),
            )
        } else {
            Ok(None)
        };
        let vehicle_failed = match result {
            Ok(Some(vehicle)) => {
                for part in vehicle.item_ports() {
                    catalog_query_session::checkpoint(cancel)?;
                    if let Some(port) = part.item_port()
                        && paint_port::takes_paints(port)
                    {
                        ports.push(paint_port::value(port));
                    }
                }
                vehicle.issues().iter().any(|issue| {
                    !matches!(issue, LoadoutError::MissingVehicleImplementation { .. })
                })
            }
            Err(LoadoutError::ObservationStopped) => {
                self.observer.finish()?;
                return Err(CatalogError::Cancelled);
            }
            Ok(None) | Err(LoadoutError::MissingVehicleImplementation { .. }) => false,
            Err(_) => true,
        };
        if selectors.failed || vehicle_failed {
            self.failed.push(ship.index());
        }
        Ok(())
    }
}
