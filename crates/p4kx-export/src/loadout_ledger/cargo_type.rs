// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::btree_map::Entry;

use p4kx_assembly::ItemClassification;
use p4kx_extraction::{FieldOrigin, SourceUse, SourceUseRef, SourceValue, StructValue, Value};

use super::Capture;
use crate::catalog_read::original::{self, OriginalFlowFields, OriginalValueFact};
use crate::{CatalogError, ExportAccountingError};

#[derive(PartialEq, Eq)]
pub(super) struct CargoTypeProof {
    origin: FieldOrigin,
    port_inventory: Option<FieldOrigin>,
    attempts: Vec<SourceUseRef>,
}

impl Capture<'_> {
    pub(super) fn store_cargo_type(
        &self,
        fields: &OriginalFlowFields<'_, '_, '_>,
        component: Option<(usize, &StructValue<'_>)>,
        classification: &ItemClassification,
    ) -> Result<(), CatalogError> {
        let selected = component
            .map(|(ordinal, original)| selected_component(fields, ordinal, original))
            .transpose()?;
        let mut input = fields.component_selection(selected.map(OriginalValueFact::value))?;
        if let Some(selected) = selected {
            let mut retain = |used| {
                input.uses.push(used);
                Ok(())
            };
            if let Some(definition) =
                fields.observe_field_selection(selected, "AttachDef", &mut retain)?
                && matches!(definition.value(), Value::Struct(_))
            {
                let _ = fields.observe_field_selection(definition, "Type", &mut retain)?;
            }
        }
        let complete = input.complete
            && matches!(
                classification.item_type(),
                SourceValue::Present(_) | SourceValue::Absent | SourceValue::Null
            );
        let attempts = if self.standalone_loadout {
            original::attempted_source_refs(fields.sources(), &input.uses)
        } else {
            Vec::new()
        };
        let proof = CargoTypeProof {
            origin: fields.sources().origin(&input.uses, complete),
            port_inventory: (self.kind == crate::Kind::Ships)
                .then(|| port_inventory(fields))
                .transpose()?,
            attempts,
        };
        let mut state = self.lock()?;
        match state.cargo_type_origins.entry(fields.record_index()) {
            Entry::Vacant(entry) => {
                entry.insert(proof);
            }
            Entry::Occupied(entry) if entry.get() == &proof => {}
            Entry::Occupied(_) => return Err(ExportAccountingError::ConflictingSourceDatum.into()),
        }
        drop(state);
        Ok(())
    }

    pub(crate) fn cargo_port_inventory(
        &self,
        record_index: u32,
    ) -> Result<FieldOrigin, CatalogError> {
        self.lock()?
            .cargo_type_origins
            .get(&record_index)
            .and_then(|proof| proof.port_inventory.clone())
            .ok_or_else(|| ExportAccountingError::UnobservedFailure.into())
    }

    pub(crate) fn cargo_type_origin(&self, record_index: u32) -> Result<FieldOrigin, CatalogError> {
        self.lock()?
            .cargo_type_origins
            .get(&record_index)
            .map(|proof| proof.origin.clone())
            .ok_or_else(|| ExportAccountingError::UnobservedFailure.into())
    }

    pub(crate) fn cargo_type_attempts(
        &self,
        record_index: u32,
    ) -> Result<Vec<SourceUseRef>, CatalogError> {
        self.lock()?
            .cargo_type_origins
            .get(&record_index)
            .map(|proof| proof.attempts.clone())
            .ok_or_else(|| ExportAccountingError::UnobservedFailure.into())
    }
}

// All port containers contribute. Only the first default Loadout is selected.
fn port_inventory(fields: &OriginalFlowFields<'_, '_, '_>) -> Result<FieldOrigin, CatalogError> {
    let mut inventory = fields.component_selection(None)?;
    if let Some(Value::Array(components)) = fields.root().field("Components") {
        let mut default_seen = false;
        let mut retain = |used| {
            inventory.uses.push(used);
            Ok(())
        };
        for component in components {
            let Value::Struct(definition) = component else {
                continue;
            };
            inventory.complete &= match definition.type_name() {
                "SItemPortContainerComponentParams" => {
                    let ports = fields.observe_field_selection(
                        fields.fact(component)?,
                        "Ports",
                        &mut retain,
                    )?;
                    readable_ports(fields, ports.map(OriginalValueFact::value), &mut retain)?
                }
                "SEntityComponentDefaultLoadoutParams" if !default_seen => {
                    default_seen = true;
                    readable_loadout(fields, component, &mut retain)?
                }
                _ => continue,
            };
        }
    }
    Ok(fields.sources().origin(&inventory.uses, inventory.complete))
}

