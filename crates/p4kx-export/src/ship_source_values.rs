// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Physical Ship values without dependency or source assessments.

use p4kx_assembly::RunningGear;
use p4kx_extraction::{EvidenceStatus, SourcedValue};

use super::ship_index::ShipValues;
use crate::canonical_record_header::CanonicalRecordHeader;
use crate::catalog_text_contract::{GameTextRef, PublicNameRef};
use crate::catalog_v3::authored_fields::ship_presentation::{
    ShipAttachmentManufacturer, ShipVehicleManufacturer,
};
use crate::catalog_v3::authored_fields::ship_source_read::ShipPlayabilityInputs;
use crate::catalog_v3::radar_cross_section::RadarProperties;
use crate::contract_insurance::ShipInsurance;
use crate::resource_number::ResourceNumber;
pub use crate::ship_base::ShipCargoMountValue;
use crate::ship_base::ShipCargoValues;
use crate::variant_decision::VariantDecision;
use crate::variant_target::VariantTarget;
use crate::{MassBasis, Playability, VehicleKind};

/// Ship values including insurance and installed grid positions.
pub type ShipSourceValues<'source> = ShipValues<'source, ShipSourceValue<'source>>;

/// The measured mass and the selected calculation method.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct ShipMassValue {
    /// Mass in kilograms.
    pub kg: f64,
    /// Part sum or physics fallback.
    pub basis: MassBasis,
}

/// Original fields and measured values of one physical Ship.
/// Missing values and measured totals do not certify absence or completeness.
#[derive(Debug)]
#[non_exhaustive]
pub struct ShipSourceValue<'source> {
    /// Physical Record identity and metadata.
    pub source: CanonicalRecordHeader<'source>,
    /// Display name reference into the result's public names.
    pub name: SourcedValue<PublicNameRef>,
    /// Description reference into the result's game texts.
    pub description: SourcedValue<GameTextRef>,
    /// Role reference into the result's public names.
    pub role: SourcedValue<PublicNameRef>,
    /// Career reference into the result's public names.
    pub career: SourcedValue<PublicNameRef>,
    /// Signature system radar fields.
    pub radar_properties: SourcedValue<RadarProperties>,
    /// Crew size declared by the vehicle.
    pub crew_size: SourcedValue<ResourceNumber>,
    /// Manufacturer declared by the vehicle.
    pub vehicle_manufacturer: ShipVehicleManufacturer<'source>,
    /// Manufacturer declared by the attachment.
    pub attachment_manufacturer: ShipAttachmentManufacturer<'source>,
    /// Authored vehicle implementation path.
    pub vehicle_definition: SourcedValue<&'source str>,
    /// Vehicle classification when available.
    pub vehicle_kind: Option<VehicleKind>,
    /// Declared attachment size.
    pub size: SourcedValue<ResourceNumber>,
    /// Tags offered by the vehicle's item ports.
    pub item_port_tags: Option<Vec<String>>,
    /// Tags required by the vehicle.
    pub required_item_tags: Option<Vec<String>>,
    /// Mass in kilograms and the basis used to calculate it.
    pub mass: Option<ShipMassValue>,
    /// Total health of reached hull parts.
    pub hull_health: Option<f64>,
    /// Running gear from the effective vehicle.
    pub running_gear: Option<Box<RunningGear>>,
    /// Reached capacities by role.
    pub cargo: ShipCargoValues,
    /// Reached cargo grids in Loadout order.
    pub mounts: Vec<ShipCargoMountValue>,
    /// Insurance parameters including claim times and expedite fees.
    pub insurance: SourcedValue<Box<ShipInsurance<'source>>>,
    /// Playability when a decision was possible.
    pub playability: Option<Playability>,
    /// Original crew and control inputs.
    pub playability_inputs: ShipPlayabilityInputs<'source>,
    /// Source and dependency checks skipped for this Ship.
    pub evidence: EvidenceStatus,
    pub(crate) definition_prefix_complete: bool,
    pub(crate) variant: Option<VariantDecision>,
}

impl ShipSourceValue<'_> {
    /// Borrows the unassessed physical variant decision when the query compared Ships.
    #[must_use]
    pub fn variant_of(&self) -> Option<&SourcedValue<VariantTarget>> {
        self.variant.as_ref().map(VariantDecision::expanded)
    }
}
