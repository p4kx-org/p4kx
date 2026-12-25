// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::ops::Range;

use p4kx_extraction::{CancelToken, DecimalU64, SourceUses, Value};
use schemars::JsonSchema;
use serde::Serialize;

use crate::catalog_read::original::{
    OriginalContainerKind, OriginalFlowFields, OriginalRecordScope, OriginalValueEdge,
    OriginalValueEvent, OriginalValueFact, OriginalValueSite,
};
use crate::schema_fields::every_field_required;
use crate::{CatalogError, ExportAccountingError};

use super::{ArenaSlice, SourceField, SourceNode, SourceValueRef};
use super::{field_read, scalar_read};

use super::container::SourceContainer;

struct ReservedValue<'source> {
    ordinal: u64,
    value: Option<SourceNode<'source>>,
}

/// One owner-local value inventory assembled only from the original walk's events.
#[derive(Default)]
struct SourceArena<'source> {
    fields: Vec<SourceField<'source>>,
    values: Vec<ReservedValue<'source>>,
    open: Vec<SourceContainer<'source>>,
    next_ordinal: u64,
    selected_root: Option<u64>,
}

/// The complete root fields and flat values of one physical original owner.
#[derive(Debug, Serialize, JsonSchema)]
#[schemars(transform = every_field_required)]
pub struct SourceArenaOutput<'source> {
    #[serde(rename = "roots")]
    #[schemars(with = "Vec<SourceField<'source>>")]
    pub(crate) fields: ArenaSlice<SourceField<'source>>,
    #[schemars(with = "Vec<SourceNode<'source>>")]
    pub(crate) values: ArenaSlice<SourceNode<'source>>,
}

impl<'source> SourceArenaOutput<'source> {
    /// Borrows the ordered original root fields.
    #[must_use]
    pub fn roots(&self) -> &[SourceField<'source>] {
        &self.fields
    }

    /// Borrows all owner-local occurrences in their stored order.
    #[must_use]
    pub fn values(&self) -> &[SourceNode<'source>] {
        &self.values
    }

    /// Resolves a link originating in this owner's arena.
    #[must_use]
    pub fn value(&self, reference: SourceValueRef) -> Option<&SourceNode<'source>> {
        self.values
            .get(usize::try_from(reference.value_index()).ok()?)
    }
}
/// Retains one actual Record's complete ordered source inventory.
pub(crate) fn read<'scope, 'read, 'source>(
    scope: &'scope OriginalRecordScope<'read, 'source>,
    cancel: Option<&'scope CancelToken>,
    mut scalar: impl FnMut(&OriginalValueSite<'_, 'scope, 'read, 'source>),
) -> Result<SourceArenaOutput<'source>, CatalogError> {
    let mut arena = SourceArena::default();
    let mut walk = scope.walk(cancel);
    while let Some(event) = walk.next_event()? {
        arena.event(&event, scope.sources(), &mut scalar)?;
    }
    arena.finish()
}

/// One source arena and the actual facts that emitted it.
pub(crate) struct IndexedSourceArena<'scope, 'read, 'source> {
    pub(crate) facts: OriginalFlowFields<'scope, 'read, 'source>,
    pub(crate) source: SourceArenaOutput<'source>,
}

/// Retains the source arena and its typed fact index from one original walk.
pub(crate) fn read_indexed<'scope, 'read, 'source>(
    scope: &'scope OriginalRecordScope<'read, 'source>,
    cancel: Option<&'scope CancelToken>,
    mut scalar: impl FnMut(&OriginalValueSite<'_, 'scope, 'read, 'source>),
) -> Result<IndexedSourceArena<'scope, 'read, 'source>, CatalogError> {
    let mut arena = SourceArena::default();
    let facts = OriginalFlowFields::read_observed(scope, cancel, |event| {
        arena.event(event, scope.sources(), &mut scalar)
    })?;
    Ok(IndexedSourceArena {
        facts,
        source: arena.finish()?,
    })
}

/// Assembles a whole owner arena from the indexed facts without rendering field paths.
pub(crate) fn read_indexed_values<'scope, 'read, 'source>(
    scope: &'scope OriginalRecordScope<'read, 'source>,
    cancel: Option<&'scope CancelToken>,
) -> Result<IndexedSourceArena<'scope, 'read, 'source>, CatalogError> {
    let mut arena = SourceArena::default();
    let sources = scope.sources();
    let facts = OriginalFlowFields::read_facts(scope, cancel, |fact| {
        arena.close_to_parent(fact.parent_ordinal(), sources)?;
        arena.visit(fact, sources, || Ok(()))
    })?;
    arena.close_to_parent(None, sources)?;
    Ok(IndexedSourceArena {
        facts,
        source: arena.finish()?,
    })
}

