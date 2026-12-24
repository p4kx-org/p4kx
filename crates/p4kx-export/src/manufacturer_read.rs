// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{
    CancelToken, DataForge, EvidenceMode, Guid, RecordTree, SourcedValue, StructValue,
};

use super::display;
use super::manufacturer_definition::{
    Manufacturer, ManufacturerDefinition, ManufacturerLocalization,
};
use crate::CatalogError;
use crate::build::original_input::OriginalCatalogInput;
use crate::canonical_record_header::CanonicalRecordHeader;
use crate::catalog_projection::CatalogProjection;
use crate::catalog_read::original::{ExampleBodyReceipt, OriginalFlowFields};
use crate::catalog_read::{CatalogFields, CatalogRecordContext};
use crate::catalog_table::CatalogTable;
use crate::catalog_text_contract::PublicNameRef;
use crate::guid_text::CatalogGuid;
use crate::record_observation::RecordObservation;
use crate::source_fields::{FieldCapture, FieldError};
use crate::template_field_capture::TemplateFieldCapture;

pub(crate) struct ManufacturerRead<T> {
    pub(crate) value: T,
    pub(crate) notes: Vec<FieldError>,
}

/// Prepares exact Manufacturer fields from one canonical Record tree without following targets.
pub(crate) fn read<'source>(
    tree: &RecordTree<'source>,
    projection: &CatalogProjection<'_, 'source>,
    admission: &RecordObservation<'_, 'source>,
    cancel: Option<&CancelToken>,
) -> Result<ManufacturerRead<Manufacturer<'source>>, CatalogError> {
    read_with(
        tree,
        projection,
        admission,
        cancel,
        |fields, context, capture, notes| {
            definition(tree, projection, fields, context, capture, notes)
        },
    )
}

pub(crate) fn read_name<'source>(
    tree: &RecordTree<'source>,
    projection: &CatalogProjection<'_, 'source>,
    admission: &RecordObservation<'_, 'source>,
    cancel: Option<&CancelToken>,
) -> Result<ManufacturerRead<Option<PublicNameRef>>, CatalogError> {
    read_with(
        tree,
        projection,
        admission,
        cancel,
        |fields, context, capture, notes| {
            let Some(source) = fields.structure("Localization", notes)?.into_value() else {
                return Ok(None);
            };
            let fields = CatalogFields::for_projection(source, "Localization", context, capture)?;
            Ok(name(&fields, tree.record_index(), projection, notes)?.into_value())
        },
    )
}

fn read_with<'source, T>(
    tree: &RecordTree<'source>,
    projection: &CatalogProjection<'_, 'source>,
    admission: &RecordObservation<'_, 'source>,
    cancel: Option<&CancelToken>,
    decode: impl FnOnce(
        &CatalogFields<'_, 'source, '_>,
        &CatalogRecordContext<'_>,
        &dyn FieldCapture<'source>,
        &mut Vec<FieldError>,
    ) -> Result<T, CatalogError>,
) -> Result<ManufacturerRead<T>, CatalogError> {
    let input = projection.original();
    let scope = input.record_scope(admission.record(), tree)?;
    let original = OriginalFlowFields::read(&scope, cancel)?;
    let capture = TemplateFieldCapture::new(&original, input, admission)?;
    let mut notes = Vec::new();
    if input.origins().uses.evidence_mode() == EvidenceMode::Checked {
        check_guid(tree, input, admission, &mut notes)?;
    }
    let context = projection
        .origins()
        .record(tree.record_index())
        .with_cancel(cancel);
    let fields = CatalogFields::for_projection(tree.root(), "", &context, &capture)?;
    let value = decode(&fields, &context, &capture, &mut notes)?;
    Ok(ManufacturerRead { value, notes })
}

