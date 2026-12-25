// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};

use p4kx_assembly::Entities;
use p4kx_extraction::{
    CancelToken, Record, SourceUse, SourceUseRole, SourceUses, SourceValue, SourceValueState,
    SourcedValue, TreeBuilder, Value,
};
use schemars::JsonSchema;
use serde::Serialize;

use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_query_session;
use crate::catalog_read::original::{OriginalFlowFields, OriginalValueEdge, OriginalValuePart};
use crate::guid_text::CatalogGuid;
use crate::record_header_field::RecordHeaderField;
use crate::schema_fields::every_field_required;
use crate::{CatalogError, ExportAccountingError};

const COMPONENT: &str = "SJumpPointParams";

#[derive(Clone, Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub(crate) struct OperatingEntity {
    owner_guid: CatalogGuid,
    owner_record_index: u32,
}

#[derive(Clone, Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub(crate) struct OperatingConfiguration {
    owner_record_index: u32,
    component_ordinal: u32,
}

pub(super) struct OperatingBindings {
    pub(super) entity: SourcedValue<OperatingEntity>,
    pub(super) configurations: SourcedValue<Vec<OperatingConfiguration>>,
}

pub(crate) struct OperatingResolver<'a, 'read, 'source> {
    entities: &'a Entities<'source>,
    input: &'a OriginalCatalogInput<'read, 'source>,
    cancel: Option<&'a CancelToken>,
    owners: HashMap<u32, ObservedOwner>,
    selected: HashSet<u32>,
    trees: TreeBuilder<'source>,
}

struct ObservedOwner {
    entity: OperatingEntity,
    inputs: Vec<SourceUse>,
    configurations: SourceValue<Vec<OperatingConfiguration>>,
}

impl<'a, 'read, 'source> OperatingResolver<'a, 'read, 'source> {
    pub(crate) fn new(
        entities: &'a Entities<'source>,
        input: &'a OriginalCatalogInput<'read, 'source>,
        cancel: Option<&'a CancelToken>,
    ) -> Self {
        Self {
            entities,
            input,
            cancel,
            owners: HashMap::new(),
            selected: HashSet::new(),
            trees: TreeBuilder::new(),
        }
    }

    pub(crate) fn into_selected(self) -> HashSet<u32> {
        self.selected
    }

    pub(super) fn resolve(
        &mut self,
        object_state: SourceValueState,
        object_complete: bool,
        class: Option<&str>,
        local: &[SourceUse],
    ) -> Result<OperatingBindings, CatalogError> {
        catalog_query_session::checkpoint(self.cancel)?;
        let sources = &self.input.origins().uses;
        let Some(class) = class else {
            return Ok(no_owner(sources, object_state, local, object_complete));
        };
        let mut uses = local.to_vec();
        let mut candidates = self
            .entities
            .named_class_candidates(class)
            .iter()
            .filter(|candidate| matches_class(candidate, class));
        let invalid = SourceValueState::Invalid;
        let Some(record) = candidates.next() else {
            return Ok(no_owner(sources, invalid, &uses, false));
        };
        if let Some(second) = candidates.next() {
            if self.input.collects_evidence() {
                let ambiguous = [record, second].into_iter().chain(candidates);
                for candidate in ambiguous {
                    uses.extend(header_inputs(self.input, candidate)?);
                }
            }
            return Ok(no_owner(sources, invalid, &uses, object_complete));
        }
        let owner = match self.owners.entry(record.index()) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => entry.insert(ObservedOwner::read(
                self.input,
                &mut self.trees,
                record,
                self.cancel,
            )?),
        };
        if self.input.collects_evidence() {
            uses.extend(header_inputs(self.input, record)?);
        }
        let entity = sources.value(
            SourceValue::Present(owner.entity.clone()),
            &uses,
            object_complete,
        );
        uses.extend(owner.inputs.iter().cloned());
        if matches!(&owner.configurations, SourceValue::Present(rows) if !rows.is_empty()) {
            self.selected.insert(record.index());
        }
        let complete = object_complete && !matches!(owner.configurations, SourceValue::Unreadable);
        Ok(OperatingBindings {
            entity,
            configurations: sources.value(owner.configurations.clone(), &uses, complete),
        })
    }
}

