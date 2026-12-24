// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::StructValue;

use crate::CatalogError;
use crate::catalog_read::CatalogRecordContext;
use crate::resource_density_source::{
    ResourceDensity, ResourceDensityPayload, ResourceDensitySource, ResourceDensityUnit,
    ResourceDensityUnitPayload, ResourceDensityValue, ResourceMolarMass,
};
use crate::resource_value_read;
use crate::source_fields::{FieldCapture, FieldError};

/// Projects the owned density shape without changing its unit or IEEE values.
pub(crate) fn read<'f>(
    source: &StructValue<'f>,
    path: &str,
    context: &CatalogRecordContext<'_>,
    notes: &mut Vec<FieldError>,
    capture: Option<&dyn FieldCapture<'f>>,
) -> Result<ResourceDensitySource<'f>, CatalogError> {
    let fields = resource_value_read::fields(source, path, context, capture)?;
    let payload = match source.type_name() {
        "ResourceTypeDensityType" => {
            fields.check_observed(&[], notes)?;
            Some(ResourceDensityPayload::EmptyBase)
        }
        "ResourceTypeDensity" => {
            fields.check_observed(&["densityUnit"], notes)?;
            let density_unit = fields.structure("densityUnit", notes)?.try_map(|unit| {
                read_unit(
                    unit,
                    &format!("{path}.densityUnit"),
                    context,
                    notes,
                    capture,
                )
            })?;
            Some(ResourceDensityPayload::Density(ResourceDensity {
                density_unit,
            }))
        }
        "ResourceTypeMolarMass" => {
            fields.check_observed(&["molarMass"], notes)?;
            Some(ResourceDensityPayload::MolarMass(ResourceMolarMass {
                molar_mass: resource_value_read::single(&fields, "molarMass", notes)?,
            }))
        }
        _ => None,
    };
    Ok(ResourceDensitySource {
        source_type: fields.source_type()?,
        payload: resource_value_read::payload(&fields, payload, notes)?,
    })
}

fn read_unit<'f>(
    source: &StructValue<'f>,
    path: &str,
    context: &CatalogRecordContext<'_>,
    notes: &mut Vec<FieldError>,
    capture: Option<&dyn FieldCapture<'f>>,
) -> Result<ResourceDensityUnit<'f>, CatalogError> {
    let fields = resource_value_read::fields(source, path, context, capture)?;
    let payload = match source.type_name() {
        "BaseDensityUnit" => {
            fields.check_observed(&[], notes)?;
            Some(ResourceDensityUnitPayload::EmptyBase)
        }
        "GramsPerCubicCentimeter" => {
            fields.check_observed(&["gramsPerCubicCentimeter"], notes)?;
            Some(ResourceDensityUnitPayload::GramsPerCubicCentimeter(
                ResourceDensityValue {
                    value: resource_value_read::single(&fields, "gramsPerCubicCentimeter", notes)?,
                },
            ))
        }
        "KilogramsPerCubicMeter" => {
            fields.check_observed(&["kilogramsPerCubicMeter"], notes)?;
            Some(ResourceDensityUnitPayload::KilogramsPerCubicMeter(
                ResourceDensityValue {
                    value: resource_value_read::single(&fields, "kilogramsPerCubicMeter", notes)?,
                },
            ))
        }
        _ => None,
    };
    Ok(ResourceDensityUnit {
        source_type: fields.source_type()?,
        payload: resource_value_read::payload(&fields, payload, notes)?,
    })
}