fn definition<'source>(
    tree: &RecordTree<'source>,
    projection: &CatalogProjection<'_, 'source>,
    fields: &CatalogFields<'_, 'source, '_>,
    context: &CatalogRecordContext<'_>,
    capture: &dyn FieldCapture<'source>,
    notes: &mut Vec<FieldError>,
) -> Result<Manufacturer<'source>, CatalogError> {
    fields.check_observed(
        &[
            "Code",
            "Localization",
            "AudioManufacturerTag",
            "BuildingBlocksStyle",
            "DashboardCanvasConfig",
            "LightAmplification",
            "Logo",
            "LogoFullColor",
            "LogoSimplifiedWhite",
        ],
        notes,
    )?;
    let localization = fields.structure("Localization", notes)?.try_map(|source| {
        localization(
            source,
            tree.record_index(),
            projection,
            context,
            capture,
            notes,
        )
    })?;
    let definition = ManufacturerDefinition {
        source: CanonicalRecordHeader::read(tree, projection.origins())?,
        code: fields.text("Code", notes)?,
        localization,
        audio_manufacturer_tag: fields.reference("AudioManufacturerTag", notes)?,
        building_blocks_style: fields.reference("BuildingBlocksStyle", notes)?,
        dashboard_canvas_config: fields.reference("DashboardCanvasConfig", notes)?,
        light_amplification: fields.reference("LightAmplification", notes)?,
        logo: fields.text("Logo", notes)?,
        logo_full_color: fields.text("LogoFullColor", notes)?,
        logo_simplified_white: fields.text("LogoSimplifiedWhite", notes)?,
    };
    Ok(Manufacturer {
        guid: CatalogGuid(tree.guid()),
        record_path: tree.record_path(),
        definition,
    })
}

fn name<'source>(
    fields: &CatalogFields<'_, 'source, '_>,
    index: u32,
    projection: &CatalogProjection<'_, 'source>,
    notes: &mut Vec<FieldError>,
) -> Result<SourcedValue<PublicNameRef>, CatalogError> {
    projection.name(fields.locale("Name", notes)?, index, "Localization.Name")
}

fn check_guid(
    tree: &RecordTree<'_>,
    input: &OriginalCatalogInput<'_, '_>,
    admission: &RecordObservation<'_, '_>,
    notes: &mut Vec<FieldError>,
) -> Result<(), CatalogError> {
    if tree.guid() == Guid::default() {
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
    Ok(())
}

fn localization<'source>(
    source: &StructValue<'source>,
    record_index: u32,
    projection: &CatalogProjection<'_, 'source>,
    context: &CatalogRecordContext<'_>,
    capture: &dyn FieldCapture<'source>,
    notes: &mut Vec<FieldError>,
) -> Result<ManufacturerLocalization<'source>, CatalogError> {
    let fields = CatalogFields::for_projection(source, "Localization", context, capture)?;
    fields.check_observed(
        &["Name", "Description", "ShortName", "displayFeatures"],
        notes,
    )?;
    let display_features = fields
        .structure("displayFeatures", notes)?
        .try_map(|source| {
            display::read(source, record_index, projection, context, capture, notes)
        })?;
    Ok(ManufacturerLocalization {
        source_type: fields.source_type()?,
        name: name(&fields, record_index, projection, notes)?,
        description: projection.description(
            fields.locale("Description", notes)?,
            record_index,
            "Localization.Description",
        )?,
        short_name: projection.name(
            fields.locale("ShortName", notes)?,
            record_index,
            "Localization.ShortName",
        )?,
        display_features,
    })
}

/// Materializes the selected definitions with their independently measured family availability.
pub(crate) fn table<'source>(
    forge: &DataForge<'_>,
    rows: Vec<Manufacturer<'source>>,
) -> CatalogTable<ManufacturerDefinition<'source>> {
    selected_table(forge, rows.into_iter().map(|row| row.definition).collect())
}

pub(crate) fn selected_table<Row>(forge: &DataForge<'_>, rows: Vec<Row>) -> CatalogTable<Row> {
    CatalogTable::new(forge, &["SCItemManufacturer"], rows)
}