/// Retains one original field's complete value subtree with arena-local links.
pub(crate) fn read_subtree<'scope, 'read, 'source>(
    fields: &OriginalFlowFields<'scope, 'read, 'source>,
    root: &OriginalValueFact<'scope, 'read, 'source>,
    retain: impl FnMut(&OriginalValueFact<'scope, 'read, 'source>) -> Result<(), CatalogError>,
) -> Result<SourceArenaOutput<'source>, CatalogError> {
    let span = fields.span(root)?;
    if !matches!(root.edge(), OriginalValueEdge::Field { .. }) {
        return Err(ExportAccountingError::ConflictingSourceDatum.into());
    }
    let mut arena = SourceArena::with_capacity(1, span.len());
    read_member(fields, root, span, &mut arena, retain)?;
    arena.finish()
}

/// Retains the original Struct fields outside the consumed original occurrences.
pub(crate) fn read_members<'scope, 'read, 'source>(
    fields: &OriginalFlowFields<'scope, 'read, 'source>,
    owner: Option<&OriginalValueFact<'scope, 'read, 'source>>,
    consumed: &[u64],
    mut retain: impl FnMut(&OriginalValueFact<'scope, 'read, 'source>) -> Result<(), CatalogError>,
) -> Result<SourceArenaOutput<'source>, CatalogError> {
    let (span, members) = match owner {
        Some(owner) => {
            let Value::Struct(source) = owner.value() else {
                return Err(ExportAccountingError::ConflictingSourceDatum.into());
            };
            let mut span = fields.span(owner)?;
            span.start = span
                .start
                .checked_add(1)
                .ok_or(ExportAccountingError::CounterOverflow)?;
            (span, source.fields().len())
        }
        None => (0..fields.facts().len(), fields.root().fields().len()),
    };
    let owner_ordinal = owner.map(OriginalValueFact::ordinal);
    let mut next = span.start;
    if !span.is_empty() {
        fields.check_cancel()?;
    }
    let mut arena = SourceArena::for_members(fields, owner_ordinal, members, span.len(), consumed)?;
    while next < span.end {
        fields.check_cancel()?;
        let member = fields
            .facts()
            .get(next)
            .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
        let member_span = fields.span(member)?;
        if member.parent_ordinal() != owner_ordinal
            || !matches!(member.edge(), OriginalValueEdge::Field { .. })
            || member_span.start != next
            || member_span.end > span.end
        {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        next = member_span.end;
        if !consumed.contains(&member.ordinal()) {
            read_member(fields, member, member_span, &mut arena, &mut retain)?;
        }
    }
    arena.finish()
}

fn read_member<'scope, 'read, 'source>(
    fields: &OriginalFlowFields<'scope, 'read, 'source>,
    member: &OriginalValueFact<'scope, 'read, 'source>,
    span: Range<usize>,
    arena: &mut SourceArena<'source>,
    mut retain: impl FnMut(&OriginalValueFact<'scope, 'read, 'source>) -> Result<(), CatalogError>,
) -> Result<(), CatalogError> {
    arena.next_ordinal = member.ordinal();
    arena.selected_root = Some(member.ordinal());
    let facts = fields
        .facts()
        .get(span)
        .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
    for fact in facts {
        fields.check_cancel()?;
        arena.close_to_parent(fact.parent_ordinal(), fields.sources())?;
        arena.visit(fact, fields.sources(), || retain(fact))?;
    }
    arena.close_to_parent(None, fields.sources())
}

impl<'source> SourceArena<'source> {
    fn for_members(
        fields: &OriginalFlowFields<'_, '_, 'source>,
        owner: Option<u64>,
        mut roots: usize,
        mut values: usize,
        mut consumed: &[u64],
    ) -> Result<Self, CatalogError> {
        while let Some((&ordinal, remaining)) = consumed.split_first() {
            consumed = remaining;
            if consumed.contains(&ordinal) {
                continue;
            }
            let Some(fact) = usize::try_from(ordinal)
                .ok()
                .and_then(|i| fields.facts().get(i))
            else {
                continue;
            };
            if fact.parent_ordinal() == owner
                && matches!(fact.edge(), OriginalValueEdge::Field { .. })
            {
                roots = roots
                    .checked_sub(1)
                    .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
                values = values
                    .checked_sub(fields.span(fact)?.len())
                    .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
            }
        }
        Ok(Self::with_capacity(roots, values))
    }

