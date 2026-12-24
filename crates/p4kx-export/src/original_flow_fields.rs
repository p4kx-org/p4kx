// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::cell::RefCell;
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::num::NonZeroUsize;

use p4kx_extraction::{CancelToken, Field, SourceEvidenceError, StructValue, Value};

use super::owned::OriginalIndexEvent;
use super::{OriginalRecordScope, OriginalValueEdge, OriginalValueEvent, OriginalValueFact};
use crate::{CatalogError, ExportAccountingError};

/// One same-frame correspondence between original typed edges and sealed occurrences.
pub(crate) struct OriginalFlowFields<'scope, 'read, 'source> {
    scope: &'scope OriginalRecordScope<'read, 'source>,
    cancel: Option<&'scope CancelToken>,
    facts: Vec<OriginalValueFact<'scope, 'read, 'source>>,
    ends: Vec<Option<NonZeroUsize>>,
    values: HashMap<*const (), usize>,
    structures: HashMap<*const StructValue<'source>, usize>,
    first_fields: RefCell<HashMap<Option<u64>, HashMap<&'source str, usize>>>,
}

type IndexObserver<'scope, 'read, 'source> =
    fn(&OriginalValueEvent<'_, 'scope, 'read, 'source>) -> Result<(), CatalogError>;

impl<'scope, 'read, 'source> OriginalFlowFields<'scope, 'read, 'source> {
    pub(crate) fn read(
        scope: &'scope OriginalRecordScope<'read, 'source>,
        cancel: Option<&'scope CancelToken>,
    ) -> Result<Self, CatalogError> {
        // Only a read without observers always expects every value.
        let slots = usize::try_from(scope.tree().materialized_value_count()).ok();
        Self::collect(
            scope,
            cancel,
            slots,
            None::<IndexObserver<'scope, 'read, 'source>>,
            |_| Ok(()),
        )
    }

    /// Visits the same actual events while indexing their original facts.
    pub(crate) fn read_observed(
        scope: &'scope OriginalRecordScope<'read, 'source>,
        cancel: Option<&'scope CancelToken>,
        observe: impl FnMut(&OriginalValueEvent<'_, 'scope, 'read, 'source>) -> Result<(), CatalogError>,
    ) -> Result<Self, CatalogError> {
        Self::collect(scope, cancel, None, Some(observe), |_| Ok(()))
    }

