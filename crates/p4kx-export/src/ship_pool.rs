// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::{Arc, Mutex};

use p4kx_assembly::{ArchiveFiles, Entities, VehicleImplementation};
use p4kx_extraction::{CancelToken, Record, RecordTree};

use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_v3::authored_fields::ship_source_read::ShipAggregateOperands;
use crate::export_ledger::ExportLedger;
use crate::loadout::ledger::{Capture, LoadoutPlacementOrigins, VehicleProjection};
use crate::paint_port::VehiclePorts;
use crate::ship_base::{
    ShipBase, ShipCargoObservation, ShipCargoSource, ShipLoadoutRead, ShipRead, ShipReader,
    StandaloneLoadoutCapture, VehicleReadParts,
};
use crate::{CatalogError, CatalogFailure, CatalogReadFailure, ExportAccountingError};

#[cfg(test)]
mod tests;

/// The ship readers not in use. A reader keeps the shared Entities and containers it has read, so
/// a reader taken for one ship and given back for the next keeps its caches across the splits of
/// a parallel scan.
pub(crate) struct ShipPool<'f> {
    entities: Arc<Entities<'f>>,
    files: &'f ArchiveFiles<'f>,
    idle: Mutex<Vec<ShipReader<'f>>>,
    plain_stop: Option<&'f (dyn Fn() -> bool + Sync)>,
    observed: Mutex<Vec<ObservedReader<'f>>>,
    single_pass_fleet: bool,
    standalone_loadout: bool,
    vehicle_paint_ports: bool,
}

struct ObservedReader<'f> {
    reader: ShipReader<'f>,
    capture: Arc<Capture<'f>>,
}

pub(crate) struct CatalogRead<'f> {
    pub(crate) read: Result<ShipRead, CatalogReadFailure<'f>>,
    pub(crate) ledger: ExportLedger,
    pub(crate) aggregates: Option<crate::loadout::ledger::ShipAggregateValues>,
    pub(crate) loadout_origins: Option<Vec<LoadoutPlacementOrigins>>,
}

impl<'f> ShipPool<'f> {
    pub(crate) const fn new(entities: Arc<Entities<'f>>, files: &'f ArchiveFiles<'f>) -> Self {
        Self {
            entities,
            files,
            idle: Mutex::new(Vec::new()),
            plain_stop: None,
            observed: Mutex::new(Vec::new()),
            single_pass_fleet: false,
            standalone_loadout: false,
            vehicle_paint_ports: false,
        }
    }

    pub(crate) const fn for_standalone(
        entities: Arc<Entities<'f>>,
        files: &'f ArchiveFiles<'f>,
    ) -> Self {
        let mut pool = Self::for_sdk_fleet(entities, files);
        pool.standalone_loadout = true;
        pool
    }

    pub(crate) const fn for_sdk_fleet(
        entities: Arc<Entities<'f>>,
        files: &'f ArchiveFiles<'f>,
    ) -> Self {
        let mut pool = Self::new(entities, files);
        pool.single_pass_fleet = true;
        pool
    }

    pub(crate) const fn with_vehicle_paint_ports(mut self, enabled: bool) -> Self {
        self.vehicle_paint_ports = enabled;
        self
    }

    pub(crate) const fn observes_vehicle_paint_ports(&self) -> bool {
        self.vehicle_paint_ports
    }

    pub(crate) const fn with_plain_stop(mut self, stop: &'f (dyn Fn() -> bool + Sync)) -> Self {
        self.plain_stop = Some(stop);
        self
    }

    pub(crate) fn read_base(&self, record: &Record<'f>) -> Result<ShipBase, CatalogFailure> {
        self.with_plain_reader(record, |reader| reader.read(record))
    }

    pub(crate) fn read(
        &self,
        record: &Record<'f>,
        tree: &RecordTree<'f>,
    ) -> Result<ShipRead, CatalogFailure> {
        self.with_plain_reader(record, |reader| {
            reader
                .read_plain(record, tree)
                .map(|read| read.into_catalog(tree))
                .map_err(CatalogReadFailure::into_interpreted)
        })
    }

