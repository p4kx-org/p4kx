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

#[cfg(test)]
mod tests {
    use p4kx_extraction::{DecimalU64, SourceUses, SourceValue};

    use super::{AuthoredField, AuthoredMembers};
    use crate::source_value_catalog::{
        SourceArenaOutput, SourceDataType, SourceDeclaration, SourceField, SourceNode,
        SourcePayload, SourceValueRef,
    };

    fn arena(indices: &[u64]) -> SourceArenaOutput<'static> {
        let sources = SourceUses::new();
        SourceArenaOutput {
            fields: indices
                .iter()
                .map(|&index| SourceField {
                    name: sources.value(SourceValue::Present("enabled"), &[], true),
                    declaration: SourceDeclaration {
                        data_type: sources.value(
                            SourceValue::Present(SourceDataType::Bool),
                            &[],
                            true,
                        ),
                        is_array: sources.value(SourceValue::Present(false), &[], true),
                        target: sources.value(SourceValue::Present(0), &[], true),
                    },
                    value: SourceValueRef {
                        value_index: DecimalU64::new(index),
                    },
                })
                .collect::<Vec<_>>()
                .into(),
            values: vec![SourceNode {
                value: sources.value(
                    SourceValue::Present(SourcePayload::Boolean { value: true }),
                    &[],
                    true,
                ),
                original_error: None,
            }]
            .into(),
        }
    }

    fn enabled<'a>(arena: &'a SourceArenaOutput<'static>) -> AuthoredField<'a, 'static, bool> {
        AuthoredMembers::roots(arena).read("enabled", |payload| match payload {
            SourcePayload::Boolean { value } => Some(*value),
            _ => None,
        })
    }

    fn assert_no_evidence(field: AuthoredField<'_, '_, bool>) {
        assert!(field.node().is_none());
        assert!(field.source_state().is_none());
        assert!(field.contains_encrypted_source().is_none());
        assert!(field.into_value().is_none());
    }

    #[test]
    fn duplicate_names_are_ambiguous_even_when_they_reference_the_same_node() {
        let single = arena(&[0]);
        let unique = enabled(&single);
        assert_eq!(unique.into_value(), Some(true));
        assert_eq!(unique.contains_encrypted_source(), Some(false));

        let duplicate = arena(&[0, 0]);
        let field = enabled(&duplicate);
        assert!(matches!(field, AuthoredField::Ambiguous));
        assert_no_evidence(field);
    }

    #[test]
    fn out_of_bounds_reference_preserves_the_missing_node_state() {
        let dangling = arena(&[1]);
        let field = enabled(&dangling);
        assert!(matches!(field, AuthoredField::MissingNode));
        assert_no_evidence(field);
    }
}
