// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_assembly::EntityNode;
use p4kx_extraction::{
    FieldOrigin, Guid, SourceUse, SourceUseRef, SourceUseRole, SourceUses, SourceValue,
    SourcedValue, StructValue, Value, ValueError,
};

use super::Capture;

use crate::catalog_read::original::{
    self, OriginalErrorParameter, OriginalFlowFields, OriginalValueFact, OriginalValuePart,
};
use crate::guid_text::CatalogGuid;

use crate::{CatalogError, ExportAccountingError};

#[derive(PartialEq)]
/// The original storage reference in the roles used by the cargo readers.
pub(crate) struct CargoStorageProof {
    pub(crate) lookup: SourcedValue<CatalogGuid>,
    pub(crate) mining_only: SourcedValue<bool>,
    pub(crate) standalone: Option<Box<CargoStorageStandalone>>,
    pub(crate) attempts: Vec<SourceUseRef>,
}

#[derive(PartialEq)]
pub(crate) struct CargoStorageStandalone {
    pub(crate) container: FieldOrigin,
    pub(crate) reference: Option<CargoStorageReference>,
}

#[derive(Clone)]
pub(crate) struct CargoStorageReference {
    pub(crate) guid: SourceUse,
    pub(crate) missing_target: Option<FieldOrigin>,
}

impl PartialEq for CargoStorageReference {
    fn eq(&self, other: &Self) -> bool {
        self.guid.reference() == other.guid.reference()
            && self.missing_target == other.missing_target
    }
}