    /// Visits validated facts in preorder without rendering paths or retaining a second index.
    pub(crate) fn read_facts(
        scope: &'scope OriginalRecordScope<'read, 'source>,
        cancel: Option<&'scope CancelToken>,
        visit: impl FnMut(&OriginalValueFact<'scope, 'read, 'source>) -> Result<(), CatalogError>,
    ) -> Result<Self, CatalogError> {
        Self::collect(
            scope,
            cancel,
            None,
            None::<IndexObserver<'scope, 'read, 'source>>,
            visit,
        )
    }

    fn collect(
        scope: &'scope OriginalRecordScope<'read, 'source>,
        cancel: Option<&'scope CancelToken>,
        slots: Option<usize>,
        observe: Option<
            impl FnMut(&OriginalValueEvent<'_, 'scope, 'read, 'source>) -> Result<(), CatalogError>,
        >,
        mut visit: impl FnMut(&OriginalValueFact<'scope, 'read, 'source>) -> Result<(), CatalogError>,
    ) -> Result<Self, CatalogError> {
        #[cfg(test)]
        crate::variants::observation::walk();
        let mut fields = Self::prepare(scope, cancel, slots)?;
        scope.visit_index(
            cancel,
            |event| match event {
                OriginalIndexEvent::Fact(fact) => fields.retain(fact, &mut visit),
                OriginalIndexEvent::EndContainer { ordinal, kind } => fields.end(ordinal, kind),
            },
            observe,
        )?;
        for (index, end) in fields.ends.iter().enumerate() {
            fields.check_cancel()?;
            if end.is_none() {
                return Err(ExportAccountingError::UnfilledLootValue {
                    ordinal: u64::try_from(index)
                        .map_err(|_| ExportAccountingError::CounterOverflow)?,
                }
                .into());
            }
        }
        Ok(fields)
    }

    fn prepare(
        scope: &'scope OriginalRecordScope<'read, 'source>,
        cancel: Option<&'scope CancelToken>,
        slots: Option<usize>,
    ) -> Result<Self, CatalogError> {
        let empty = || Self {
            scope,
            cancel,
            facts: Vec::new(),
            ends: Vec::new(),
            values: HashMap::new(),
            structures: HashMap::new(),
            first_fields: RefCell::new(HashMap::new()),
        };
        let mut fields = empty();
        if let Some(count) = slots {
            fields.check_cancel()?;
            // A refused hint leaves the walk free to grow incrementally.
            if fields.facts.try_reserve_exact(count).is_err()
                || fields.ends.try_reserve_exact(count).is_err()
                || fields.values.try_reserve(count).is_err()
            {
                return Ok(empty());
            }
        }
        Ok(fields)
    }

    fn retain(
        &mut self,
        fact: OriginalValueFact<'scope, 'read, 'source>,
        visit: &mut impl FnMut(&OriginalValueFact<'scope, 'read, 'source>) -> Result<(), CatalogError>,
    ) -> Result<(), CatalogError> {
        if !std::ptr::eq(fact.scope(), self.scope) {
            return Err(SourceEvidenceError::ForeignEvidence.into());
        }
        let index =
            usize::try_from(fact.ordinal()).map_err(|_| ExportAccountingError::CounterOverflow)?;
        let value = std::ptr::from_ref(fact.value()).cast::<()>();
        if index != self.facts.len()
            || self
                .child_value(fact.parent_ordinal(), fact.edge())
                .is_none_or(|original| !std::ptr::eq(original, fact.value()))
        {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        let Entry::Vacant(entry) = self.values.entry(value) else {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        };
        entry.insert(index);
        let end = if matches!(fact.value(), Value::Struct(_) | Value::Array(_)) {
            None
        } else {
            Some(
                NonZeroUsize::MIN
                    .checked_add(index)
                    .ok_or(ExportAccountingError::CounterOverflow)?,
            )
        };
        self.retain_structure(&fact, index)?;
        visit(&fact)?;
        self.facts.push(fact);
        self.ends.push(end);
        Ok(())
    }

    fn retain_structure(
        &mut self,
        fact: &OriginalValueFact<'scope, 'read, 'source>,
        index: usize,
    ) -> Result<(), CatalogError> {
        if let Value::Struct(source) = fact.value()
            && self
                .structures
                .insert(std::ptr::from_ref(source), index)
                .is_some()
        {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        Ok(())
    }

    pub(crate) fn check_cancel(&self) -> Result<(), CatalogError> {
        if self.cancel.is_some_and(CancelToken::is_cancelled) {
            return Err(CatalogError::Cancelled);
        }
        Ok(())
    }

    pub(crate) fn fact(
        &self,
        value: &Value<'_>,
    ) -> Result<&OriginalValueFact<'scope, 'read, 'source>, CatalogError> {
        self.check_cancel()?;
        let index = self
            .values
            .get(&std::ptr::from_ref(value).cast::<()>())
            .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
        let fact = self
            .facts
            .get(*index)
            .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
        if !std::ptr::addr_eq(fact.value(), value) {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        Ok(fact)
    }

    pub(crate) fn child(
        &self,
        parent: Option<u64>,
        edge: OriginalValueEdge,
    ) -> Result<&OriginalValueFact<'scope, 'read, 'source>, CatalogError> {
        self.check_cancel()?;
        let value = self
            .child_value(parent, edge)
            .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
        let fact = self.fact(value)?;
        if fact.parent_ordinal() != parent || fact.edge() != edge {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        Ok(fact)
    }

    fn child_value(
        &self,
        parent: Option<u64>,
        edge: OriginalValueEdge,
    ) -> Option<&'read Value<'source>> {
        let owner = match parent {
            Some(ordinal) => Some(self.facts.get(usize::try_from(ordinal).ok()?)?.value()),
            None => None,
        };
        match edge {
            OriginalValueEdge::Field { ordinal } => {
                let source = match owner {
                    Some(Value::Struct(source)) => source,
                    None => self.root(),
                    _ => return None,
                };
                source
                    .fields()
                    .get(usize::try_from(ordinal).ok()?)
                    .map(Field::value)
            }
            OriginalValueEdge::Element { ordinal } => {
                let Some(Value::Array(values)) = owner else {
                    return None;
                };
                values.get(usize::try_from(ordinal).ok()?)
            }
        }
    }
}

#[path = "original_component_selection.rs"]
mod component_selection;
pub(crate) use component_selection::OriginalArraySelection;
#[path = "original_flow_inventory.rs"]
mod inventory;

#[cfg(test)]
#[path = "original_flow_fields_tests.rs"]
mod tests;

#[path = "original_field_survey.rs"]
mod survey;
#[path = "original_flow_target.rs"]
mod target;

#[path = "original_flow_items.rs"]
mod access;

#[path = "original_flow_path.rs"]
mod path;

#[path = "original_flow_declarations.rs"]
mod declarations;

#[path = "original_flow_error_capture.rs"]
mod error_capture;

#[path = "original_missing_field.rs"]
mod missing_field;
pub(crate) use missing_field::OriginalMissingField;
