// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Exact comparisons for marker-only arenas within a single source inventory.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::mem::{self, Discriminant};

use p4kx_extraction::{EvidenceMode, ProvenanceMode, SourceValueState, SourcedValue};

use crate::resource_number::ResourceNumber;

use super::{
    CatalogGuid, SourceDataType, SourceField, SourceNode, SourcePayload, SourceText, SourceValueRef,
};

#[derive(PartialEq, Eq, Hash)]
struct Marker {
    state: Discriminant<SourceValueState>,
    evidence: EvidenceMode,
    encrypted: Option<bool>,
    complete: bool,
}

fn marker<T>(cell: &SourcedValue<T>) -> Option<Marker> {
    let origin = cell.origin();
    if origin.provenance_mode() != ProvenanceMode::MarkersOnly
        || cell.state() == SourceValueState::Unreadable
    {
        return None;
    }
    Some(Marker {
        state: mem::discriminant(&cell.state()),
        evidence: origin.evidence_mode(),
        encrypted: origin.contains_encrypted_source(),
        complete: origin.source_set_complete(),
    })
}

#[derive(PartialEq, Eq, Hash)]
struct Field<'source> {
    name_marker: Marker,
    name: &'source str,
    data_type: (Marker, Discriminant<SourceDataType>),
    is_array: (Marker, bool),
    target: (Marker, u16),
    index: u64,
}

fn field<'source>(input: &SourceField<'source>) -> Option<Field<'source>> {
    let declaration = input.declaration();
    let data_type = declaration.data_type();
    let is_array = declaration.is_array();
    let target = declaration.target();
    Some(Field {
        name_marker: marker(input.name())?,
        name: input.name().value().copied()?,
        data_type: (marker(data_type)?, mem::discriminant(data_type.value()?)),
        is_array: (marker(is_array)?, *is_array.value()?),
        target: (marker(target)?, *target.value()?),
        index: input.value().value_index(),
    })
}

const MAX_ENTRIES: usize = 256;
const MAX_TEXT_BYTES: usize = 64 * 1024;

/// Bounds hashing and the subsequent exact comparison between cancellation checks.
struct Candidate {
    hash: DefaultHasher,
    remaining_entries: usize,
    remaining_text_bytes: usize,
}

impl Default for Candidate {
    fn default() -> Self {
        Self {
            hash: DefaultHasher::new(),
            remaining_entries: MAX_ENTRIES,
            remaining_text_bytes: MAX_TEXT_BYTES,
        }
    }
}

impl Candidate {
    fn count(&mut self, len: usize) -> Option<()> {
        self.remaining_entries = self.remaining_entries.checked_sub(len)?;
        len.hash(&mut self.hash);
        Some(())
    }

    fn fields(&mut self, fields: &[SourceField<'_>]) -> Option<()> {
        self.count(fields.len())?;
        for item in fields {
            let view = field(item)?;
            self.remaining_text_bytes = self.remaining_text_bytes.checked_sub(view.name.len())?;
            view.hash(&mut self.hash);
        }
        Some(())
    }

    fn content(&mut self, content: &Content<'_>) -> Option<()> {
        let bytes = match content {
            Content::Struct(_, name) | Content::Enum(name) => name.len(),
            Content::String(text) | Content::Locale(text) => match text {
                Text::Public(value) | Text::GameText(value) => value.len(),
            },
            _ => 0,
        };
        self.remaining_text_bytes = self.remaining_text_bytes.checked_sub(bytes)?;
        content.hash(&mut self.hash);
        Some(())
    }
}

/// Returns a lookup key only for bounded, marker-only field lists.
pub(super) fn fields_key(fields: &[SourceField<'_>]) -> Option<u64> {
    let mut candidate = Candidate::default();
    candidate.fields(fields)?;
    Some(candidate.hash.finish())
}

#[must_use]
pub(super) fn same_fields(left: &[SourceField<'_>], right: &[SourceField<'_>]) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .all(|(a, b)| field(a).is_some_and(|first| Some(first) == field(b)))
}

#[derive(PartialEq, Eq, Hash)]
enum Content<'source> {
    Empty,
    Struct(Marker, &'source str),
    Array,
    Boolean(bool),
    Int8(i8),
    Int16(i16),
    Int32(i32),
    Int64(i64),
    UInt8(u8),
    UInt16(u16),
    UInt32(u32),
    UInt64(u64),
    Single(u32, Option<u32>),
    Double(u64, Option<u64>),
    String(Text<'source>),
    Locale(Text<'source>),
    Enum(&'source str),
    Guid(CatalogGuid),
}

#[derive(PartialEq, Eq, Hash)]
enum Text<'source> {
    Public(&'source str),
    GameText(&'source str),
}

const fn text<'source>(input: &SourceText<'source>) -> Text<'source> {
    match input {
        SourceText::Public { .. } => Text::Public(input.as_str()),
        SourceText::GameText { .. } => Text::GameText(input.as_str()),
    }
}

fn number(input: &ResourceNumber) -> Content<'_> {
    match input {
        ResourceNumber::Int8 { value } => Content::Int8(*value),
        ResourceNumber::Int16 { value } => Content::Int16(*value),
        ResourceNumber::Int32 { value } => Content::Int32(*value),
        ResourceNumber::Int64 { value } => Content::Int64(value.get()),
        ResourceNumber::UInt8 { value } => Content::UInt8(*value),
        ResourceNumber::UInt16 { value } => Content::UInt16(*value),
        ResourceNumber::UInt32 { value } => Content::UInt32(*value),
        ResourceNumber::UInt64 { value } => Content::UInt64(value.get()),
        ResourceNumber::Single(value) => {
            Content::Single(value.raw_bits(), value.finite().map(f32::to_bits))
        }
        ResourceNumber::Double(value) => {
            Content::Double(value.raw_bits(), value.finite().map(f64::to_bits))
        }
    }
}

struct Node<'arena> {
    marker: Marker,
    content: Content<'arena>,
    fields: &'arena [SourceField<'arena>],
    elements: &'arena [SourceValueRef],
}

