// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::cell::RefCell;

use p4kx_extraction::{CancelToken, RecordTree, SourceValueState, SourcedValue, StructValue};

use super::Observed;
use super::ship_presentation::{self, ShipPresentation};
use crate::canonical_record_header::CanonicalRecordHeader;
use crate::catalog_number_capture::{CapturedNumber, NumberCapture};
use crate::catalog_projection::CatalogProjection;
use crate::catalog_read::original::OriginalFlowFields;
use crate::catalog_v3::radar_cross_section::RadarProperties;
use crate::contract_insurance::ShipInsurance;
use crate::paint_port::record as record_paint;
use crate::playability_projection::OwnerProof;
use crate::playability_rules::Evidence;
use crate::record_observation::RecordObservation;
use crate::resource_number::ResourceNumber;
use crate::selection::Exosuit;
use crate::source_fields::FieldError;
use crate::template_field_capture::TemplateFieldCapture;
use crate::{CatalogError, Playability};

#[path = "ship_aggregate_source.rs"]
mod aggregate;
#[path = "ship_source_fields.rs"]
pub(super) mod fields;
#[path = "ship_index_fields.rs"]
pub(crate) mod index;
#[path = "ship_insurance_source.rs"]
mod insurance;
#[path = "ship_playability_inputs.rs"]
mod playability_inputs;
#[path = "ship_source_selection.rs"]
mod selection;
#[path = "ship_source_standalone.rs"]
pub(crate) mod standalone;
#[path = "ship_variant_operands.rs"]
mod variant_operands;

pub(crate) use aggregate::ShipAggregateOperands;
pub use playability_inputs::ShipPlayabilityInputs;
use selection::SelectedSource;
pub(crate) use variant_operands::probe::{DefinitionMembership, read as read_variant_operands};

#[cfg(test)]
#[path = "ship_source_tests.rs"]
mod tests;

pub(crate) struct ShipSourceRead<'read, 'source> {
    pub(crate) header: CanonicalRecordHeader<'source>,
    pub(crate) vehicle: Option<&'read StructValue<'source>>,
    pub(crate) presentation: ShipPresentation<'source>,
    pub(crate) radar_properties: SourcedValue<RadarProperties>,
    pub(crate) crew_size: SourcedValue<ResourceNumber>,
    pub(crate) vehicle_definition: SourcedValue<&'source str>,
    pub(crate) insurance: SourcedValue<Box<ShipInsurance<'source>>>,
    pub(crate) playability_inputs: ShipPlayabilityInputs<'source>,
    pub(crate) playability_proof: OwnerProof,
    pub(crate) notes: Vec<FieldError>,
    pub(crate) aggregate: ShipAggregateOperands,
    pub(crate) physics_notes: Vec<FieldError>,
    pub(crate) numbers: Vec<CapturedNumber>,
    pub(crate) unchecked_variant: crate::variant_decision::VariantDecision,
}

pub(crate) fn read<'read, 'source>(
    tree: &'read RecordTree<'source>,
    projection: &'read CatalogProjection<'_, 'source>,
    admission: &'read RecordObservation<'_, 'source>,
    cancel: Option<&CancelToken>,
) -> Result<ShipSourceRead<'read, 'source>, CatalogError> {
    read_with_record_paint(tree, projection, admission, cancel, None)
}

/// Reads the original Ship and optionally visits its physical Paint inputs.
pub(crate) fn read_with_record_paint<'read, 'source>(
    tree: &'read RecordTree<'source>,
    projection: &'read CatalogProjection<'_, 'source>,
    admission: &'read RecordObservation<'_, 'source>,
    cancel: Option<&CancelToken>,
    paint: Option<&mut record_paint::Observer<'_>>,
) -> Result<ShipSourceRead<'read, 'source>, CatalogError> {
    let input = projection.original();
    let scope = input.record_scope(admission.record(), tree)?;
    let originals = OriginalFlowFields::read(&scope, cancel)?;
    let source = read_originals(tree, projection, admission, &originals)?;
    if let Some(observe) = paint {
        record_paint::observe(&originals, observe)?;
    }
    Ok(source)
}

