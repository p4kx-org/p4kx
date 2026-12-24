// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{
    FieldOrigin, RecordTree, SharedFieldOrigin, SourceUse, SourceUseRole, SourceValue,
    SourcedValue, StructValue, Value,
};

use super::{PAINTS, PaintPort, SelectedPort};
use crate::catalog_read::original::{OriginalFlowFields, OriginalValueFact, OriginalValuePart};
use crate::record_fields::{component_occurrence, elements, structure, text};
use crate::{CatalogError, ExportAccountingError};

#[cfg(test)]
#[path = "paint_record_ports_tests.rs"]
mod tests;

pub(crate) const PORT_COMPONENT: &str = "SItemPortContainerComponentParams";
pub(crate) const ATTACHABLE_COMPONENT: &str = "SAttachableComponentParams";

/// Receives the physical ports and original fallback tags used by Paint compatibility.
pub(crate) struct Observer<'read> {
    pub(crate) port:
        &'read mut dyn FnMut(usize, PaintPort, FieldOrigin) -> Result<(), CatalogError>,
    pub(crate) ship_tags:
        &'read mut dyn FnMut(SourcedValue<Vec<String>>) -> Result<(), CatalogError>,
}

/// Returns the normalized words of the selected ship attachment tags.
pub(crate) fn lowered_tags(tree: &RecordTree<'_>) -> Vec<String> {
    let attachment = component_occurrence(tree, ATTACHABLE_COMPONENT).map(|(_, owner)| owner);
    attachment_tags(attachment)
}

fn attachment_tags(attachment: Option<&StructValue<'_>>) -> Vec<String> {
    let mut tags: Vec<_> = text(structure(attachment, "AttachDef"), "Tags")
        .unwrap_or_default()
        .split_whitespace()
        .map(str::to_ascii_lowercase)
        .collect();
    tags.sort_unstable();
    tags.dedup();
    tags
}

pub(crate) fn observe_ship_tags(
    fields: &OriginalFlowFields<'_, '_, '_>,
) -> Result<Option<SourcedValue<Vec<String>>>, CatalogError> {
    let Some((raw, attachment)) = component_occurrence(fields.scope().tree(), ATTACHABLE_COMPONENT)
    else {
        return Ok(None);
    };
    let tags = attachment_tags(Some(attachment));
    if tags.is_empty() {
        return Ok(None);
    }
    let prefix = fields.component_selection(Some(raw))?;
    let mut evidence = Evidence {
        uses: prefix.uses,
        complete: prefix.complete,
    };
    let definition = observe_field(
        fields,
        fields.fact(raw)?,
        "AttachDef",
        Shape::Struct,
        &mut evidence,
    )?
    .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
    observe_field(fields, definition, "Tags", Shape::Label, &mut evidence)?
        .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
    Ok(Some(fields.sources().value(
        SourceValue::Present(tags),
        &evidence.uses,
        evidence.complete,
    )))
}

/// Binds the first matching eligible occurrence of the already-read physical Record.
pub(crate) fn first_match<T>(
    fields: &OriginalFlowFields<'_, '_, '_>,
    mut choose: impl FnMut(&PaintPort) -> Option<T>,
) -> Result<Option<SelectedPort<T>>, CatalogError> {
    let Some((component, definition)) = component_occurrence(fields.scope().tree(), PORT_COMPONENT)
    else {
        return Ok(None);
    };
    for (_, port) in eligible_ports(Some(definition)) {
        if let Some(matched) = choose(&port.value()) {
            let common = port_container_origin(fields, component)?;
            let origin = port_origin(fields, port.raw, port.paint_type_ordinal, &common)?;
            return Ok(Some(SelectedPort { matched, origin }));
        }
    }
    Ok(None)
}

pub(crate) fn values<'read>(
    tree: &'read RecordTree<'_>,
) -> impl Iterator<Item = PaintPort> + 'read {
    let container = component_occurrence(tree, PORT_COMPONENT).map(|(_, owner)| owner);
    eligible_ports(container).map(|(_, port)| port.value())
}

pub(crate) fn takes_paints(port: &StructValue<'_>) -> bool {
    paint_type_ordinal(port).is_some()
}

pub(crate) fn observe(
    fields: &OriginalFlowFields<'_, '_, '_>,
    observer: &mut Observer<'_>,
) -> Result<(), CatalogError> {
    if let Some(tags) = observe_ship_tags(fields)? {
        (observer.ship_tags)(tags)?;
    }
    let Some((component, definition)) = component_occurrence(fields.scope().tree(), PORT_COMPONENT)
    else {
        return Ok(());
    };
    let mut ports = eligible_ports(Some(definition));
    let Some(first) = ports.next() else {
        return Ok(());
    };
    let common = port_container_origin(fields, component)?;
    for (ordinal, port) in std::iter::once(first).chain(ports) {
        let origin = port_origin(fields, port.raw, port.paint_type_ordinal, &common)?;
        (observer.port)(ordinal, port.value(), origin)?;
    }
    Ok(())
}

