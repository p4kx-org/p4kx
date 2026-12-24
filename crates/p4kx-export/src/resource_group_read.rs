// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{CancelToken, Guid, RecordTree};

use crate::CatalogError;
use crate::build::original_input::OriginalCatalogInput;
use crate::canonical_record_header::CanonicalRecordHeader;
use crate::catalog_projection::CatalogProjection;
use crate::catalog_read::CatalogFields;
use crate::catalog_read::original::{ExampleBodyReceipt, OriginalFlowFields};
use crate::catalog_v3::resource_group_catalog::{ResourceGroup, ResourceGroupDefinition};
use crate::guid_text::CatalogGuid;
use crate::record_observation::RecordObservation;
use crate::resource_group::ParentChoice;
use crate::source_fields::FieldError;
use crate::template_field_capture::TemplateFieldCapture;

/// One projected group with exact source-coverage diagnostics.
pub(crate) struct ResourceGroupRead<'source> {
    pub(crate) value: ResourceGroup<'source>,
    pub(crate) notes: Vec<FieldError>,
}

/// Projects direct scalar facts independently of raw memberships and the chosen parent.
pub(crate) fn read<'source>(
    tree: &RecordTree<'source>,
    projection: &CatalogProjection<'_, 'source>,
    choice: ParentChoice<'_>,
    admission: &RecordObservation<'_, 'source>,
    cancel: Option<&CancelToken>,
) -> Result<ResourceGroupRead<'source>, CatalogError> {
    let read = read_definition(tree, projection, admission, cancel)?;
    let guid = CatalogGuid(tree.guid());
    let parent = crate::catalog_v3::resource_group_catalog::parent(
        projection.origins(),
        tree.record_index(),
        guid,
        choice,
    )?;
    Ok(ResourceGroupRead {
        value: ResourceGroup {
            guid,
            record_path: tree.record_path(),
            record_index: tree.record_index(),
            definition: read.value,
            parent,
        },
        notes: read.notes,
    })
}

pub(crate) struct ResourceGroupDefinitionRead<'source> {
    pub(crate) value: ResourceGroupDefinition<'source>,
    pub(crate) notes: Vec<FieldError>,
}

/// Reads direct facts without preparing any parent-family dependency.
pub(crate) fn read_definition<'source>(
    tree: &RecordTree<'source>,
    projection: &CatalogProjection<'_, 'source>,
    admission: &RecordObservation<'_, 'source>,
    cancel: Option<&CancelToken>,
) -> Result<ResourceGroupDefinitionRead<'source>, CatalogError> {
    let input = projection.original();
    let mut notes = Vec::new();
    let definition = with_fields(tree, input, admission, cancel, |fields| {
        definition(tree, projection, fields, &mut notes)
    })?;
    if input.collects_evidence() && tree.guid() == Guid::default() {
        notes.push(
            FieldError::Malformed {
                source_type: tree.type_name().to_owned(),
                field: "$guid".to_owned(),
                expected: "a non-nil Record identity",
            }
            .with_body(ExampleBodyReceipt::technical(
                input,
                admission.subject().clone(),
                "$guid",
            )?),
        );
    }
    Ok(ResourceGroupDefinitionRead {
        value: definition,
        notes,
    })
}

pub(crate) fn with_fields<'source, T>(
    tree: &RecordTree<'source>,
    input: &OriginalCatalogInput<'_, '_>,
    admission: &RecordObservation<'_, 'source>,
    cancel: Option<&CancelToken>,
    read: impl FnOnce(&CatalogFields<'_, 'source, '_>) -> Result<T, CatalogError>,
) -> Result<T, CatalogError> {
    let scope = input.record_scope(admission.record(), tree)?;
    let context = input
        .origins()
        .record(tree.record_index())
        .with_cancel(cancel);
    if !input.collects_evidence() {
        admission.subject().check_input(input)?;
        return read(&CatalogFields::new(scope.tree().root(), "", &context));
    }
    let original = OriginalFlowFields::read(&scope, cancel)?;
    let capture = TemplateFieldCapture::new(&original, input, admission)?;
    read(&CatalogFields::observed(
        tree.root(),
        "",
        &context,
        &capture,
    )?)
}

fn definition<'source>(
    tree: &RecordTree<'source>,
    projection: &CatalogProjection<'_, 'source>,
    fields: &CatalogFields<'_, 'source, '_>,
    notes: &mut Vec<FieldError>,
) -> Result<ResourceGroupDefinition<'source>, CatalogError> {
    fields.check_observed(
        &[
            "displayName",
            "description",
            "defaultThumbnailPath",
            "defaultThumbnailPathSVG",
            "groups",
            "resources",
        ],
        notes,
    )?;
    Ok(ResourceGroupDefinition {
        source: CanonicalRecordHeader::read(tree, projection.origins())?,
        name: projection.name(
            fields.locale("displayName", notes)?,
            tree.record_index(),
            "displayName",
        )?,
        description: projection.description(
            fields.locale("description", notes)?,
            tree.record_index(),
            "description",
        )?,
        default_thumbnail_path: fields.text("defaultThumbnailPath", notes)?,
        default_thumbnail_path_svg: fields.text("defaultThumbnailPathSVG", notes)?,
    })
}
