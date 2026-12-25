// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashMap;
use std::sync::Arc;

use p4kx_assembly::{PortDefinition, PortDefinitionPosition};
use p4kx_extraction::{
    SharedFieldOrigin, SourceScope, SourceUse, SourceUseRole, SourceUses, SourceValue,
    SourcedValue, StructValue, Value,
};

use super::Capture;
use super::port_type_attributes::RecordPortTypes;
use crate::catalog_read::original::{
    AuthoredEntryPath, OriginalFlowFields, OriginalValueEdge, OriginalValueFact, OriginalValuePart,
};
use crate::contract_loadout::PortType;
use crate::{CatalogError, ExportAccountingError, Kind};

#[path = "port_raw_flags.rs"]
mod raw;
#[path = "port_vehicle_attributes.rs"]
mod vehicle;

struct DefinitionFacts {
    selectors: Vec<SourceUse>,
    min: FieldFact<u32>,
    max: FieldFact<u32>,
    flags: FieldFact<Vec<String>>,
    port_tags: FieldFact<Vec<String>>,
    required_tags: FieldFact<Vec<String>>,
    display_name_key: FieldFact<String>,
    types: RecordPortTypes,
}

pub(super) struct FieldFact<T> {
    pub(super) value: SourceValue<T>,
    pub(super) inputs: Vec<SourceUse>,
    pub(super) complete: bool,
}

#[derive(Default)]
pub(super) struct RecordPortAttributes {
    definitions: HashMap<PortDefinitionPosition, Arc<DefinitionFacts>>,
}

pub(crate) struct PortAttributes {
    pub(crate) min_size: SourcedValue<u32>,
    pub(crate) max_size: SourcedValue<u32>,
    pub(crate) flags: SourcedValue<Vec<String>>,
    pub(crate) raw_flags: Option<SourcedValue<String>>,
    pub(crate) port_tags: SourcedValue<Vec<String>>,
    pub(crate) required_tags: SourcedValue<Vec<String>>,
    pub(crate) display_name_key: SourcedValue<String>,
    pub(crate) types: SourcedValue<Vec<PortType>>,
    pub(crate) visibility: Option<SourcedValue<&'static str>>,
}

impl Capture<'_> {
    pub(crate) fn unobserved_port_flags<T>(&self) -> SourcedValue<T> {
        self.name_sources.value(SourceValue::Absent, &[], false)
    }

    pub(crate) fn observes_raw_flags(&self) -> bool {
        self.raw_mount_flags == super::MountFlagCapture::OriginalAndNormalized
    }

    pub(super) fn record_port_attributes(
        &self,
        fields: &OriginalFlowFields<'_, '_, '_>,
        definition: &PortDefinition,
        original: &StructValue<'_>,
    ) -> Result<(), CatalogError> {
        if self.kind != Kind::Loadouts {
            return Ok(());
        }
        let position = definition.position();
        let (component, port) = definition_site(fields, position, original)?;
        let attributes = DefinitionFacts {
            selectors: selection(fields, component, port)?,
            min: record_field(fields, port, "MinSize", |_| definition.min_size())?,
            max: record_field(fields, port, "MaxSize", |_| definition.max_size())?,
            flags: record_field(fields, port, "Flags", |raw| text(raw).map(flag_words))?,
            port_tags: record_field(fields, port, "PortTags", |raw| text(raw).map(tag_words))?,
            required_tags: record_field(fields, port, "RequiredPortTags", |raw| {
                text(raw).map(tag_words)
            })?,
            display_name_key: read_record_field(
                fields,
                port,
                "DisplayName",
                SourceUseRole::Payload,
                |raw| text(raw).map(str::to_owned),
            )?,
            types: RecordPortTypes::read(fields, port)?,
        };
        let mut state = self.lock()?;
        if state
            .port_attributes
            .definitions
            .insert(position, Arc::new(attributes))
            .is_some()
        {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        drop(state);
        Ok(())
    }

    pub(crate) fn definition_attributes(
        &self,
        definition: &PortDefinition,
        name: Option<&AuthoredEntryPath>,
        raw_flags: bool,
    ) -> Result<PortAttributes, CatalogError> {
        let Some(input) = self.input else {
            let unsourced = |value: Option<u32>| {
                self.name_sources.value(
                    value.map_or(SourceValue::Absent, SourceValue::Present),
                    &[],
                    false,
                )
            };
            let words = |value| {
                self.name_sources
                    .value(SourceValue::Present(value), &[], false)
            };
            return Ok(PortAttributes {
                min_size: unsourced(definition.min_size()),
                max_size: unsourced(definition.max_size()),
                flags: words(flag_words(definition.flags())),
                raw_flags: raw_flags.then(|| {
                    self.name_sources.value(
                        SourceValue::Present(definition.flags().to_owned()),
                        &[],
                        false,
                    )
                }),
                port_tags: words(tag_words(definition.port_tags())),
                required_tags: words(tag_words(definition.required_tags())),
                display_name_key: self.name_sources.value(
                    SourceValue::Present(definition.display_name().to_owned()),
                    &[],
                    false,
                ),
                types: RecordPortTypes::unbound(definition, &self.name_sources),
                visibility: None,
            });
        };
        let facts = {
            let state = self.lock()?;
            Arc::clone(
                state
                    .port_attributes
                    .definitions
                    .get(&definition.position())
                    .ok_or(ExportAccountingError::UnobservedFailure)?,
            )
        };
        let (selectors, complete) = name.map_or_else(
            || Ok((Vec::new(), false)),
            AuthoredEntryPath::selector_inputs,
        )?;
        facts.bind(
            &self.name_sources,
            selectors,
            complete,
            raw_flags.then_some((definition, &input.origins().dataforge)),
        )
    }
}

