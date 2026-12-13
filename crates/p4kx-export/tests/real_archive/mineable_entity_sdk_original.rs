// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{
    CatalogRecordReference, MineableBaseSignature, MineableParameters, MineableSignature,
};
use p4kx_extraction::{SourcedValue, StructValue, Value as Original};
use serde_json::Value;

use super::{TestResult, sample};
use crate::real_archive_item_durability::Trace;

pub(super) fn check_mining<'source>(
    components: &[Original<'source>],
    rows: &[MineableParameters<'_>],
    full: &[Value],
    trace: &Trace<'_, 'source>,
) -> TestResult<usize> {
    let mut links = 0;
    for (index, ((ordinal, raw, original), output)) in
        sample::components(components, sample::MINING)
            .zip(rows)
            .enumerate()
    {
        let full = full.get(index).ok_or("the Full Mineable component")?;
        check_component(
            ordinal,
            raw,
            &output.source_position,
            &output.source_type,
            full,
            trace,
        )?;
        check_link(original, "composition", &output.composition, full, trace)?;
        check_link(original, "globalParams", &output.global_params, full, trace)?;
        links += 2;
    }
    Ok(links)
}

pub(super) fn check_component<'source>(
    ordinal: usize,
    raw: &Original<'source>,
    position: &SourcedValue<u32>,
    declaration: &SourcedValue<&str>,
    full: &Value,
    trace: &Trace<'_, 'source>,
) -> TestResult {
    let Original::Struct(original) = raw else {
        return Err("a retained original component struct".into());
    };
    assert!(
        position.value() == Some(&u32::try_from(ordinal)?)
            && declaration.value() == Some(&original.type_name()),
        "the component retains its exact physical position and declaration"
    );
    trace.check(field(full, "/sourcePosition")?, raw, "conversion")?;
    trace.part(field(full, "/sourceType")?, raw, "$type", "selector")
}

fn check_link<'source>(
    original: &StructValue<'source>,
    name: &str,
    cell: &SourcedValue<CatalogRecordReference>,
    full: &Value,
    trace: &Trace<'_, 'source>,
) -> TestResult {
    let Some(raw @ Original::Reference(original)) = original.field(name) else {
        return Err("the selected original field is a resolved Reference".into());
    };
    let reference = cell.value().ok_or("the selected SDK link")?;
    assert!(
        reference.guid().value() == Some(&original.guid())
            && reference.target_record_index().value() == Some(&original.record_index())
            && reference
                .target_type()
                .value()
                .is_some_and(|name| name == original.type_name()),
        "the SDK link retains the original GUID and physical target index and type"
    );
    let full = full.get(name).ok_or("the Full physical Record link")?;
    trace.check(full, raw, "selector")?;
    trace.check(field(full, "/value/guid")?, raw, "payload")?;
    trace.header_for(
        field(full, "/value/targetRecordIndex")?,
        original.record_index(),
        "recordIndex",
        "selector",
    )
}

pub(super) fn radar_base<'output, 'sdk, 'original, 'source>(
    original: &'original StructValue<'source>,
    output: &'output MineableSignature<'sdk>,
    full: &Value,
    trace: &Trace<'_, 'source>,
) -> TestResult<(
    &'output MineableBaseSignature<'sdk>,
    &'original Original<'source>,
)> {
    let Some(Original::Struct(properties)) = original.field("radarProperties") else {
        return Err("original radar properties".into());
    };
    let Some(Original::Struct(base)) = properties.field("baseSignatureParams") else {
        return Err("original radar base signature".into());
    };
    let projected = output
        .properties
        .value()
        .ok_or("the SDK radar properties")?;
    check_link(
        properties,
        "contactType",
        &projected.contact_type,
        field(full, "/properties/value")?,
        trace,
    )?;
    let signatures = base.field("signatures").ok_or("original signature array")?;
    let output = projected
        .base_signature_params
        .value()
        .ok_or("the SDK base signature")?;
    Ok((output, signatures))
}

pub(super) fn field<'value>(value: &'value Value, path: &str) -> TestResult<&'value Value> {
    value
        .pointer(path)
        .ok_or_else(|| format!("missing Full field at {path}").into())
}
