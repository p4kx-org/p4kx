// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{RecordTree, SourcedValue};

use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_projections::ship_base_facts::ShipBaseFacts;
use crate::catalog_v3::authored_fields::ship_source_read::ShipSourceRead;
use crate::contract::Ship;
use crate::guid_text::CatalogGuid;
use crate::loadout::ledger::ShipVehicleValues;
use crate::paint_port::{RecordPaintInputs, VehicleFacts};
use crate::playability_rules::Evidence;
use crate::ship_base::ShipRead;
use crate::{CatalogError, ExportAccountingError, Playability};

#[path = "ship_source_identity.rs"]
mod identity;
pub(crate) use identity::ShipIdentity;
#[path = "ship_source_projection.rs"]
pub(crate) mod source_projection;
#[path = "ship_source_row.rs"]
mod source_row;
pub use source_row::ShipSource;

pub(crate) const VEHICLE_COMPONENT: &str = "VehicleComponentParams";

/// Projects original Ship fields together with the existing base, playability and paint results.
pub(crate) fn ship<'f>(
    tree: &RecordTree<'f>,
    source: ShipSourceRead<'_, 'f>,
    evidence: &Evidence,
    input: &OriginalCatalogInput<'_, '_>,
    read: ShipRead,
    aggregates: crate::loadout::ledger::ShipAggregateValues,
    record_paint: RecordPaintInputs,
) -> Result<(Ship<'f>, VehicleFacts, ShipBaseFacts), CatalogError> {
    let playability = source
        .playability_proof
        .decide(tree, source.vehicle, evidence, input)?;
    let base_facts = ShipBaseFacts::new(&source.header, aggregates.cargo);
    let guid_origin = source.header.guid.origin().clone();
    let ship = Ship::from_read(source, aggregates.vehicle, playability)?;
    let guid = CatalogGuid(tree.guid());
    let facts = VehicleFacts {
        source_record_index: Some(tree.record_index()),
        ship: guid,
        guid_origin,
        record: record_paint,
        implementation: read.paint_ports,
    };
    Ok((ship, facts, base_facts))
}

impl<'source> Ship<'source> {
    pub(crate) fn from_read(
        source: ShipSourceRead<'_, 'source>,
        vehicle: ShipVehicleValues,
        playability: SourcedValue<Playability>,
    ) -> Result<Self, CatalogError> {
        let header = source.header;
        let identity = ShipIdentity::read(&header)?;
        let source_record_index = header
            .record_index()
            .value()
            .copied()
            .ok_or(ExportAccountingError::MissingFieldInspection)?;
        let presentation = source.presentation;
        let vehicle_kind = source
            .playability_proof
            .exosuit_kind()
            .unwrap_or(vehicle.vehicle_kind);
        Ok(Self {
            source_record_index,
            header,
            identity,
            source_numbers: source.numbers,
            name: presentation.name,
            description: presentation.description,
            role: presentation.role,
            career: presentation.career,
            radar_properties: source.radar_properties,
            crew_size: source.crew_size,
            vehicle_manufacturer: presentation.vehicle_manufacturer,
            attachment_manufacturer: presentation.attachment_manufacturer,
            vehicle_definition: source.vehicle_definition,
            playability,
            vehicle_kind,
            size: presentation.size,
            mass: vehicle.mass,
            mass_basis: vehicle.mass_basis,
            hull_health: vehicle.hull_health,
            running_gear: vehicle.running_gear,
            running_gear_origins: vehicle.running_gear_origins,
            variant_of: source.unchecked_variant,
            insurance: source.insurance,
            playability_inputs: source.playability_inputs,
        })
    }
}
