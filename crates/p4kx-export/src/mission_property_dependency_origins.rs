// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{FieldOrigin, SourceUseRole, SourceUses, Value, ValueError};

use super::Origins;
use crate::catalog_read::original::{
    OriginalDatum, OriginalErrorParameter, OriginalFlowFields, OriginalTargetShape,
    OriginalValueFact, OriginalValuePart,
};
use crate::{CatalogError, ExportAccountingError};

#[derive(Clone, Copy)]
pub(super) enum Link {
    Property,
    Option,
}

pub(super) fn retain(
    fields: &OriginalFlowFields<'_, '_, '_>,
    value: &Value<'_>,
    link: Link,
    path: &str,
    origins: &mut Origins,
) -> Result<(), CatalogError> {
    let fact = fields.fact(value)?;
    let mut output = Output { path, origins };
    match value {
        Value::Reference(_) => output.resolved(fields, fact, link),
        Value::Error(error) => output.unresolved(fields.sources(), fact, link, error),
        _ => Err(ExportAccountingError::ConflictingSourceDatum.into()),
    }
}

fn origin<T>(sources: &SourceUses, datum: &OriginalDatum<T>) -> FieldOrigin {
    let (uses, complete) = datum.contributions();
    sources.origin(uses, complete)
}

struct Output<'a> {
    path: &'a str,
    origins: &'a mut Origins,
}

impl Output<'_> {
    fn add(&mut self, name: &str, origin: FieldOrigin) {
        self.origins.insert(format!("{}/{name}", self.path), origin);
    }

    fn resolved<'scope, 'read, 'source>(
        &mut self,
        fields: &OriginalFlowFields<'scope, 'read, 'source>,
        fact: &OriginalValueFact<'scope, 'read, 'source>,
        link: Link,
    ) -> Result<(), CatalogError> {
        let sources = fields.sources();
        let observed = fact.reference_observation()?;
        let captured = observed.capture_view()?;
        let selector = fact.observe(OriginalValuePart::Value, SourceUseRole::Selector)?;
        let pointer = sources.origin(&[selector], true);
        let (kind, location) = match captured.shape {
            OriginalTargetShape::Record { source_type } => {
                (origin(sources, &source_type), pointer.clone())
            }
            OriginalTargetShape::Instance {
                source_type,
                location,
            } => (origin(sources, &source_type), origin(sources, &location)),
        };
        let index = origin(sources, &captured.record_index);
        let mut selection = index.clone();
        if observed.record_index() == fields.record_index() {
            let owner = origin(sources, &observed.guid_selector()?);
            selection = sources.origin_with_origins([&selection, &owner, &location], true)?;
        }
        if matches!(link, Link::Property) {
            let target = fields.target_fact(&observed)?;
            if target.is_some() {
                selection = sources.origin_with_origins([&selection, &kind], true)?;
            }
            if let Some(property) =
                target.filter(|_| observed.reference().type_name() == "MissionProperty")
            {
                self.variable(fields, property, &selection)?;
            } else {
                self.without_variable(selection);
            }
        } else {
            self.add("status", selection);
            self.add("sourceError", pointer.clone());
        }
        self.add("targetRecordIndex", index);
        self.add("recordGuid", origin(sources, &captured.guid));
        self.add("recordPath", origin(sources, &captured.record_path));
        self.add("targetType", kind);
        self.add("location", location);
        self.add("sourcePointer", pointer);
        Ok(())
    }

    fn without_variable(&mut self, selection: FieldOrigin) {
        self.add("variable", selection.clone());
        self.add("status", selection.clone());
        self.add("sourceError", selection);
    }

    fn variable<'scope, 'read, 'source>(
        &mut self,
        fields: &OriginalFlowFields<'scope, 'read, 'source>,
        target: &OriginalValueFact<'scope, 'read, 'source>,
        selection: &FieldOrigin,
    ) -> Result<(), CatalogError> {
        let sources = fields.sources();
        let Some((_, value)) = fields.field(Some(target), "missionVariableName")? else {
            let absent = fields.absent(Some(target))?;
            self.without_variable(sources.origin_with_origins([selection, &absent], true)?);
            return Ok(());
        };
        let name = value.observe(OriginalValuePart::FieldName, SourceUseRole::Selector)?;
        let selected = |role| -> Result<FieldOrigin, CatalogError> {
            let input = value.observe(OriginalValuePart::Value, role)?;
            let local = sources.origin(&[name.clone(), input], true);
            Ok(sources.origin_with_origins([selection, &local], true)?)
        };
        let status = selected(SourceUseRole::Selector)?;
        self.add(
            "variable",
            if matches!(value.value(), Value::String(_)) {
                selected(SourceUseRole::Payload)?
            } else {
                status.clone()
            },
        );
        self.add(
            "sourceError",
            if matches!(value.value(), Value::Error(_)) {
                selected(SourceUseRole::Conversion)?
            } else {
                status.clone()
            },
        );
        self.add("status", status);
        Ok(())
    }

    fn unresolved(
        &mut self,
        sources: &SourceUses,
        fact: &OriginalValueFact<'_, '_, '_>,
        link: Link,
        error: &ValueError,
    ) -> Result<(), CatalogError> {
        // The null result describes the pointer, without admitting another owner.
        let cause = sources.origin(
            &[fact.observe(OriginalValuePart::Value, SourceUseRole::Selector)?],
            true,
        );
        match *error {
            ValueError::OutsideRecord {
                struct_index,
                instance_index,
            }
            | ValueError::InvalidPointer {
                struct_index,
                instance_index,
            } => {
                for (name, parameter, coordinate) in [
                    (
                        "sourcePointer/structIndex",
                        OriginalErrorParameter::StructIndex,
                        struct_index,
                    ),
                    (
                        "sourcePointer/instanceIndex",
                        OriginalErrorParameter::InstanceIndex,
                        instance_index,
                    ),
                ] {
                    let (part, role) = fact.pointer_error_input(parameter, coordinate)?;
                    self.add(name, sources.origin(&[fact.observe(part, role)?], true));
                }
                self.add("recordGuid", cause.clone());
            }
            ValueError::DanglingReference { .. } => {
                let part = OriginalValuePart::Error(OriginalErrorParameter::Guid);
                self.add(
                    "recordGuid",
                    sources.origin(&[fact.observe(part, SourceUseRole::Payload)?], true),
                );
                self.add("sourcePointer", cause.clone());
            }
            _ => return Err(ExportAccountingError::ConflictingSourceDatum.into()),
        }
        for name in ["targetRecordIndex", "recordPath", "targetType", "location"] {
            self.add(name, cause.clone());
        }
        if matches!(link, Link::Property) {
            self.add("variable", cause.clone());
        }
        self.add("status", cause);
        self.add(
            "sourceError",
            sources.origin(
                &[fact.observe(OriginalValuePart::Value, SourceUseRole::Conversion)?],
                true,
            ),
        );
        Ok(())
    }
}
