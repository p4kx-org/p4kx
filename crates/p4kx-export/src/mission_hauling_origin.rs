// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{
    DataType, EvidenceMode, FieldOrigins, FieldPath, SourceUse, SourceUseRole, SourceUses,
    StructValue, Value,
};

use crate::catalog_read::original::{OriginalFlowFields, OriginalValuePart};
use crate::{CatalogError, ExportAccountingError};

/// Inputs interpreted while selecting a group or reading one member.
#[derive(Debug, Clone, Default)]
pub(crate) struct Inputs {
    uses: Vec<SourceUse>,
    incomplete: bool,
}

impl Inputs {
    pub(crate) fn include(&mut self, other: &Self) {
        self.uses.extend_from_slice(&other.uses);
        self.incomplete |= other.incomplete;
    }
}

/// Original inputs retained until the winning property layer and objective source are known.
#[derive(Debug, Default)]
pub(crate) struct Evidence {
    pub(crate) selection: Inputs,
    fields: Vec<(FieldPath, Inputs)>,
}

impl Evidence {
    pub(crate) fn add(&mut self, path: &str, inputs: Inputs) -> Result<(), CatalogError> {
        let path = FieldPath::parse(path).map_err(CatalogError::field_path)?;
        self.fields.push((path, inputs));
        Ok(())
    }

    pub(crate) fn finish(
        &self,
        sources: &SourceUses,
        mut selection: Inputs,
        membership: &Inputs,
    ) -> Result<FieldOrigins, CatalogError> {
        if sources.evidence_mode() == EvidenceMode::ValuesOnly {
            return Ok(FieldOrigins::new());
        }
        selection.include(&self.selection);
        let shared = sources.shared_origin(&selection.uses, !selection.incomplete);
        let mut fields = FieldOrigins::new();
        let mut add = |path, inputs: &Inputs| -> Result<(), CatalogError> {
            let origin = sources.origin_with_shared(&shared, &inputs.uses, !inputs.incomplete)?;
            fields
                .insert(path, origin)
                .map_err(|_| ExportAccountingError::ConflictingSourceDatum)?;
            Ok(())
        };
        add(
            FieldPath::parse("/requirements").map_err(CatalogError::field_path)?,
            membership,
        )?;
        for (path, inputs) in &self.fields {
            add(path.clone(), inputs)?;
        }
        Ok(fields)
    }
}

/// The property-only reader can request the values without materializing a derived order.
#[derive(Clone, Copy)]
pub(crate) struct Capture<'fields, 'scope, 'read, 'source>(
    pub(crate) Option<&'fields OriginalFlowFields<'scope, 'read, 'source>>,
);

impl<'source> Capture<'_, '_, '_, 'source> {
    pub(crate) fn collects_evidence(self) -> bool {
        self.0.is_some_and(OriginalFlowFields::collects_evidence)
    }

    pub(crate) fn kind(self, owner: &StructValue<'source>) -> Result<Inputs, CatalogError> {
        let Some(fields) = self.0.filter(|fields| fields.collects_evidence()) else {
            return Ok(Inputs {
                incomplete: true,
                ..Inputs::default()
            });
        };
        Ok(Inputs {
            uses: vec![fields.observe_type(owner)?],
            incomplete: false,
        })
    }

    pub(crate) fn selector(
        self,
        owner: &StructValue<'source>,
        name: &str,
    ) -> Result<Inputs, CatalogError> {
        self.field(owner, name, SourceUseRole::Selector)
    }

    pub(crate) fn payload(
        self,
        owner: &StructValue<'source>,
        name: &str,
    ) -> Result<Inputs, CatalogError> {
        self.field(owner, name, SourceUseRole::Payload)
    }

    fn field(
        self,
        owner: &StructValue<'source>,
        name: &str,
        role: SourceUseRole,
    ) -> Result<Inputs, CatalogError> {
        let Some(fields) = self.0 else {
            return Ok(Inputs {
                incomplete: true,
                ..Inputs::default()
            });
        };
        let parent = fields.owner_of(owner)?;
        let Some((_, fact)) = fields.field(parent, name)? else {
            if !fields.collects_evidence() {
                return Ok(Inputs::default());
            }
            return Ok(Inputs {
                uses: vec![fields.survey(parent)?],
                incomplete: false,
            });
        };
        let failed = matches!(fact.value(), Value::Error(_));
        let derived_link = fields.collects_evidence()
            && matches!(fact.value(), Value::Reference(_))
            && fact.field().storage().data_type() != DataType::Reference;
        let mut inputs = Inputs {
            uses: Vec::new(),
            incomplete: failed || derived_link,
        };
        if fields.collects_evidence() {
            inputs
                .uses
                .push(fact.observe(OriginalValuePart::FieldName, SourceUseRole::Selector)?);
        }
        if failed || fields.collects_evidence() {
            let role = if failed {
                SourceUseRole::Attempted
            } else {
                role
            };
            inputs
                .uses
                .push(fact.observe(OriginalValuePart::Value, role)?);
        }
        if let Value::Array(items) = fact.value()
            && items.iter().any(|item| matches!(item, Value::Error(_)))
        {
            for element in fields.elements(fact)? {
                if matches!(element.value(), Value::Error(_)) {
                    inputs
                        .uses
                        .push(element.observe(OriginalValuePart::Value, SourceUseRole::Attempted)?);
                    inputs.incomplete = true;
                }
            }
        }
        Ok(inputs)
    }
}