struct CheckedDetails<'read, 'source> {
    vehicle: Option<&'read StructValue<'source>>,
    vehicle_definition: SourcedValue<&'source str>,
    playability_proof: OwnerProof,
    aggregate: ShipAggregateOperands,
    physics_notes: Vec<FieldError>,
}

fn read_originals<'read, 'source>(
    tree: &'read RecordTree<'source>,
    projection: &'read CatalogProjection<'_, 'source>,
    admission: &'read RecordObservation<'_, 'source>,
    originals: &OriginalFlowFields<'_, 'read, 'source>,
) -> Result<ShipSourceRead<'read, 'source>, CatalogError> {
    let input = projection.original();
    let capture = TemplateFieldCapture::new(originals, input, admission)?;
    let numbers = RefCell::new(Vec::new());
    let fields = Observed::definition(originals, input, &capture, &numbers);
    let SourceFields {
        header,
        presentation,
        radar_properties,
        crew_size,
        insurance,
        playability_inputs,
        notes,
        details:
            CheckedDetails {
                vehicle,
                vehicle_definition,
                playability_proof,
                aggregate,
                physics_notes,
            },
    } = read_fields(tree, projection, fields, |vehicle, crew, notes| {
        let variant =
            variant_operands::read_selected(fields, input, admission, vehicle, crew, notes)?;
        let (aggregate, physics_notes) =
            aggregate::read(fields, vehicle, variant.modification, notes)?;

        Ok(CheckedDetails {
            vehicle: variant.vehicle,
            vehicle_definition: variant.definition,
            playability_proof: variant.playability,
            aggregate,
            physics_notes,
        })
    })?;
    Ok(ShipSourceRead {
        header,
        vehicle,
        presentation,
        radar_properties,
        crew_size,
        vehicle_definition,
        insurance,
        playability_inputs,
        playability_proof,
        notes,
        aggregate,
        physics_notes,
        numbers: NumberCapture::deduplicate(numbers.into_inner())?,
        unchecked_variant: crate::variant_decision::VariantDecision::unresolved(
            &input.origins().uses,
        ),
    })
}

pub(crate) struct SourceFields<'source, D> {
    pub(crate) header: CanonicalRecordHeader<'source>,
    pub(crate) presentation: ShipPresentation<'source>,
    pub(crate) radar_properties: SourcedValue<RadarProperties>,
    pub(crate) crew_size: SourcedValue<ResourceNumber>,
    pub(crate) insurance: SourcedValue<Box<ShipInsurance<'source>>>,
    pub(crate) playability_inputs: ShipPlayabilityInputs<'source>,
    pub(crate) details: D,
    notes: Vec<FieldError>,
}

pub(crate) struct Direct<'source> {
    pub(crate) definition_prefix_complete: bool,
    pub(crate) definition: SourcedValue<&'source str>,
    pub(crate) playability: Option<Playability>,
    pub(crate) physics_mass: Option<f32>,
}

pub(crate) fn values<'source>(
    tree: &RecordTree<'source>,
    projection: &CatalogProjection<'_, 'source>,
    admission: &RecordObservation<'_, 'source>,
    evidence: &Evidence,
    cancel: Option<&CancelToken>,
) -> Result<SourceFields<'source, Direct<'source>>, CatalogError> {
    let input = projection.original();
    let scope = input.record_scope(admission.record(), tree)?;
    let originals = OriginalFlowFields::read(&scope, cancel)?;
    let capture = TemplateFieldCapture::new(&originals, input, admission)?;
    let numbers = RefCell::new(Vec::new());
    let fields = Observed::definition(&originals, input, &capture, &numbers);
    read_fields(tree, projection, fields, |vehicle, _, notes| {
        Ok(Direct {
            definition_prefix_complete: vehicle.prefix.complete,
            definition: variant_operands::definition(fields, vehicle, notes)?,
            playability: index::playability(tree, vehicle, evidence),
            physics_mass: aggregate::physics_value(fields)?,
        })
    })
}

