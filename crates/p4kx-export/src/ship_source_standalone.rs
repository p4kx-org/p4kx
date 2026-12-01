// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::cell::RefCell;

use p4kx_extraction::{
    CancelToken, RecordTree, SourceUseRole, SourceValue, SourcedValue, StructValue, Value,
};

use super::selection::SelectedSource;
use super::{ShipAggregateOperands, aggregate, fields};
use crate::CatalogError;
use crate::build::original_input::OriginalCatalogInput;
use crate::canonical_record_header::CanonicalRecordHeader;
use crate::catalog_read::original::{OriginalFlowFields, OriginalValuePart};
use crate::catalog_v3::authored_fields::Observed;
use crate::playability_projection::OwnerProof;
use crate::record_fields;
use crate::record_observation::RecordObservation;
use crate::ship_base::{ShipSize, SizeSourceOrigins};
use crate::source_fields::FieldError;
use crate::template_field_capture::TemplateFieldCapture;

pub(crate) struct ShipInputs<'read, 'source> {
    pub(crate) header: CanonicalRecordHeader<'source>,
    pub(crate) operands: ShipAggregateOperands,
    pub(crate) size: ShipSize,
    pub(crate) playability: OwnerProof,
    pub(crate) vehicle: Option<&'read StructValue<'source>>,
}

pub(crate) fn read<'read, 'source>(
    tree: &'read RecordTree<'source>,
    input: &'read OriginalCatalogInput<'_, 'source>,
    admission: &'read RecordObservation<'_, 'source>,
    cancel: Option<&CancelToken>,
) -> Result<ShipInputs<'read, 'source>, CatalogError> {
    let scope = input.record_scope(admission.record(), tree)?;
    let originals = OriginalFlowFields::read(&scope, cancel)?;
    let capture = TemplateFieldCapture::new(&originals, input, admission)?;
    let numbers = RefCell::new(Vec::new());
    let fields = Observed::definition(&originals, input, &capture, &numbers);
    let vehicle = SelectedSource::read(&originals, "Components", crate::ship::VEHICLE_COMPONENT)?;
    let crew = SelectedSource::read(
        &originals,
        "Components",
        "SEntityComponentCrewManifestParams",
    )?;
    let mut notes = Vec::new();
    let attachment = SelectedSource::read(&originals, "Components", "SAttachableComponentParams")?;
    let mut size_source = None;
    let measure = fields::selected(fields, &attachment, |owner| {
        attachment_size(owner, &mut notes, &mut size_source)
    })?;
    let header = CanonicalRecordHeader::read(tree, input.origins())?;
    let sources = originals.sources();
    let source = size_source
        .map(|source| {
            let description = attachment.bind(sources, source)?;
            let file = sources
                .origin_with_origins([description.origin(), header.record_path().origin()], true)?;
            Ok::<_, CatalogError>(SizeSourceOrigins {
                file,
                descriptor: description.origin().clone(),
            })
        })
        .transpose()?;
    let modification = aggregate::modification(fields, &vehicle, &mut notes)?;
    let (operands, _) = aggregate::read(fields, &vehicle, modification, &mut notes)?;
    let playability = OwnerProof::capture(
        input,
        admission.record(),
        &originals,
        vehicle.value,
        crew.value,
    )?;
    let vehicle = match vehicle.value {
        Some(Value::Struct(value)) => Some(value),
        _ => None,
    };
    Ok(ShipInputs {
        header,
        operands,
        size: ShipSize { measure, source },
        playability,
        vehicle,
    })
}

fn attachment_size(
    owner: Observed<'_, '_, '_, '_>,
    notes: &mut Vec<FieldError>,
    source: &mut Option<SourcedValue<()>>,
) -> Result<SourcedValue<i64>, CatalogError> {
    let Some((_, definition)) = owner.originals.field(owner.owner, "AttachDef")? else {
        return owner.absent();
    };
    let state = match definition.value() {
        Value::Struct(_) => {
            let placement = owner.bind_field(
                definition,
                OriginalValuePart::ConcreteType,
                SourceValue::Present(()),
                SourceUseRole::Selector,
            )?;
            let definition_owner = owner.at_owner(definition);
            let size = definition_owner.scalar(
                "Size",
                "an integer representable as i64",
                notes,
                |fact| {
                    let size = record_fields::integer_value(fact.value());
                    if size.is_some() {
                        let selected = definition_owner.bind_field(
                            fact,
                            OriginalValuePart::Value,
                            SourceValue::Present(()),
                            SourceUseRole::Selector,
                        )?;
                        *source = Some(
                            owner
                                .originals
                                .sources()
                                .add_value_origins(selected, &[placement.origin()])?,
                        );
                    }
                    Ok(size)
                },
            )?;
            return Ok(owner
                .originals
                .sources()
                .add_value_origins(size, &[placement.origin()])?);
        }
        Value::Null => SourceValue::Null,
        Value::Error(_) => SourceValue::Unreadable,
        _ => SourceValue::Invalid,
    };
    owner.bind_field(
        definition,
        OriginalValuePart::Value,
        state,
        SourceUseRole::Selector,
    )
}
