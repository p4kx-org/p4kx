// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Typed views of original occurrences in one source arena.

use p4kx_extraction::SourceValueState;

use super::{SourceArenaOutput, SourceField, SourceNode, SourcePayload, SourceValueRef};

/// A typed reading of one original field or array occurrence.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub enum AuthoredField<'row, 'source, T> {
    /// No declaration or no slot at this ordinal.
    Missing,
    /// More than one field carries the requested name.
    Ambiguous,
    /// The occurrence does not resolve in this owner's arena.
    MissingNode,
    /// The original state and optional decoder error explain the missing value.
    Unavailable(&'row SourceNode<'source>),
    /// The original value has a different representation.
    Unexpected(&'row SourceNode<'source>),
    /// The typed value and its original evidence.
    Present {
        /// The exact occurrence in the declaration.
        node: &'row SourceNode<'source>,
        /// The decoded value without inference.
        value: T,
    },
}

impl<'row, 'source, T> AuthoredField<'row, 'source, T> {
    /// Borrows the original state, marker and evidence when a unique node exists.
    #[must_use]
    pub const fn node(&self) -> Option<&'row SourceNode<'source>> {
        match self {
            Self::Present { node, .. } | Self::Unavailable(node) | Self::Unexpected(node) => {
                Some(*node)
            }
            Self::Missing | Self::Ambiguous | Self::MissingNode => None,
        }
    }

    /// Returns the captured state of a unique occurrence, including explicit null and read errors.
    #[must_use]
    pub fn source_state(&self) -> Option<SourceValueState> {
        self.node().map(|node| node.value().state())
    }

    /// Returns the encryption marker of the original occurrence when known.
    #[must_use]
    pub fn contains_encrypted_source(&self) -> Option<bool> {
        self.node()
            .and_then(|node| node.value().origin().contains_encrypted_source())
    }

    /// Returns the typed value when present.
    #[must_use]
    pub fn into_value(self) -> Option<T> {
        match self {
            Self::Present { value, .. } => Some(value),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct AuthoredMembers<'row, 'source> {
    pub(crate) arena: &'row SourceArenaOutput<'source>,
    pub(crate) fields: &'row [SourceField<'source>],
}

impl<'row, 'source> AuthoredMembers<'row, 'source> {
    pub(crate) fn roots(arena: &'row SourceArenaOutput<'source>) -> Self {
        Self {
            arena,
            fields: arena.roots(),
        }
    }

    pub(crate) fn read<T>(
        self,
        name: &str,
        decode: impl FnOnce(&'row SourcePayload<'source>) -> Option<T>,
    ) -> AuthoredField<'row, 'source, T> {
        let mut matching = self
            .fields
            .iter()
            .filter(|field| field.name().value().copied() == Some(name));
        let Some(field) = matching.next() else {
            return AuthoredField::Missing;
        };
        if matching.next().is_some() {
            return AuthoredField::Ambiguous;
        }
        read_node(self.arena, field.value(), decode)
    }
}

pub(crate) fn read_node<'row, 'source, T>(
    arena: &'row SourceArenaOutput<'source>,
    reference: SourceValueRef,
    decode: impl FnOnce(&'row SourcePayload<'source>) -> Option<T>,
) -> AuthoredField<'row, 'source, T> {
    let Some(node) = arena.value(reference) else {
        return AuthoredField::MissingNode;
    };
    let Some(payload) = node.value().value() else {
        return AuthoredField::Unavailable(node);
    };
    decode(payload).map_or(AuthoredField::Unexpected(node), |value| {
        AuthoredField::Present { node, value }
    })
}
