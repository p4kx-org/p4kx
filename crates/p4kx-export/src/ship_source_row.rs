// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{FieldOrigins, SourceUseRef, SourcedValue};

use crate::canonical_record_header::CanonicalRecordHeader;
use crate::catalog_projections::ship_base_facts::ShipBaseFacts;
use crate::catalog_text_contract::{GameTextRef, PublicNameRef};
use crate::catalog_v3::authored_fields::ship_presentation::{
    ShipAttachmentManufacturer, ShipVehicleManufacturer,
};
use crate::catalog_v3::authored_fields::ship_source_read::{ShipPlayabilityInputs, ShipSourceRead};
use crate::catalog_v3::radar_cross_section::RadarProperties;
use crate::contract::Ship;
use crate::contract_insurance::ShipInsurance;
use crate::loadout::ledger::{
    MissingVehicleSource, ShipAggregateValues, ShipVehicleField, VehicleTags,
};
use crate::resource_number::ResourceNumber;
use crate::ship_base::ShipCargoSource;
use crate::variant_decision::VariantDecision;
use crate::variant_target::VariantTarget;
use crate::{CatalogError, MassBasis, Playability, VehicleKind};

/// Canonical source-backed fields of one physical Ship, including resolved mass and hull.
#[derive(Debug)]
pub struct ShipSource<'source> {
    ship: Ship<'source>,
    base_facts: ShipBaseFacts,
    tags: VehicleTags,
    has_variant: bool,
    missing_vehicle_source: Option<Box<MissingVehicleSource>>,
}

impl<'source> ShipSource<'source> {
    pub(crate) fn from_read(
        mut source: ShipSourceRead<'_, 'source>,
        mut aggregates: ShipAggregateValues,
        playability: SourcedValue<Playability>,
    ) -> Result<Self, CatalogError> {
        let base_facts = ShipBaseFacts::new(&source.header, aggregates.cargo);
        source.numbers = Vec::new();
        let missing_vehicle_source = aggregates.vehicle.missing_source.take();
        Ok(Self {
            ship: Ship::from_read(source, aggregates.vehicle, playability)?,
            base_facts,
            tags: aggregates.tags,
            has_variant: false,
            missing_vehicle_source,
        })
    }

