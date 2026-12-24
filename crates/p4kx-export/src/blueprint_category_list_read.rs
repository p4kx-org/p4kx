// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::borrow::Cow;

use p4kx_extraction::{CancelToken, DataForge, RecordTree, Value};

use crate::CatalogError;
use crate::build::original_input::OriginalCatalogInput;
use crate::canonical_record_header::CanonicalRecordHeader;
use crate::catalog_read::CatalogFields;
use crate::catalog_read::original::OriginalFlowFields;
use crate::catalog_table::CatalogTable;
use crate::catalog_v3::blueprint_category_list::{
    BlueprintCategoryList, PreparedBlueprintCategoryList,
};
use crate::guid_text::CatalogGuid;
use crate::record_observation::RecordObservation;
use crate::source_fields::FieldError;
use crate::template_field_capture::TemplateFieldCapture;

/// A readable physical list and the exact field coverage diagnoses.
pub(crate) struct BlueprintCategoryListRead<'source> {
    pub(crate) value: PreparedBlueprintCategoryList<'source>,
    pub(crate) notes: Vec<FieldError>,
}

/// Reads one database without changing its authored member order or source states.
pub(crate) fn read<'source>(
    tree: &RecordTree<'source>,
    input: &OriginalCatalogInput<'_, 'source>,
    admission: &RecordObservation<'_, 'source>,
    cancel: Option<&CancelToken>,
) -> Result<BlueprintCategoryListRead<'source>, CatalogError> {
    let scope = input.record_scope(admission.record(), tree)?;
    let original = OriginalFlowFields::read(&scope, cancel)?;
    let capture = TemplateFieldCapture::new(&original, input, admission)?;
    let mut notes = Vec::new();
    let context = input
        .origins()
        .record(tree.record_index())
        .with_cancel(cancel);
    let fields = CatalogFields::for_projection(tree.root(), "", &context, &capture)?;
    fields.check_observed(&["categories"], &mut notes)?;
    let categories = fields.array("categories", &mut notes)?.try_map(|values| {
        values
            .iter()
            .enumerate()
            .map(|(ordinal, value)| {
                if cancel.is_some_and(CancelToken::is_cancelled) {
                    return Err(CatalogError::Cancelled);
                }
                let field = if input.collects_evidence() || matches!(value, Value::Error(_)) {
                    Cow::Owned(format!("categories[{ordinal}]"))
                } else {
                    Cow::Borrowed("categories")
                };
                fields.reference_value(&field, Some(value), &mut notes)
            })
            .collect::<Result<Vec<_>, CatalogError>>()
    })?;
    Ok(BlueprintCategoryListRead {
        value: PreparedBlueprintCategoryList {
            guid: CatalogGuid(tree.guid()),
            declaration: BlueprintCategoryList {
                source: CanonicalRecordHeader::read(tree, input.origins())?,
                categories,
            },
        },
        notes,
    })
}

/// Materializes the declared database family independently of selected row count.
pub(crate) fn table<'source>(
    forge: &DataForge<'_>,
    rows: Vec<PreparedBlueprintCategoryList<'source>>,
) -> CatalogTable<BlueprintCategoryList<'source>> {
    CatalogTable::new(
        forge,
        &["BlueprintCategoryDatabaseRecord"],
        rows.into_iter().map(|row| row.declaration).collect(),
    )
}
