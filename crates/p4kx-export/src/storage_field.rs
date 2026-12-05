// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::SourcedValue;
use serde::Serialize;

/// A derived storage value with the encryption marker of its contributing inputs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StorageField<T> {
    value: T,
    pub(super) marker: Marker,
}

impl<T: Copy> StorageField<T> {
    /// Returns the measurement or comparison.
    #[must_use]
    pub const fn value(&self) -> T {
        self.value
    }

    /// Reports encrypted input, proven plain input, or unknown origin.
    #[must_use]
    pub const fn contains_encrypted_source(&self) -> Option<bool> {
        self.marker.contains_encrypted_source
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Marker {
    contains_encrypted_source: Option<bool>,
}

impl Marker {
    pub(super) const UNKNOWN: Self = Self::new(None);
    pub(super) const EMPTY: Self = Self::new(Some(false));

    pub(super) const fn new(contains_encrypted_source: Option<bool>) -> Self {
        Self {
            contains_encrypted_source,
        }
    }

    pub(super) fn of<T>(field: &SourcedValue<T>) -> Self {
        Self::new(field.origin().contains_encrypted_source())
    }

    pub(super) const fn combine(self, other: Self) -> Self {
        match (
            self.contains_encrypted_source,
            other.contains_encrypted_source,
        ) {
            (Some(true), _) | (_, Some(true)) => Self::new(Some(true)),
            (Some(false), Some(false)) => Self::EMPTY,
            _ => Self::UNKNOWN,
        }
    }

    pub(super) const fn bind<T>(self, value: T) -> StorageField<T> {
        StorageField {
            value,
            marker: self,
        }
    }
}