    fn with_capacity(roots: usize, values: usize) -> Self {
        let mut arena = Self::default();
        // A refused reservation leaves the walk free to grow incrementally.
        if arena.fields.try_reserve_exact(roots).is_err()
            || arena.values.try_reserve_exact(values).is_err()
        {
            return Self::default();
        }
        arena
    }

    fn event<'scope, 'read>(
        &mut self,
        event: &OriginalValueEvent<'_, 'scope, 'read, 'source>,
        sources: &SourceUses,
        scalar: &mut impl FnMut(&OriginalValueSite<'_, 'scope, 'read, 'source>),
    ) -> Result<(), CatalogError> {
        match event {
            OriginalValueEvent::Value(site) => self.visit(&site.fact(), sources, || {
                scalar(site);
                Ok(())
            }),
            OriginalValueEvent::EndContainer { ordinal, kind } => {
                self.close(*ordinal, *kind, sources)
            }
        }
    }

    fn close(
        &mut self,
        ordinal: u64,
        kind: OriginalContainerKind,
        sources: &SourceUses,
    ) -> Result<(), CatalogError> {
        let container = self
            .open
            .pop()
            .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
        if container.ordinal != ordinal {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        let index = container.index;
        let value = container.finish(kind, sources)?;
        let slot = self
            .values
            .get_mut(index)
            .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
        if slot.ordinal != ordinal || slot.value.is_some() {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        slot.value = Some(value);
        Ok(())
    }

    fn close_to_parent(
        &mut self,
        parent: Option<u64>,
        sources: &SourceUses,
    ) -> Result<(), CatalogError> {
        while let Some(container) = self.open.last() {
            if Some(container.ordinal) == parent {
                break;
            }
            self.close(container.ordinal, container.kind(), sources)?;
        }
        Ok(())
    }

    fn visit(
        &mut self,
        fact: &OriginalValueFact<'_, '_, 'source>,
        sources: &SourceUses,
        scalar: impl FnOnce() -> Result<(), CatalogError>,
    ) -> Result<(), CatalogError> {
        let root = self.selected_root == Some(fact.ordinal());
        let parent = self.open.last().map(|container| container.ordinal);
        if fact.ordinal() != self.next_ordinal || (!root && fact.parent_ordinal() != parent) {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        self.next_ordinal = self
            .next_ordinal
            .checked_add(1)
            .ok_or(ExportAccountingError::CounterOverflow)?;
        let index = self.values.len();
        let value_index =
            u64::try_from(index).map_err(|_| ExportAccountingError::CounterOverflow)?;
        let value = SourceValueRef {
            value_index: DecimalU64::new(value_index),
        };
        self.attach(fact, value, sources)?;
        if let Some(container) = SourceContainer::read(fact, index, sources)? {
            self.values.push(ReservedValue {
                ordinal: fact.ordinal(),
                value: None,
            });
            self.open.push(container);
        } else {
            scalar()?;
            self.values.push(ReservedValue {
                ordinal: fact.ordinal(),
                value: Some(scalar_read::read(fact, sources)?),
            });
        }
        Ok(())
    }

    fn attach(
        &mut self,
        fact: &OriginalValueFact<'_, '_, 'source>,
        value: SourceValueRef,
        sources: &SourceUses,
    ) -> Result<(), CatalogError> {
        let field = match fact.edge() {
            OriginalValueEdge::Field { .. } => Some(field_read::read(fact, value, sources)?),
            OriginalValueEdge::Element { .. } => None,
        };
        if let Some(parent) = self.open.last_mut() {
            return parent.push(fact.edge(), value, field);
        }
        let ordinal = u64::try_from(self.fields.len()).ok();
        match (fact.edge(), field) {
            (OriginalValueEdge::Field { ordinal: original }, Some(field))
                if self.selected_root == Some(fact.ordinal()) || ordinal == Some(original) =>
            {
                self.fields.push(field);
            }
            _ => return Err(ExportAccountingError::ConflictingSourceDatum.into()),
        }
        Ok(())
    }

    fn finish(self) -> Result<SourceArenaOutput<'source>, CatalogError> {
        if let Some(container) = self.open.first() {
            return Err(ExportAccountingError::UnfilledLootValue {
                ordinal: container.ordinal,
            }
            .into());
        }
        let values = self
            .values
            .into_iter()
            .map(|reserved| {
                reserved.value.ok_or_else(|| {
                    CatalogError::from(ExportAccountingError::UnfilledLootValue {
                        ordinal: reserved.ordinal,
                    })
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(SourceArenaOutput {
            fields: self.fields.into(),
            values: values.into(),
        })
    }
}