impl DefinitionFacts {
    fn bind(
        &self,
        sources: &SourceUses,
        mut selectors: Vec<SourceUse>,
        complete: bool,
        raw: Option<(&PortDefinition, &SourceScope)>,
    ) -> Result<PortAttributes, CatalogError> {
        selectors.extend_from_slice(&self.selectors);
        let shared = sources.shared_origin(&selectors, complete);
        Ok(PortAttributes {
            min_size: self.min.bind(sources, &shared)?,
            max_size: self.max.bind(sources, &shared)?,
            flags: self.flags.bind(sources, &shared)?,
            raw_flags: raw
                .map(|(definition, scope)| self.bind_raw_flags(definition, scope, sources, &shared))
                .transpose()?,
            port_tags: self.port_tags.bind(sources, &shared)?,
            required_tags: self.required_tags.bind(sources, &shared)?,
            display_name_key: self.display_name_key.bind(sources, &shared)?,
            types: self.types.bind(sources, &shared)?,
            visibility: None,
        })
    }
}

impl<T> FieldFact<T> {
    pub(super) fn bind(
        &self,
        sources: &SourceUses,
        shared: &SharedFieldOrigin,
    ) -> Result<SourcedValue<T>, CatalogError>
    where
        T: Clone,
    {
        Ok(sources.value_with_shared_origin(
            self.value.clone(),
            shared,
            &self.inputs,
            self.complete,
        )?)
    }

    pub(super) fn bind_map<U>(
        &self,
        sources: &SourceUses,
        shared: &SharedFieldOrigin,
        map: impl FnOnce(&T) -> Result<U, CatalogError>,
    ) -> Result<SourcedValue<U>, CatalogError> {
        let value = self.map_value(map)?;
        Ok(sources.value_with_shared_origin(value, shared, &self.inputs, self.complete)?)
    }

    fn map_value<U>(
        &self,
        map: impl FnOnce(&T) -> Result<U, CatalogError>,
    ) -> Result<SourceValue<U>, CatalogError> {
        Ok(match &self.value {
            SourceValue::Present(value) => SourceValue::Present(map(value)?),
            SourceValue::Absent => SourceValue::Absent,
            SourceValue::Null => SourceValue::Null,
            SourceValue::Unreadable => SourceValue::Unreadable,
            SourceValue::Invalid => SourceValue::Invalid,
            _ => SourceValue::Unsupported,
        })
    }
}

fn definition_site<'fields, 'scope, 'read, 'source>(
    fields: &'fields OriginalFlowFields<'scope, 'read, 'source>,
    position: PortDefinitionPosition,
    original: &StructValue<'_>,
) -> Result<
    (
        &'fields OriginalValueFact<'scope, 'read, 'source>,
        &'fields OriginalValueFact<'scope, 'read, 'source>,
    ),
    CatalogError,