    fn with_plain_reader<T>(
        &self,
        record: &Record<'f>,
        read: impl FnOnce(&mut ShipReader<'f>) -> Result<T, CatalogFailure>,
    ) -> Result<T, CatalogFailure> {
        let idle = || {
            self.idle
                .lock()
                .map_err(|error| CatalogFailure::of(record, &error))
        };
        let taken = idle()?.pop();
        let mut reader = taken.unwrap_or_else(|| {
            let reader = ShipReader::with_entities(Arc::clone(&self.entities), self.files);
            let reader = self.configure_fleet(reader);
            match self.plain_stop {
                Some(stop) => reader.with_stop(stop),
                None => reader,
            }
        });
        let result = read(&mut reader);
        idle()?.push(reader);
        result
    }

    fn configure_fleet(&self, reader: ShipReader<'f>) -> ShipReader<'f> {
        if self.single_pass_fleet {
            reader.retiring_single_use_fleet_vehicles()
        } else {
            reader
        }
    }

    fn acquire_reader(
        &self,
        sources: &ExportLedger,
        input: &'f OriginalCatalogInput<'f, 'f>,
        cancel: Option<&CancelToken>,
        projection: VehicleProjection,
    ) -> Result<ObservedReader<'f>, CatalogError> {
        // Cached XML evidence depends on the fields observed when the vehicle was parsed.
        let mut readers = crate::export_evidence_lock::lock(&self.observed)?;
        let index = readers
            .iter()
            .rposition(|item| item.capture.vehicle_projection() == projection);
        let taken = index.map(|index| readers.swap_remove(index));
        drop(readers);
        let observed = taken.unwrap_or_else(|| {
            let capture = Capture::for_input(input, sources, cancel, crate::Kind::Ships);
            let capture = Arc::new(
                capture
                    .with_vehicle_projection(projection)
                    .with_standalone_loadout(self.standalone_loadout)
                    .with_vehicle_paint_ports(self.vehicle_paint_ports),
            );
            let reader = ShipReader::with_observed_entities(
                Arc::clone(&self.entities),
                self.files,
                Arc::clone(&capture),
            );
            ObservedReader {
                reader: self.configure_fleet(reader),
                capture,
            }
        });
        observed.capture.check_input(input)?;
        observed.capture.seed_proofs(sources)?;
        Ok(observed)
    }

    /// Collects cargo capacity and its dependencies without measuring the vehicle.
    pub(crate) fn read_index_cargo(
        &self,
        operands: &ShipAggregateOperands,
        record: &Record<'f>,
        tree: &RecordTree<'f>,
        ledger: &mut ExportLedger,
        input: &'f OriginalCatalogInput<'f, 'f>,
        cancel: Option<&CancelToken>,
    ) -> Result<Result<ShipCargoSource, CatalogReadFailure<'f>>, CatalogError> {
        let mut observed = self.acquire_reader(ledger, input, cancel, VehicleProjection::Cargo)?;
        observed.capture.begin_vehicle(record, operands)?;
        let mut observation = ShipCargoObservation::new(&observed.capture);
        let read = observed
            .reader
            .read_observed_cargo(record, tree, &mut observation);
        let cargo = observed
            .capture
            .finish_cargo(record, read.as_ref().ok(), observation)?;
        ledger.merge(observed.capture.finish()?);
        crate::export_evidence_lock::lock(&self.observed)?.push(observed);
        match read {
            Err(error) => Ok(Err(error)),
            Ok(_) => Ok(Ok(cargo.ok_or(ExportAccountingError::UnobservedFailure)?)),
        }
    }

    /// Captures actual resolver and cargo dependencies while reusing their physical cache proofs.
    pub(crate) fn read_catalog(
        &self,
        operands: &ShipAggregateOperands,
        record: &Record<'f>,
        tree: &RecordTree<'f>,
        sources: &ExportLedger,
        input: &'f OriginalCatalogInput<'f, 'f>,
        cancel: Option<&CancelToken>,
    ) -> Result<CatalogRead<'f>, CatalogError> {
        let mut observed = self.acquire_reader(sources, input, cancel, VehicleProjection::Full)?;
        observed.capture.begin_vehicle(record, operands)?;
        let mut physics_used = false;
        let mut cargo = ShipCargoObservation::new(&observed.capture);
        let mut standalone_loadout = self
            .standalone_loadout
            .then(|| StandaloneLoadoutCapture::new(&observed.capture));
        let mut read = observed
            .reader
            .read_using(
                record,
                tree,
                |vehicle| self.measure_vehicle(&observed.capture, record.index(), vehicle),
                || {
                    physics_used = true;
                    operands.physics.value().copied()
                },
                Some(&mut cargo),
                ShipLoadoutRead::for_catalog(standalone_loadout.as_mut()),
            )
            .map(|read| read.into_catalog(tree));
        let loadout_origins = standalone_loadout
            .map(StandaloneLoadoutCapture::finish)
            .transpose()?;
        let aggregates = observed.capture.finish_vehicle(
            self.files.archive(),
            record,
            read.as_mut().ok(),
            physics_used,
            cargo,
        )?;
        let ledger = observed.capture.finish()?;
        crate::export_evidence_lock::lock(&self.observed)?.push(observed);
        Ok(CatalogRead {
            read,
            ledger,
            aggregates,
            loadout_origins,
        })
    }

    fn measure_vehicle(
        &self,
        capture: &Capture<'_>,
        record_index: u32,
        vehicle: &VehicleImplementation,
    ) -> VehicleReadParts {
        let totals = capture.vehicle_totals(record_index, vehicle);
        let paint_ports =
            match capture.ship_paint_ports(record_index, vehicle, self.files.archive()) {
                Ok(ports) => ports,
                Err(error) => {
                    capture.record_error(error);
                    Some(VehiclePorts::default())
                }
            };
        VehicleReadParts {
            totals,
            paint_ports,
        }
    }
}

#[cfg(test)]
#[path = "ship_pool_cache_tests.rs"]
mod cache_tests;

#[cfg(test)]
#[path = "ship_aggregate_transaction_tests.rs"]
mod aggregate_transaction_tests;

#[cfg(test)]
#[path = "ship_cargo_record_comparison_tests.rs"]
mod cargo_record_comparison_tests;

#[cfg(test)]
#[path = "ship_pool_paint_ports_tests.rs"]
mod paint_ports_tests;