fn port_container_origin(
    fields: &OriginalFlowFields<'_, '_, '_>,
    component: &Value<'_>,
) -> Result<SharedFieldOrigin, CatalogError> {
    let prefix = fields.component_selection(Some(component))?;
    let mut evidence = Evidence {
        uses: prefix.uses,
        complete: prefix.complete,
    };
    if observe_field(
        fields,
        fields.fact(component)?,
        "Ports",
        Shape::Array,
        &mut evidence,
    )?
    .is_none()
    {
        return Err(ExportAccountingError::ConflictingSourceDatum.into());
    }
    Ok(fields
        .sources()
        .shared_origin(&evidence.uses, evidence.complete))
}

fn port_origin(
    fields: &OriginalFlowFields<'_, '_, '_>,
    raw: &Value<'_>,
    paint_type_ordinal: usize,
    common: &SharedFieldOrigin,
) -> Result<FieldOrigin, CatalogError> {
    let port = fields.fact(raw)?;
    let mut evidence = Evidence::default();
    evidence
        .uses
        .push(port.observe(OriginalValuePart::ConcreteType, SourceUseRole::Selector)?);
    let Some(types) = observe_field(fields, port, "Types", Shape::Array, &mut evidence)? else {
        return Err(ExportAccountingError::ConflictingSourceDatum.into());
    };
    let Value::Array(types) = types.value() else {
        return Err(ExportAccountingError::ConflictingSourceDatum.into());
    };
    let Some(prefix) = types.get(..=paint_type_ordinal) else {
        return Err(ExportAccountingError::ConflictingSourceDatum.into());
    };
    for entry in prefix {
        let kind = fields.fact(entry)?;
        if evidence.observe(kind, Shape::Struct)? {
            observe_field(fields, kind, "Type", Shape::Label, &mut evidence)?;
        }
    }
    for field in ["PortTags", "RequiredPortTags"] {
        observe_field(fields, port, field, Shape::Label, &mut evidence)?;
    }
    Ok(fields
        .sources()
        .origin_with_shared(common, &evidence.uses, evidence.complete)?)
}

fn observe_field<'fields, 'scope, 'read, 'source>(
    fields: &'fields OriginalFlowFields<'scope, 'read, 'source>,
    owner: &OriginalValueFact<'scope, 'read, 'source>,
    name: &str,
    shape: Shape,
    evidence: &mut Evidence,
) -> Result<Option<&'fields OriginalValueFact<'scope, 'read, 'source>>, CatalogError> {
    let Some(fact) = fields.observe_field_declaration(owner, name, &mut |used| {
        evidence.uses.push(used);
        Ok(())
    })?
    else {
        return Ok(None);
    };
    Ok(evidence.observe(fact, shape)?.then_some(fact))
}

struct EligiblePort<'read, 'source> {
    raw: &'read Value<'source>,
    fields: &'read StructValue<'source>,
    paint_type_ordinal: usize,
}

impl EligiblePort<'_, '_> {
    fn value(&self) -> PaintPort {
        PaintPort::new(
            text(Some(self.fields), "PortTags"),
            text(Some(self.fields), "RequiredPortTags"),
        )
    }
}

fn eligible_ports<'read, 'source>(
    container: Option<&'read StructValue<'source>>,
) -> impl Iterator<Item = (usize, EligiblePort<'read, 'source>)> {
    elements(container, "Ports")
        .iter()
        .enumerate()
        .filter_map(|(ordinal, raw)| {
            let Value::Struct(fields) = raw else {
                return None;
            };
            Some((
                ordinal,
                EligiblePort {
                    raw,
                    fields,
                    paint_type_ordinal: paint_type_ordinal(fields)?,
                },
            ))
        })
}

fn paint_type_ordinal(port: &StructValue<'_>) -> Option<usize> {
    elements(Some(port), "Types")
        .iter()
        .position(|kind| match kind {
            Value::Struct(kind) => {
                text(Some(kind), "Type").is_some_and(|name| name.eq_ignore_ascii_case(PAINTS))
            }
            _ => false,
        })
}

#[derive(Clone, Copy)]
pub(crate) enum Shape {
    Path,
    Label,
    Array,
    Struct,
}

impl Shape {
    pub(crate) const fn accepts(self, value: &Value<'_>) -> bool {
        matches!(value, Value::Null)
            || matches!(
                (self, value),
                (
                    Self::Path,
                    Value::String(_) | Value::Locale(_) | Value::Enum(_)
                ) | (Self::Label, Value::String(_) | Value::Enum(_))
                    | (Self::Array, Value::Array(_))
                    | (Self::Struct, Value::Struct(_))
            )
    }
}

pub(crate) struct Evidence {
    pub(crate) uses: Vec<SourceUse>,
    pub(crate) complete: bool,
}

impl Default for Evidence {
    fn default() -> Self {
        Self {
            uses: Vec::new(),
            complete: true,
        }
    }
}

impl Evidence {
    pub(crate) fn observe(
        &mut self,
        fact: &OriginalValueFact<'_, '_, '_>,
        shape: Shape,
    ) -> Result<bool, CatalogError> {
        let admissible = shape.accepts(fact.value());
        let role = if admissible {
            SourceUseRole::Selector
        } else {
            SourceUseRole::Attempted
        };
        if !admissible || fact.collects_evidence() {
            self.uses
                .push(fact.observe(OriginalValuePart::Value, role)?);
        }
        self.complete &= admissible;
        Ok(admissible && !matches!(fact.value(), Value::Null))
    }
}
