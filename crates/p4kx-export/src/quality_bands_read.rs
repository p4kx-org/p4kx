// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{EvidenceMode, SourceValue, StructValue, Value};

use crate::CatalogError;
use crate::catalog_read::{CatalogFields, CatalogRecordContext};
use crate::quality_source::{QualityBandSource, QualityQuantizationSource};
use crate::resource_value_read::{self, NumericPresence};
use crate::source_fields::{FieldCapture, FieldError};

/// Reads every band in its authored position, including null or unsupported members.
pub(crate) fn read<'f>(
    source: &StructValue<'f>,
    path: &str,
    context: &CatalogRecordContext<'_>,
    notes: &mut Vec<FieldError>,
    capture: Option<&dyn FieldCapture<'f>>,
) -> Result<QualityQuantizationSource<'f>, CatalogError> {
    let fields = resource_value_read::fields(source, path, context, capture)?;
    fields.check_observed(&["bands"], notes)?;
    let checked = context.sources().evidence_mode() == EvidenceMode::Checked;
    let bands = fields.array("bands", notes)?.try_map(|values| {
        values
            .iter()
            .enumerate()
            .map(|(index, value)| {
                let name = format!("bands[{index}]");
                if checked && matches!(value, Value::Null) {
                    notes.push(fields.invalid(
                        &name,
                        value,
                        "a non-null CraftingQualityQuantizationBand Class value",
                    )?);
                }
                fields
                    .structure_element(&name, value, notes)?
                    .try_map(|entry| band(entry, &fields.location(&name), context, notes, capture))
            })
            .collect::<Result<_, CatalogError>>()
    })?;
    Ok(QualityQuantizationSource { bands })
}

fn band<'f>(
    source: &StructValue<'f>,
    path: &str,
    context: &CatalogRecordContext<'_>,
    notes: &mut Vec<FieldError>,
    capture: Option<&dyn FieldCapture<'f>>,
) -> Result<QualityBandSource<'f>, CatalogError> {
    let fields = resource_value_read::fields(source, path, context, capture)?;
    if source.type_name() != "CraftingQualityQuantizationBand" {
        fields.note_unsupported(notes)?;
        let unsupported =
            |name| context.selector_with(|| fields.location(name), SourceValue::Unsupported);
        return Ok(QualityBandSource {
            source_type: fields.source_type()?,
            start: unsupported("start")?,
            end: unsupported("end")?,
            mapped_value: unsupported("mappedValue")?,
        });
    }
    fields.check_observed(&["start", "end", "mappedValue"], notes)?;
    if context.sources().evidence_mode() == EvidenceMode::Checked {
        validate_interval(&fields, notes)?;
    }
    Ok(QualityBandSource {
        source_type: fields.source_type()?,
        start: resource_value_read::int32_number(
            &fields,
            "start",
            NumericPresence::Required,
            notes,
        )?,
        end: resource_value_read::int32_number(&fields, "end", NumericPresence::Required, notes)?,
        mapped_value: resource_value_read::int32_number(
            &fields,
            "mappedValue",
            NumericPresence::Required,
            notes,
        )?,
    })
}

fn validate_interval(
    fields: &CatalogFields<'_, '_, '_>,
    notes: &mut Vec<FieldError>,
) -> Result<(), CatalogError> {
    if let (Some(Value::Int32(start)), Some(end @ Value::Int32(end_value))) =
        (fields.source().field("start"), fields.source().field("end"))
        && end_value < start
    {
        notes.push(fields.invalid("end", end, "an inclusive band end at least its start")?);
    }
    Ok(())
}
