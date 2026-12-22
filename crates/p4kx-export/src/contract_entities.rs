// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use p4kx_extraction::{FieldOrigin, FieldOrigins, SourcedValue};
use schemars::JsonSchema;
use serde::Serialize;

use crate::canonical_record_header::CanonicalRecordHeader;
use crate::catalog_number_capture::CapturedNumber;
use crate::catalog_text_contract::{GameTextRef, PublicNameRef};
use crate::catalog_v3::authored_fields::ship_presentation::{
    ShipAttachmentManufacturer, ShipVehicleManufacturer,
};
use crate::catalog_v3::authored_fields::ship_source_read::ShipPlayabilityInputs;
use crate::catalog_v3::radar_cross_section::RadarProperties;
use crate::contract::every_field_required;
use crate::contract_insurance::ShipInsurance;
use crate::guid_text::CatalogGuid;
use crate::paint::PaintAppearance;
use crate::resource_number::ResourceNumber;
use crate::ship::ShipIdentity;
use crate::{MassBasis, Playability, VehicleKind};

pub(crate) use crate::item::Item;

/// A paint: an item of the type `Paints` and the ships it fits.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
#[non_exhaustive]
pub struct Paint {
    /// The `guid` of the paint's entry in `items`, which holds its name and record.
    pub(crate) item_guid: CatalogGuid,
    /// The GUIDs of the ships the paint fits, ordered by GUID; empty when it fits none. Each
    /// is the `guid` of an entry of `ships`.
    pub(crate) ship_guids: Vec<CatalogGuid>,
    /// Authored visual links, omitted by the reduced compatibility projection.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(with = "PaintAppearance")]
    pub(crate) appearance: Option<Arc<PaintAppearance>>,
    /// Original evidence addressed by the projected field path.
    pub(crate) field_origins: PaintFieldOrigins,
}

#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct PaintFieldOrigins {
    #[serde(rename = "/itemGuid")]
    pub(crate) item_guid: FieldOrigin,
    #[serde(flatten)]
    pub(crate) ship_guids: FieldOrigins,
}

impl Paint {
    /// Borrows the authored logo and palette occurrences when visual links were requested.
    #[must_use]
    pub fn appearance(&self) -> Option<&PaintAppearance> {
        self.appearance.as_deref()
    }

    /// Returns the GUID of the physical Paint owner.
    #[must_use]
    pub const fn item_guid(&self) -> p4kx_extraction::Guid {
        self.item_guid.get()
    }

    /// Borrows the original physical Record header evidence for the Paint GUID.
    #[must_use]
    pub const fn item_guid_origin(&self) -> &FieldOrigin {
        &self.field_origins.item_guid
    }

    /// Borrows the compatible Ship origins addressed by `/shipGuids/{index}`.
    #[must_use]
    pub const fn ship_guid_origins(&self) -> &FieldOrigins {
        &self.field_origins.ship_guids
    }

    /// Returns compatible Ship GUIDs in canonical order.
    pub fn ship_guids(&self) -> impl ExactSizeIterator<Item = p4kx_extraction::Guid> + '_ {
        self.ship_guids.iter().copied().map(CatalogGuid::get)
    }
}

/// A ship, ground vehicle or playable exosuit from an original `EntityClassDefinition` Record.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub struct Ship<'a> {
    /// The original physical Record position within the source Build.
    #[serde(skip)]
    #[schemars(skip)]
    pub(crate) source_record_index: u32,
    #[serde(flatten)]
    pub(crate) header: CanonicalRecordHeader<'a>,
    #[serde(skip)]
    #[schemars(skip)]
    pub(crate) identity: ShipIdentity<'a>,
    #[serde(skip)]
    #[schemars(skip)]
    pub(crate) source_numbers: Vec<CapturedNumber>,
    /// The authored vehicle name or the playable exosuit's attachment localization name.
    pub(crate) name: SourcedValue<PublicNameRef>,
    /// The description, from `vehicleDescription` of the vehicle parameters.
    #[schemars(extend("x-gameText" = true))]
    pub(crate) description: SourcedValue<GameTextRef>,
    /// The role, from `vehicleRole`, e.g. `@vehicle_class_lightfreight`.
    pub(crate) role: SourcedValue<PublicNameRef>,
    /// The career, from `vehicleCareer`, e.g. `@vehicle_focus_transporter`.
    pub(crate) career: SourcedValue<PublicNameRef>,
    /// The radar contact on the selected signature component.
    pub(crate) radar_properties: SourcedValue<RadarProperties>,
    /// The original crew-size field of the selected Vehicle component.
    pub(crate) crew_size: SourcedValue<ResourceNumber>,
    /// The selected `VehicleComponentParams` occurrence and its manufacturer field.
    pub(crate) vehicle_manufacturer: ShipVehicleManufacturer<'a>,
    /// The selected `AttachDef` on the ship and its independent `Manufacturer` field.
    pub(crate) attachment_manufacturer: ShipAttachmentManufacturer<'a>,
    /// The exact authored vehicle selector, independently of normalized Archive lookup paths.
    pub(crate) vehicle_definition: SourcedValue<&'a str>,
    /// The kind derived from the original Record path and effective rolling parts.
    #[schemars(with = "SourcedValue<String>")]
    pub(crate) vehicle_kind: SourcedValue<VehicleKind>,
    /// The original `Size` of the selected `AttachDef`.
    pub(crate) size: SourcedValue<ResourceNumber>,
    /// Hull mass in kilograms from the selected Parts or Physics inputs, rounded to four decimals.
    /// A positive mass that rounds to zero remains present.
    pub(crate) mass: SourcedValue<f64>,
    /// The `parts` or `physics` basis selected for a present `mass`.
    #[schemars(with = "SourcedValue<String>")]
    pub(crate) mass_basis: SourcedValue<MassBasis>,
    /// The sum of positive structural part `damageMax` values, rounded to four decimals.
    pub(crate) hull_health: SourcedValue<f64>,
    /// Effective wheel settings and declared movement blocks of the selected vehicle.
    pub(crate) running_gear: SourcedValue<Box<p4kx_assembly::RunningGear>>,
    /// Origins at JSON Pointers relative to the running gear value.
    pub(crate) running_gear_origins: FieldOrigins,
    /// The sourced classification selected by the original Ship rules.
    #[schemars(with = "SourcedValue<String>")]
    pub(crate) playability: SourcedValue<Playability>,
    /// Sourced physical base in the unfiltered Build's canonical Ship cohort.
    pub(crate) variant_of: crate::variant_decision::VariantDecision,
    /// The original selected static insurance declaration and parameter states.
    pub(crate) insurance: SourcedValue<Box<ShipInsurance<'a>>>,
    /// Authored crew-manifest inputs, independently of the derived playability result.
    pub(crate) playability_inputs: ShipPlayabilityInputs<'a>,
}