fn node<'arena>(input: &'arena SourceNode<'_>) -> Option<Node<'arena>> {
    if input.original_error().is_some() {
        return None;
    }
    let marker_state = marker(input.value())?;
    let mut members: &[SourceField<'_>] = &[];
    let mut links: &[SourceValueRef] = &[];
    let content = match input.value().value() {
        None => Content::Empty,
        Some(SourcePayload::Struct {
            source_type,
            fields,
        }) => {
            members = fields.as_slice();
            Content::Struct(marker(source_type)?, source_type.value().copied()?)
        }
        Some(SourcePayload::Array { elements }) => {
            links = elements.as_slice();
            Content::Array
        }
        Some(SourcePayload::Boolean { value }) => Content::Boolean(*value),
        Some(SourcePayload::Number { value }) => number(value),
        Some(SourcePayload::String { value }) => Content::String(text(value)),
        Some(SourcePayload::Locale { value }) => Content::Locale(text(value)),
        Some(SourcePayload::Enum { value }) => Content::Enum(value),
        Some(SourcePayload::Guid { value }) => Content::Guid(*value),
        Some(SourcePayload::RecordReference { .. } | SourcePayload::WeakReference { .. }) => {
            return None;
        }
    };
    Some(Node {
        marker: marker_state,
        content,
        fields: members,
        elements: links,
    })
}

/// Returns a lookup key only for bounded, marker-only node lists.
pub(super) fn nodes_key(nodes: &[SourceNode<'_>]) -> Option<u64> {
    let mut candidate = Candidate::default();
    candidate.count(nodes.len())?;
    for item in nodes {
        let view = node(item)?;
        view.marker.hash(&mut candidate.hash);
        candidate.content(&view.content)?;
        if matches!(view.content, Content::Struct(..)) {
            candidate.fields(view.fields)?;
        }
        if matches!(view.content, Content::Array) {
            candidate.count(view.elements.len())?;
            for link in view.elements {
                link.value_index().hash(&mut candidate.hash);
            }
        }
    }
    Some(candidate.hash.finish())
}

#[must_use]
pub(super) fn same_nodes(left: &[SourceNode<'_>], right: &[SourceNode<'_>]) -> bool {
    left.len() == right.len()
        && left.iter().zip(right).all(|(a, b)| {
            let (Some(first), Some(second)) = (node(a), node(b)) else {
                return false;
            };
            first.marker == second.marker
                && first.content == second.content
                && same_fields(first.fields, second.fields)
                && first
                    .elements
                    .iter()
                    .map(|link| link.value_index())
                    .eq(second.elements.iter().map(|link| link.value_index()))
        })
}

#[cfg(test)]
#[path = "source_equivalence_tests.rs"]
mod tests;
