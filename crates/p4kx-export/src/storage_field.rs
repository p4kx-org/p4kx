// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{EvidenceMode, EvidenceStatus, SourcedValue};
use serde::ser::SerializeStruct;
use serde::{Serialize, Serializer};

/// A derived storage value with its contributing inputs' evidence mode.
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

    /// Distinguishes an unassessed input from a checked input of unknown origin.
    #[must_use]
    pub const fn evidence_mode(&self) -> EvidenceMode {
        match self.marker {
            Marker::Checked(_) => EvidenceMode::Checked,
            Marker::Unassessed => EvidenceMode::ValuesOnly,
        }
    }

    /// Reports encrypted input, proven plain input, or no conclusion.
    #[must_use]
    pub const fn contains_encrypted_source(&self) -> Option<bool> {
        match self.marker {
            Marker::Checked(value) => value,
            Marker::Unassessed => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Marker {
    Checked(Option<bool>),
    Unassessed,
}

impl Serialize for Marker {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut marker = serializer.serialize_struct("Marker", 1)?;
        match self {
            Self::Checked(value) => marker.serialize_field("containsEncryptedSource", value)?,
            Self::Unassessed => marker.serialize_field("evidence", &EvidenceStatus::Unassessed)?,
        }
        marker.end()
    }
}

impl Marker {
    pub(super) const UNKNOWN: Self = Self::new(None);
    pub(super) const EMPTY: Self = Self::new(Some(false));

    pub(super) const fn new(contains_encrypted_source: Option<bool>) -> Self {
        Self::Checked(contains_encrypted_source)
    }

    pub(super) fn of<T>(field: &SourcedValue<T>) -> Self {
        match field.origin().evidence_mode() {
            EvidenceMode::Checked => Self::Checked(field.origin().contains_encrypted_source()),
            EvidenceMode::ValuesOnly => Self::Unassessed,
        }
    }

    pub(super) const fn combine(self, other: Self) -> Self {
        match (self, other) {
            (Self::Unassessed, _) | (_, Self::Unassessed) => Self::Unassessed,
            (Self::Checked(Some(true)), _) | (_, Self::Checked(Some(true))) => {
                Self::Checked(Some(true))
            }
            (Self::EMPTY, Self::EMPTY) => Self::EMPTY,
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