impl ObservedOwner {
    fn read<'source>(
        input: &OriginalCatalogInput<'_, 'source>,
        trees: &mut TreeBuilder<'source>,
        record: &Record<'source>,
        cancel: Option<&CancelToken>,
    ) -> Result<Self, CatalogError> {
        let entity = OperatingEntity {
            owner_guid: CatalogGuid(record.guid()),
            owner_record_index: record.index(),
        };
        let mut owner = Self {
            entity,
            inputs: Vec::new(),
            configurations: SourceValue::Unreadable,
        };
        let Ok(tree) = trees.build(record) else {
            let attempted = input
                .record_context(record)?
                .observe_header(RecordHeaderField::RecordIndex, SourceUseRole::Attempted)?;
            if input.collects_evidence() {
                owner.inputs.push(attempted);
            }
            return Ok(owner);
        };
        let scope = input.record_scope(record, &tree)?;
        let original = input
            .collects_evidence()
            .then(|| OriginalFlowFields::read(&scope, cancel))
            .transpose()?;
        let Some(value) = tree.field("Components") else {
            owner.configurations = SourceValue::Absent;
            return Ok(owner);
        };
        if let Some(fields) = &original {
            owner.inputs.push(
                fields
                    .fact(value)?
                    .observe(OriginalValuePart::Value, SourceUseRole::Selector)?,
            );
        }
        let Value::Array(components) = value else {
            return Ok(owner);
        };
        owner.configurations = owner.components(components, original.as_ref(), cancel)?;
        Ok(owner)
    }

    fn components(
        &mut self,
        components: &[Value<'_>],
        original: Option<&OriginalFlowFields<'_, '_, '_>>,
        cancel: Option<&CancelToken>,
    ) -> Result<SourceValue<Vec<OperatingConfiguration>>, CatalogError> {
        let mut rows = Vec::new();
        for (index, component) in components.iter().enumerate() {
            catalog_query_session::checkpoint(cancel)?;
            let observed = original
                .map(|fields| {
                    let fact = fields.fact(component)?;
                    if !matches!(
                        fact.edge(),
                        OriginalValueEdge::Element { ordinal } if usize::try_from(ordinal) == Ok(index)
                    ) {
                        return Err(ExportAccountingError::ConflictingSourceDatum.into());
                    }
                    fact.observe(OriginalValuePart::Value, SourceUseRole::Selector)
                })
                .transpose()?;
            if matches!(component, Value::Error(_)) {
                self.inputs.extend(observed);
                return Ok(SourceValue::Unreadable);
            }
            if !matches!(component, Value::Struct(value) if value.type_name() == COMPONENT) {
                continue;
            }
            self.inputs.extend(observed);
            rows.push(OperatingConfiguration {
                owner_record_index: self.entity.owner_record_index,
                component_ordinal: u32::try_from(index)
                    .map_err(|_| ExportAccountingError::CounterOverflow)?,
            });
        }
        Ok(SourceValue::Present(rows))
    }
}

fn matches_class(candidate: &Record<'_>, class: &str) -> bool {
    candidate
        .name()
        .ok()
        .and_then(|name| name.strip_prefix("EntityClassDefinition."))
        == Some(class)
}

fn header_inputs(
    input: &OriginalCatalogInput<'_, '_>,
    record: &Record<'_>,
) -> Result<[SourceUse; 4], CatalogError> {
    let record = input.record_context(record)?;
    Ok([
        record.observe_header(RecordHeaderField::RecordName, SourceUseRole::Selector)?,
        record.observe_header(RecordHeaderField::SourceType, SourceUseRole::Selector)?,
        record.observe_header(RecordHeaderField::Guid, SourceUseRole::Payload)?,
        record.observe_header(RecordHeaderField::RecordIndex, SourceUseRole::Payload)?,
    ])
}

fn no_owner(
    sources: &SourceUses,
    state: SourceValueState,
    uses: &[SourceUse],
    complete: bool,
) -> OperatingBindings {
    const fn empty<T>(state: SourceValueState) -> SourceValue<T> {
        match state {
            SourceValueState::Absent => SourceValue::Absent,
            SourceValueState::Unreadable => SourceValue::Unreadable,
            _ => SourceValue::Invalid,
        }
    }
    OperatingBindings {
        entity: sources.value(empty(state), uses, complete),
        configurations: sources.value(empty(state), uses, complete),
    }
}
