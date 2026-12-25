// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::cell::RefCell;

use p4kx_extraction::{
    CancelToken, Guid, RecordTree, SourceUses, SourceValueState, SourcedValue, Value,
};

use super::super::ship_presentation;
use super::selection::SelectedSource;
use super::{Observed, ShipAggregateOperands, aggregate, fields, variant_operands};
use crate::catalog_projection::CatalogProjection;
use crate::catalog_read::original::OriginalFlowFields;
use crate::catalog_text_contract::PublicNameRef;
use crate::playability_rules::Evidence;
use crate::record_observation::RecordObservation;
use crate::selection::Exosuit;
use crate::source_fields::FieldError;
use crate::template_field_capture::TemplateFieldCapture;
use crate::{CatalogError, ExportAccountingError, Playability};

pub(crate) struct IndexFields<'source, T> {
    pub(crate) name: SourcedValue<PublicNameRef>,
    pub(crate) manufacturer_guid: SourcedValue<Guid>,
    pub(crate) attachment_tags: SourcedValue<&'source str>,
    pub(crate) details: T,
}

pub(crate) struct Checked {
    pub(crate) playability: SourcedValue<Playability>,
    pub(crate) aggregate: ShipAggregateOperands,
    pub(crate) notes: Vec<FieldError>,
}

pub(crate) fn read<'source>(
    tree: &RecordTree<'source>,
    projection: &CatalogProjection<'_, 'source>,
    admission: &RecordObservation<'_, 'source>,
    evidence: &Evidence,
    cancel: Option<&CancelToken>,
) -> Result<IndexFields<'source, Checked>, CatalogError> {
    let input = projection.original();
    project(
        tree,
        projection,
        admission,
        cancel,
        |fields, vehicle, mut notes| {
            let crew = SelectedSource::read(
                fields.originals,
                "Components",
                "SEntityComponentCrewManifestParams",
            )?;
            let operands = variant_operands::read_selected(
                fields, input, admission, vehicle, &crew, &mut notes,
            )?;
            let (aggregate, _) =
                aggregate::read(fields, vehicle, operands.modification, &mut notes)?;
            let playability =
                operands
                    .playability
                    .decide(tree, operands.vehicle, evidence, input)?;
            Ok(Checked {
                playability,
                aggregate,
                notes,
            })
        },
    )
}

pub(crate) fn values<'source>(
    tree: &RecordTree<'source>,
    projection: &CatalogProjection<'_, 'source>,
    admission: &RecordObservation<'_, 'source>,
    evidence: &Evidence,
    cancel: Option<&CancelToken>,
) -> Result<IndexFields<'source, Option<Playability>>, CatalogError> {
    project(tree, projection, admission, cancel, |_, vehicle, _| {
        Ok(playability(tree, vehicle, evidence))
    })
}

pub(super) fn playability(
    tree: &RecordTree<'_>,
    vehicle: &SelectedSource<'_, '_>,
    evidence: &Evidence,
) -> Option<Playability> {
    if let Some(exosuit) = Exosuit::from_header(tree.record_path(), tree.name(), tree.type_name()) {
        return exosuit
            .supports_control(tree)
            .then_some(Playability::Player);
    }
    let body = match vehicle.value {
        Some(Value::Struct(body)) => Some(body),
        _ => None,
    };
    crate::playability_rules::ship(tree, body, evidence)
}

fn project<'source, T>(
    tree: &RecordTree<'source>,
    projection: &CatalogProjection<'_, 'source>,
    admission: &RecordObservation<'_, 'source>,
    cancel: Option<&CancelToken>,
    finish: impl for<'read> FnOnce(
        Observed<'_, '_, 'read, 'source>,
        &SelectedSource<'read, 'source>,
        Vec<FieldError>,
    ) -> Result<T, CatalogError>,
) -> Result<IndexFields<'source, T>, CatalogError> {
    let input = projection.original();
    let scope = input.record_scope(admission.record(), tree)?;
    let originals = OriginalFlowFields::read(&scope, cancel)?;
    let capture = TemplateFieldCapture::new(&originals, input, admission)?;
    let numbers = RefCell::new(Vec::new());
    let fields = Observed::definition(&originals, input, &capture, &numbers);
    let vehicle = SelectedSource::read(&originals, "Components", crate::ship::VEHICLE_COMPONENT)?;
    let attachment = SelectedSource::read(&originals, "Components", "SAttachableComponentParams")?;
    let mut notes = Vec::new();
    let name = name(tree, projection, fields, &vehicle, &attachment, &mut notes)?;
    let manufacturer_guid = fields::selected(fields, &vehicle, |owner| {
        let link = owner.record_link("manufacturer", &mut notes)?;
        child(originals.sources(), link, |target| target.guid())
    })?;
    let attachment_tags = fields::selected(fields, &attachment, |owner| {
        let tags = owner.declared_owned("AttachDef", &mut notes, |definition, notes| {
            definition.borrowed_label("Tags", notes)
        })?;
        child(originals.sources(), tags, Clone::clone)
    })?;
    Ok(IndexFields {
        name,
        manufacturer_guid,
        attachment_tags,
        details: finish(fields, &vehicle, notes)?,
    })
}

fn name<'source>(
    tree: &RecordTree<'source>,
    projection: &CatalogProjection<'_, 'source>,
    fields: Observed<'_, '_, '_, 'source>,
    vehicle: &SelectedSource<'_, 'source>,
    attachment: &SelectedSource<'_, 'source>,
    notes: &mut Vec<FieldError>,
) -> Result<SourcedValue<PublicNameRef>, CatalogError> {
    let originals = fields.originals;
    let name = match vehicle.value {
        Some(value) => fields.at_owner(originals.fact(value)?).ship_locale(
            "vehicleName",
            &vehicle.prefix,
            notes,
            |fact| projection.public_name_fact(fact),
        )?,
        None => vehicle.missing(originals.sources()),
    };
    if name.state() == SourceValueState::Absent
        && Exosuit::from_header(tree.record_path(), tree.name(), tree.type_name()).is_some()
    {
        let fallback = fields::selected(fields, attachment, |owner| {
            ship_presentation::read_exosuit_name(owner, projection, notes)
        })?;
        return Ok(originals
            .sources()
            .add_value_origins(fallback, &[name.origin()])?);
    }
    Ok(name)
}

fn child<T, U>(
    sources: &SourceUses,
    parent: SourcedValue<T>,
    select: impl FnOnce(&T) -> SourcedValue<U>,
) -> Result<SourcedValue<U>, CatalogError> {
    match parent.value() {
        Some(value) => Ok(sources.add_value_origins(select(value), &[parent.origin()])?),
        None => parent.try_map(|_| Err(ExportAccountingError::ConflictingSourceDatum.into())),
    }
}