impl Capture<'_> {
    pub(super) fn store_cargo_storage(
        &self,
        fields: &OriginalFlowFields<'_, '_, '_>,
        component: Option<&StructValue<'_>>,
        value: Option<&Value<'_>>,
        guid: Option<Guid>,
    ) -> Result<(), CatalogError> {
        let owner = component
            .map(|component| owner(fields, component))
            .transpose()?;
        let mut selection = fields.component_selection(owner.map(OriginalValueFact::value))?;
        let mut standalone = None;
        let state = if let Some(value) = value {
            let (_, actual) = fields
                .field(owner, "containerParams")?
                .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
            if owner.is_none() || !std::ptr::addr_eq(actual.value(), value) {
                return Err(ExportAccountingError::ConflictingSourceDatum.into());
            }
            let (state, part, role) = storage_value(value);
            selection.complete &= !matches!(state, SourceValue::Unreadable);
            selection
                .uses
                .push(actual.observe(OriginalValuePart::FieldName, SourceUseRole::Selector)?);
            let observed = actual.observe(part, role)?;
            if self.standalone_loadout && matches!(state, SourceValue::Present(_)) {
                standalone = Some(Box::new(standalone_storage(
                    fields.sources(),
                    &selection.uses,
                    selection.complete,
                    actual,
                    part,
                    observed.clone(),
                )?));
            }
            selection.uses.push(observed);
            state
        } else if let Some(owner) = owner {
            if fields.field(Some(owner), "containerParams")?.is_some() {
                return Err(ExportAccountingError::ConflictingSourceDatum.into());
            }
            selection.uses.push(fields.survey(Some(owner))?);
            SourceValue::Absent
        } else if selection.complete {
            SourceValue::Absent
        } else {
            SourceValue::Unreadable
        };
        let lookup = fields
            .sources()
            .value(state, &selection.uses, selection.complete);
        if lookup.value().map(|guid| guid.0) != guid {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        let attempts = if self.standalone_loadout {
            original::attempted_source_refs(fields.sources(), &selection.uses)
        } else {
            Vec::new()
        };
        let proof = CargoStorageProof {
            mining_only: crate::ship_base::mining_flag(fields)?,
            lookup,
            standalone,
            attempts,
        };
        self.retain_cargo_storage(fields.record_index(), proof)
    }

    fn retain_cargo_storage(
        &self,
        index: u32,
        proof: CargoStorageProof,
    ) -> Result<(), CatalogError> {
        let mut state = self.lock()?;
        if let Some(prior) = state.cargo_storage_origins.get(&index) {
            if prior != &proof {
                return Err(ExportAccountingError::ConflictingSourceDatum.into());
            }
        } else {
            state.cargo_storage_origins.insert(index, proof);
        }
        drop(state);
        Ok(())
    }

    pub(crate) fn cargo_storage(
        &self,
        node: &EntityNode,
        record: u32,
        root: &FieldOrigin,
    ) -> Result<CargoStorageProof, CatalogError> {
        let state = self.lock()?;
        let proof = state
            .cargo_storage_origins
            .get(&record)
            .ok_or(ExportAccountingError::UnobservedFailure)?;
        if proof.lookup.value().map(|value| value.0) != node.inventory_container() {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        let lookup = proof.lookup.clone();
        let mining_only = proof.mining_only.clone();
        let standalone = if self.standalone_loadout {
            Some(Box::new(CargoStorageStandalone {
                container: self.mounted_container(proof, root)?,
                reference: proof
                    .standalone
                    .as_ref()
                    .and_then(|stored| stored.reference.clone()),
            }))
        } else {
            None
        };
        let attempts = proof.attempts.clone();
        drop(state);
        Ok(CargoStorageProof {
            lookup,
            mining_only,
            standalone,
            attempts,
        })
    }

    fn mounted_container(
        &self,
        proof: &CargoStorageProof,
        root: &FieldOrigin,
    ) -> Result<FieldOrigin, CatalogError> {
        let leaf = match &proof.standalone {
            Some(stored) => &stored.container,
            None if proof.lookup.value().is_none() => proof.lookup.origin(),
            None => return Err(ExportAccountingError::UnobservedFailure.into()),
        };
        let input = self
            .input
            .ok_or(ExportAccountingError::UnboundHealthSubject)?;
        let sources = &input.origins().uses;
        Ok(sources.origin_with_origins([root, leaf], true)?)
    }
}

fn standalone_storage(
    sources: &SourceUses,
    selectors: &[SourceUse],
    complete: bool,
    actual: &OriginalValueFact<'_, '_, '_>,
    part: OriginalValuePart,
    guid: SourceUse,
) -> Result<CargoStorageStandalone, CatalogError> {
    let container = container_payload(
        sources,
        selectors,
        complete,
        &actual.observe(part, SourceUseRole::Payload)?,
    )?;
    let mut lookup = Vec::new();
    let missing_target = actual
        .observe_dangling_reference(&mut lookup)?
        .then(|| sources.origin(&lookup, true));
    Ok(CargoStorageStandalone {
        container,
        reference: Some(CargoStorageReference {
            guid,
            missing_target,
        }),
    })
}

fn container_payload(
    sources: &SourceUses,
    selectors: &[SourceUse],
    complete: bool,
    payload: &SourceUse,
) -> Result<FieldOrigin, CatalogError> {
    let selection = sources.origin(selectors, complete);
    let value = sources.origin(std::slice::from_ref(payload), true);
    Ok(sources.origin_with_origins([&selection, &value], true)?)
}

fn storage_value(
    value: &Value<'_>,
) -> (SourceValue<CatalogGuid>, OriginalValuePart, SourceUseRole) {
    let (state, part) = match value {
        Value::Reference(link) => (
            SourceValue::Present(CatalogGuid(link.guid())),
            OriginalValuePart::Value,
        ),
        Value::Error(ValueError::DanglingReference { guid }) => (
            SourceValue::Present(CatalogGuid(*guid)),
            OriginalValuePart::Error(OriginalErrorParameter::Guid),
        ),
        Value::Null => (SourceValue::Null, OriginalValuePart::Value),
        Value::Error(_) => {
            return (
                SourceValue::Unreadable,
                OriginalValuePart::Value,
                SourceUseRole::Attempted,
            );
        }
        _ => (SourceValue::Unsupported, OriginalValuePart::Value),
    };
    (state, part, SourceUseRole::Selector)
}

fn owner<'fields, 'scope, 'read, 'source>(
    fields: &'fields OriginalFlowFields<'scope, 'read, 'source>,
    component: &StructValue<'_>,
) -> Result<&'fields OriginalValueFact<'scope, 'read, 'source>, CatalogError> {
    let fact = fields
        .facts()
        .iter()
        .find(|fact| {
            matches!(fact.value(), Value::Struct(original)
            if std::ptr::addr_eq(original, component))
        })
        .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
    Ok(fact)
}
