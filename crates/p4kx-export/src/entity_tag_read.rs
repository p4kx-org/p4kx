// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{CancelToken, RecordTree};

use super::contract::EntityTags;
use super::{fields, header};
use crate::CatalogError;
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_read::CatalogFields;
use crate::catalog_read::original::OriginalFlowFields;
use crate::catalog_record_reference::CatalogRecordReference;
use crate::record_observation::RecordObservation;
use crate::source_fields::FieldError;
use crate::template_field_capture::TemplateFieldCapture;
use p4kx_extraction::SourcedValue;

pub(crate) fn references(
    fields: &CatalogFields<'_, '_, '_>,
    notes: &mut Vec<FieldError>,
    cancel: Option<&CancelToken>,
) -> Result<SourcedValue<Vec<SourcedValue<CatalogRecordReference>>>, CatalogError> {
    fields::references(fields, "tags", notes, cancel)
}

pub(crate) fn read<'source>(
    tree: &RecordTree<'source>,
    input: &OriginalCatalogInput<'_, 'source>,
    admission: &RecordObservation<'_, 'source>,
    cancel: Option<&CancelToken>,
) -> Result<(EntityTags<'source>, Vec<FieldError>), CatalogError> {
    let context = input.origins().record(tree.record_index());
    let scope = input.record_scope(admission.record(), tree)?;
    let original;
    let capture;
    let fields = if input.collects_field_diagnostics() {
        original = OriginalFlowFields::read(&scope, cancel)?;
        capture = TemplateFieldCapture::new(&original, input, admission)?;
        CatalogFields::observed(tree.root(), "", &context, &capture)?
    } else {
        CatalogFields::new(tree.root(), "", &context)
    };
    let mut notes = Vec::new();
    let tags = references(&fields, &mut notes, cancel)?;
    Ok((
        EntityTags {
            source: header::read(tree, input.origins())?,
            tags,
        },
        notes,
    ))
}
