// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use p4kx_extraction::{
    CancelToken, FieldOrigin, Record, RecordTree, SourceUse, SourceUseRef, SourceUseRole,
    SourceValue, SourcedValue, StructValue, Value,
};

use super::cargo_container::{ContainerInput, MeasuredCapacity, OperandRole};
use super::cargo_geometry_origin::{GeometryOperands, GeometryOrigin};
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_read::original::{OriginalFlowFields, OriginalValuePart};
use crate::catalog_v3::inventory_container_definition;
use crate::record_header_field::RecordHeaderField;
use crate::{CatalogError, ExportAccountingError};

pub(super) fn read<'source>(
    input: &OriginalCatalogInput<'_, 'source>,
    record: &Record<'source>,
    tree: &RecordTree<'source>,
    cancel: Option<&CancelToken>,
    standalone: bool,
) -> Result<(MeasuredCapacity<'source>, CapacitySource), CatalogError> {
    let context = input.record_context(record)?;
    let scope = input.record_scope(record, tree)?;
    let fields = OriginalFlowFields::read(&scope, cancel)?;
    let mut evidence =
        vec![context.observe_header(RecordHeaderField::RecordIndex, SourceUseRole::Selector)?];
    let mut complete = true;
    let mut error = None;
    let mut geometry = standalone.then(GeometryOperands::default);
    let capacity = ContainerInput::select(tree.root(), &mut |parent, name, value, operand| {
        if error.is_some() {
            return;
        }
        if matches!(value, Some(Value::Error(_))) {
            complete = false;
        }
        let start = evidence.len();
        match observe(&fields, parent, name, value, operand, &mut evidence) {
            Ok(()) => {
                if let Some(geometry) = &mut geometry {
                    geometry.record(operand, start..evidence.len());
                }
            }
            Err(failure) => error = Some(failure),
        }
    })
    .measure();
    if let Some(error) = error {
        return Err(error);
    }
    let source = CapacitySource {
        storage: Some(storage_selection(input, record, tree, &fields)?),
        record_index: context.header_selector(
            RecordHeaderField::RecordIndex,
            SourceValue::Present(record.index()),
        )?,
        origin: fields.sources().origin(&evidence, complete),
        standalone: geometry
            .map(|operands| operands.finish(input, record, &capacity, &evidence))
            .transpose()?
            .map(|origin| Arc::new(CapacityEvidence::Geometry(origin))),
    };
    Ok((capacity, source))
}

#[derive(Debug)]
pub(super) struct CapacitySource {
    pub(super) storage: Option<StorageSelection>,
    pub(super) record_index: SourcedValue<u32>,
    pub(super) origin: FieldOrigin,
    pub(super) standalone: Option<Arc<CapacityEvidence>>,
}

impl CapacitySource {
    pub(super) fn storage_policy<'a>(
        &'a self,
        operands: &mut Vec<&'a FieldOrigin>,
    ) -> Option<&'a SourcedValue<bool>> {
        operands.push(self.record_index.origin());
        let selection = self.storage.as_ref()?;
        operands.push(&selection.identity);
        selection.ordinary.as_ref()
    }
}

#[derive(Debug)]
pub(super) struct StorageSelection {
    pub(super) identity: FieldOrigin,
    pub(super) ordinary: Option<SourcedValue<bool>>,
}

fn storage_selection<'source>(
    input: &OriginalCatalogInput<'_, 'source>,
    record: &Record<'source>,
    tree: &RecordTree<'source>,
    fields: &OriginalFlowFields<'_, '_, 'source>,
) -> Result<StorageSelection, CatalogError> {
    let context = input.record_context(record)?;
    let mut selectors = vec![
        context.observe_header(RecordHeaderField::SourceType, SourceUseRole::Selector)?,
        context.observe_header(RecordHeaderField::Guid, SourceUseRole::Selector)?,
    ];
    let ordinary = ordinary_policy(input, record, tree, fields, |other| {
        selectors.push(
            input
                .record_context(&other)?
                .observe_header(RecordHeaderField::Guid, SourceUseRole::Selector)?,
        );
        Ok(())
    })?;
    Ok(StorageSelection {
        identity: fields.sources().origin(&selectors, true),
        ordinary,
    })
}

pub(super) fn ordinary_policy<'source>(
    input: &OriginalCatalogInput<'_, 'source>,
    record: &Record<'source>,
    tree: &RecordTree<'source>,
    fields: &OriginalFlowFields<'_, '_, 'source>,
    duplicate: impl FnOnce(Record<'_>) -> Result<(), CatalogError>,
) -> Result<Option<SourcedValue<bool>>, CatalogError> {
    if let Some(other) = input.forge().records_by_guid(record.guid()).nth(1) {
        duplicate(other)?;
        return Ok(None);
    }
    if tree.type_name() != inventory_container_definition::SOURCE_TYPE {
        return Ok(None);
    }
    inventory_container_definition::storage_policy(input, record, fields).map(Some)
}

#[derive(Debug)]
pub(super) enum CapacityEvidence {
    Geometry(GeometryOrigin),
    ReadAttempt(SourceUseRef),
}

fn observe(
    fields: &OriginalFlowFields<'_, '_, '_>,
    parent: &StructValue<'_>,
    name: &'static str,
    value: Option<&Value<'_>>,
    operand: OperandRole,
    evidence: &mut Vec<SourceUse>,
) -> Result<(), CatalogError> {
    let owner = if std::ptr::addr_eq(parent, fields.root()) {
        None
    } else {
        Some(
            fields
                .facts()
                .iter()
                .find(|fact| {
                    matches!(fact.value(), Value::Struct(source)
                if std::ptr::addr_eq(source, parent))
                })
                .ok_or(ExportAccountingError::ConflictingSourceDatum)?,
        )
    };
    match (value, fields.field(owner, name)?) {
        (Some(value), Some((_, fact))) if std::ptr::addr_eq(value, fact.value()) => {
            let (part, role) = match (operand, value) {
                (_, Value::Error(_)) => (OriginalValuePart::Value, SourceUseRole::Attempted),
                (OperandRole::InventoryKind | OperandRole::Kind, Value::Struct(_)) => {
                    (OriginalValuePart::ConcreteType, SourceUseRole::Selector)
                }
                (OperandRole::Amount | OperandRole::Dimension(_), _) => {
                    (OriginalValuePart::Value, SourceUseRole::Conversion)
                }
                _ => (OriginalValuePart::Value, SourceUseRole::Selector),
            };
            evidence.push(fact.observe(OriginalValuePart::FieldName, SourceUseRole::Selector)?);
            evidence.push(fact.observe(part, role)?);
        }
        (None, None) => evidence.push(fields.survey(owner)?),
        _ => return Err(ExportAccountingError::ConflictingSourceDatum.into()),
    }
    Ok(())
}