    #[cfg(test)]
    pub(crate) const fn direct_row(&self) -> &Ship<'source> {
        &self.ship
    }

    pub(crate) fn set_variant(&mut self, decision: VariantDecision) {
        self.ship.variant_of = decision;
        self.has_variant = true;
    }

    /// Borrows the serializable Catalog row when this request compared Ship variants.
    #[must_use]
    pub const fn catalog_row(&self) -> Option<&Ship<'source>> {
        if self.has_variant {
            Some(&self.ship)
        } else {
            None
        }
    }

    pub(crate) const fn variant_decision(&self) -> &VariantDecision {
        &self.ship.variant_of
    }

    /// Borrows the physical variant decision when this is a canonical Ship query.
    #[must_use]
    pub fn variant_of(&self) -> Option<&SourcedValue<VariantTarget>> {
        self.has_variant.then(|| self.ship.variant_of.expanded())
    }

    /// Returns the provenance set referenced by the canonical variant decision.
    #[must_use]
    pub fn variant_source_use_set_ref(&self) -> Option<u32> {
        self.ship.variant_of.source_use_set_ref()
    }

    /// Borrows failed operations of the canonical variant decision apart from contributors.
    #[must_use]
    pub fn variant_failed_source_uses(&self) -> &[SourceUseRef] {
        self.ship.variant_of.failed_source_uses()
    }

    /// Borrows the original physical Record header.
    #[must_use]
    pub const fn source(&self) -> &CanonicalRecordHeader<'source> {
        &self.ship.header
    }

    /// Borrows the original vehicle or exosuit attachment name reference.
    #[must_use]
    pub const fn name(&self) -> &SourcedValue<PublicNameRef> {
        &self.ship.name
    }

    /// Borrows the protected vehicle-description reference.
    #[must_use]
    pub const fn description(&self) -> &SourcedValue<GameTextRef> {
        &self.ship.description
    }

    /// Borrows the authored vehicle-role reference.
    #[must_use]
    pub const fn role(&self) -> &SourcedValue<PublicNameRef> {
        &self.ship.role
    }

    /// Borrows the authored career reference.
    #[must_use]
    pub const fn career(&self) -> &SourcedValue<PublicNameRef> {
        &self.ship.career
    }

    /// Borrows the selected radar contact and its cross-section variant.
    #[must_use]
    pub const fn radar_properties(&self) -> &SourcedValue<RadarProperties> {
        &self.ship.radar_properties
    }

    /// Borrows the original exact crew size.
    #[must_use]
    pub const fn crew_size(&self) -> &SourcedValue<ResourceNumber> {
        &self.ship.crew_size
    }

    /// Borrows the selected vehicle manufacturer.
    #[must_use]
    pub const fn vehicle_manufacturer(&self) -> &ShipVehicleManufacturer<'source> {
        &self.ship.vehicle_manufacturer
    }

    /// Borrows the independent attachment manufacturer.
    #[must_use]
    pub const fn attachment_manufacturer(&self) -> &ShipAttachmentManufacturer<'source> {
        &self.ship.attachment_manufacturer
    }

    /// Borrows the unnormalized authored vehicle selector.
    #[must_use]
    pub const fn vehicle_definition(&self) -> &SourcedValue<&'source str> {
        &self.ship.vehicle_definition
    }

    /// Borrows the vehicle kind with its original path and rolling-part decision.
    #[must_use]
    pub const fn vehicle_kind(&self) -> &SourcedValue<VehicleKind> {
        &self.ship.vehicle_kind
    }

    /// Borrows the original exact attachment size.
    #[must_use]
    pub const fn size(&self) -> &SourcedValue<ResourceNumber> {
        &self.ship.size
    }

    /// Borrows the tags offered by the vehicle's effective root declaration.
    #[must_use]
    pub const fn item_port_tags(&self) -> &SourcedValue<Vec<String>> {
        &self.tags.item_port_tags
    }

    /// Borrows the item tags required by the vehicle's effective root declaration.
    #[must_use]
    pub const fn required_item_tags(&self) -> &SourcedValue<Vec<String>> {
        &self.tags.required_item_tags
    }

    /// Borrows the canonical hull mass in kilograms.
    #[must_use]
    pub const fn mass(&self) -> &SourcedValue<f64> {
        &self.ship.mass
    }

    /// Borrows the original mass-selection basis.
    #[must_use]
    pub const fn mass_basis(&self) -> &SourcedValue<MassBasis> {
        &self.ship.mass_basis
    }

    /// Borrows the canonical structural hull health.
    #[must_use]
    pub const fn hull_health(&self) -> &SourcedValue<f64> {
        &self.ship.hull_health
    }

    /// Borrows the wheel settings after the selected modification has been applied.
    #[must_use]
    pub const fn running_gear(&self) -> &SourcedValue<Box<p4kx_assembly::RunningGear>> {
        &self.ship.running_gear
    }

    /// Borrows field markers keyed by JSON Pointer relative to the running gear value.
    #[must_use]
    pub const fn running_gear_origins(&self) -> &FieldOrigins {
        &self.ship.running_gear_origins
    }

    pub(crate) fn missing_vehicle_source<T>(
        &self,
        field: ShipVehicleField,
        cell: &SourcedValue<T>,
    ) -> Option<&MissingVehicleSource> {
        self.missing_vehicle_source
            .as_deref()
            .filter(|source| source.affects(field, cell))
    }

    /// Borrows the canonical cargo projection and its positive mount evidence.
    #[must_use]
    pub const fn cargo(&self) -> &ShipCargoSource {
        self.base_facts.cargo()
    }

    /// Borrows the canonical Ship base facts projection and its sourced cargo operands.
    #[must_use]
    pub const fn base_facts(&self) -> &ShipBaseFacts {
        &self.base_facts
    }

    /// Borrows the original insurance declaration and parameter states.
    #[must_use]
    pub const fn insurance(&self) -> &SourcedValue<Box<ShipInsurance<'source>>> {
        &self.ship.insurance
    }

    /// Borrows the canonical classification and its immediate source evidence.
    #[must_use]
    pub const fn playability(&self) -> &SourcedValue<Playability> {
        &self.ship.playability
    }

    /// Borrows the authored crew-manifest inputs.
    #[must_use]
    pub const fn playability_inputs(&self) -> &ShipPlayabilityInputs<'source> {
        &self.ship.playability_inputs
    }
}