fn read_fields<'read, 'source, D>(
    tree: &RecordTree<'source>,
    projection: &CatalogProjection<'_, 'source>,
    fields: Observed<'_, '_, 'read, 'source>,
    details: impl FnOnce(
        &SelectedSource<'read, 'source>,
        &SelectedSource<'read, 'source>,
        &mut Vec<FieldError>,
    ) -> Result<D, CatalogError>,
) -> Result<SourceFields<'source, D>, CatalogError> {
    let originals = fields.originals;
    let vehicle = SelectedSource::read(originals, "Components", crate::ship::VEHICLE_COMPONENT)?;
    let attachment = SelectedSource::read(originals, "Components", "SAttachableComponentParams")?;
    let crew = SelectedSource::read(
        originals,
        "Components",
        "SEntityComponentCrewManifestParams",
    )?;
    let insured = SelectedSource::read(
        originals,
        "StaticEntityClassData",
        "SEntityInsuranceProperties",
    )?;
    let (presentation, mut notes) =
        read_presentation(fields, projection, tree, &vehicle, &attachment)?;
    let signature = SelectedSource::read(originals, "Components", "SSCSignatureSystemParams")?;
    let radar_properties = fields::selected(fields, &signature, |owner| {
        RadarProperties::field(owner, &mut notes)
    })?;
    let crew_size = fields::selected(fields, &vehicle, |owner| {
        owner.authored_number("crewSize", &mut notes)
    })?;
    let details = details(&vehicle, &crew, &mut notes)?;
    let insurance = insurance::read(fields, &insured, &mut notes)?;
    let playability_inputs = fields::crew(fields, &crew, &mut notes)?;

    Ok(SourceFields {
        header: CanonicalRecordHeader::read(tree, projection.original().origins())?,
        presentation,
        radar_properties,
        crew_size,
        insurance,
        playability_inputs,
        notes,
        details,
    })
}

fn read_presentation<'source>(
    fields: Observed<'_, '_, '_, 'source>,
    projection: &CatalogProjection<'_, 'source>,
    tree: &RecordTree<'source>,
    vehicle: &SelectedSource<'_, 'source>,
    attachment: &SelectedSource<'_, 'source>,
) -> Result<(ShipPresentation<'source>, Vec<FieldError>), CatalogError> {
    let (mut presentation, mut notes) = ship_presentation::read(
        fields,
        projection,
        vehicle.value,
        &vehicle.prefix,
        attachment.value,
        &attachment.prefix,
    )?;
    if presentation.name.state() == SourceValueState::Absent
        && Exosuit::from_header(tree.record_path(), tree.name(), tree.type_name()).is_some()
    {
        let name = fields::selected(fields, attachment, |owner| {
            ship_presentation::read_exosuit_name(owner, projection, &mut notes)
        })?;
        presentation.name = fields
            .originals
            .sources()
            .add_value_origins(name, &[presentation.name.origin()])?;
    }
    Ok((presentation, notes))
}

#[cfg(test)]
pub(crate) fn aggregate_for_test(
    tree: &RecordTree<'_>,
    input: &crate::build::original_input::OriginalCatalogInput<'_, '_>,
    admission: &RecordObservation<'_, '_>,
) -> Result<ShipAggregateOperands, CatalogError> {
    let scope = input.record_scope(admission.record(), tree)?;
    let originals = OriginalFlowFields::read(&scope, None)?;
    let capture = TemplateFieldCapture::new(&originals, input, admission)?;
    let numbers = RefCell::new(Vec::new());
    let fields = Observed::definition(&originals, input, &capture, &numbers);
    let vehicle = SelectedSource::read(&originals, "Components", crate::ship::VEHICLE_COMPONENT)?;
    let modification = aggregate::modification(fields, &vehicle, &mut Vec::new())?;
    aggregate::read(fields, &vehicle, modification, &mut Vec::new()).map(|(operands, _)| operands)
}