// Empty ports do not produce loadout rows. Their declarations must still be readable.
fn readable_ports(
    fields: &OriginalFlowFields<'_, '_, '_>,
    ports: Option<&Value<'_>>,
    retain: &mut impl FnMut(SourceUse) -> Result<(), CatalogError>,
) -> Result<bool, CatalogError> {
    let ports = match ports {
        None | Some(Value::Null) => return Ok(true),
        Some(Value::Array(ports)) => ports,
        _ => return Ok(false),
    };
    for port in ports {
        fields.check_cancel()?;
        let Value::Struct(definition) = port else {
            return Ok(false);
        };
        if !readable_text(definition.field("Name")) {
            return Ok(false);
        }
        let Some(item) =
            fields.observe_field_selection(fields.fact(port)?, "defaultItem", retain)?
        else {
            continue;
        };
        match item.value() {
            Value::Null => {}
            Value::Struct(_) => {
                let target = fields.observe_field_selection(item, "entityClass", retain)?;
                if !matches!(
                    target.map(OriginalValueFact::value),
                    None | Some(Value::Null | Value::Reference(_))
                ) {
                    return Ok(false);
                }
            }
            _ => return Ok(false),
        }
    }
    Ok(true)
}

fn readable_loadout(
    fields: &OriginalFlowFields<'_, '_, '_>,
    component: &Value<'_>,
    retain: &mut impl FnMut(SourceUse) -> Result<(), CatalogError>,
) -> Result<bool, CatalogError> {
    let mut pending = vec![component];
    while let Some(owner) = pending.pop() {
        fields.check_cancel()?;
        let Some(loadout) =
            fields.observe_field_selection(fields.fact(owner)?, "loadout", retain)?
        else {
            continue;
        };
        match loadout.value() {
            Value::Null => continue,
            // A nested XML selector belongs to the Record. The resolver observes its applied entries.
            Value::Struct(definition)
                if !std::ptr::eq(owner, component)
                    && definition.type_name() == "SItemPortLoadoutXMLParams" =>
            {
                let path = fields.observe_field_selection(loadout, "loadoutPath", retain)?;
                match path.map(OriginalValueFact::value) {
                    Some(Value::String(text) | Value::Locale(text) | Value::Enum(text))
                        if !text.is_empty() =>
                    {
                        continue;
                    }
                    _ => return Ok(false),
                }
            }
            Value::Struct(_) => {}
            _ => return Ok(false),
        }
        let entries = fields.observe_field_selection(loadout, "entries", retain)?;
        let entries = match entries.map(OriginalValueFact::value) {
            Some(Value::Null) => continue,
            Some(Value::Array(entries)) => entries,
            _ => return Ok(false),
        };
        for entry in entries {
            fields.check_cancel()?;
            let Value::Struct(slot) = entry else {
                return Ok(false);
            };
            if !readable_text(slot.field("itemPortName")) {
                return Ok(false);
            }
            match slot.field("entityClassReference") {
                Some(Value::Reference(_)) => {}
                None | Some(Value::Null) if readable_text(slot.field("entityClassName")) => {}
                _ => return Ok(false),
            }
            if !matches!(slot.field("loadout"), None | Some(Value::Null)) {
                pending.push(entry);
            }
        }
    }
    Ok(true)
}

const fn readable_text(value: Option<&Value<'_>>) -> bool {
    matches!(
        value,
        None | Some(Value::Null | Value::String(_) | Value::Locale(_) | Value::Enum(_))
    )
}

fn selected_component<'fields, 'scope, 'read, 'source>(
    fields: &'fields OriginalFlowFields<'scope, 'read, 'source>,
    ordinal: usize,
    original: &StructValue<'_>,
) -> Result<&'fields OriginalValueFact<'scope, 'read, 'source>, CatalogError> {
    let Some(Value::Array(components)) = fields.root().field("Components") else {
        return Err(ExportAccountingError::ConflictingSourceDatum.into());
    };
    let value = components
        .get(ordinal)
        .filter(|value| {
            matches!(value, Value::Struct(component) if std::ptr::addr_eq(component, original))
        })
        .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
    fields.fact(value)
}

#[cfg(test)]
#[path = "cargo_type_tests.rs"]
mod tests;