> {
    if position.record_index() != fields.record_index() {
        return Err(ExportAccountingError::ConflictingSourceDatum.into());
    }
    let (_, components) = fields
        .field(None, "Components")?
        .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
    let component = fields.child(
        Some(components.ordinal()),
        element(position.component_ordinal())?,
    )?;
    let (_, ports) = fields
        .field(Some(component), "Ports")?
        .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
    let port = fields.child(Some(ports.ordinal()), element(position.port_ordinal())?)?;
    if !matches!(port.value(), Value::Struct(source) if std::ptr::addr_eq(source, original)) {
        return Err(ExportAccountingError::ConflictingSourceDatum.into());
    }
    Ok((component, port))
}

fn element(ordinal: usize) -> Result<OriginalValueEdge, ExportAccountingError> {
    Ok(OriginalValueEdge::Element {
        ordinal: u64::try_from(ordinal).map_err(|_| ExportAccountingError::CounterOverflow)?,
    })
}

fn selection<'scope, 'read, 'source>(
    fields: &OriginalFlowFields<'scope, 'read, 'source>,
    component: &OriginalValueFact<'scope, 'read, 'source>,
    port: &OriginalValueFact<'scope, 'read, 'source>,
) -> Result<Vec<SourceUse>, CatalogError> {
    let mut selectors = vec![
        component.observe(OriginalValuePart::ConcreteType, SourceUseRole::Selector)?,
        port.observe(OriginalValuePart::Value, SourceUseRole::Selector)?,
    ];
    fields.observe_field_selection(port, "Name", &mut |input| {
        selectors.push(input);
        Ok(())
    })?;
    Ok(selectors)
}

fn record_field<'scope, 'read, 'source, T>(
    fields: &OriginalFlowFields<'scope, 'read, 'source>,
    port: &OriginalValueFact<'scope, 'read, 'source>,
    name: &'static str,
    parse: impl FnOnce(&Value<'_>) -> Option<T>,
) -> Result<FieldFact<T>, CatalogError> {
    read_record_field(fields, port, name, SourceUseRole::Conversion, parse)
}

pub(super) fn read_record_field<'scope, 'read, 'source, T>(
    fields: &OriginalFlowFields<'scope, 'read, 'source>,
    port: &OriginalValueFact<'scope, 'read, 'source>,
    name: &'static str,
    role: SourceUseRole,
    parse: impl FnOnce(&Value<'_>) -> Option<T>,
) -> Result<FieldFact<T>, CatalogError> {
    let mut inputs = Vec::new();
    let fact = fields.observe_field_declaration(port, name, &mut |input| {
        inputs.push(input);
        Ok(())
    })?;
    let Some(fact) = fact else {
        return Ok(FieldFact {
            value: SourceValue::Absent,
            inputs,
            complete: true,
        });
    };
    let state = port_field(fact.value(), parse);
    let (value, original, complete) = fact
        .bind(OriginalValuePart::Value, state, role, true)?
        .into_parts();
    inputs.extend(original);
    Ok(FieldFact {
        value,
        inputs,
        complete,
    })
}

pub(crate) fn port_field<T>(
    value: &Value<'_>,
    parse: impl FnOnce(&Value<'_>) -> Option<T>,
) -> SourceValue<T> {
    match value {
        Value::Error(_) => SourceValue::Unreadable,
        Value::Null => SourceValue::Null,
        value => parse(value).map_or(SourceValue::Invalid, SourceValue::Present),
    }
}

pub(crate) const fn text<'source>(value: &Value<'source>) -> Option<&'source str> {
    match value {
        Value::String(text) | Value::Locale(text) | Value::Enum(text) => Some(text),
        _ => None,
    }
}

pub(crate) fn tag_words(value: &str) -> Vec<String> {
    value.split_whitespace().map(str::to_owned).collect()
}

pub(crate) fn flag_words(value: &str) -> Vec<String> {
    value
        .split_whitespace()
        .map(|word| word.trim_start_matches('$'))
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
#[path = "port_attribute_tests.rs"]
mod tests;
