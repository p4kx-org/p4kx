// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use crate::source_use::SourceUseRef;

/// A lookup key that needs a registered handle only when creating a use.
pub(crate) enum UseKey<'scratch> {
    Borrowed(&'scratch str),
    Owned(String),
    Full { text: String, location_start: usize },
    Ordinal(SourceUseRef),
}

impl UseKey<'_> {
    #[must_use]
    pub(crate) const fn full_start(&self) -> Option<usize> {
        match self {
            Self::Full { location_start, .. } => Some(*location_start),
            _ => None,
        }
    }

    #[must_use]
    pub(crate) const fn is_compact_coordinate(&self) -> bool {
        matches!(self, Self::Borrowed(_) | Self::Owned(_))
    }

    #[must_use]
    pub(crate) fn as_str(&self) -> &str {
        match self {
            Self::Borrowed(text) => text,
            Self::Owned(text) | Self::Full { text, .. } => text,
            Self::Ordinal(id) => id.as_str(),
        }
    }

    #[must_use]
    pub(crate) fn into_registered(self) -> SourceUseRef {
        match self {
            Self::Borrowed(text) => SourceUseRef::from_registered(text.into()),
            Self::Owned(text) | Self::Full { text, .. } => SourceUseRef::registered(text),
            Self::Ordinal(id) => id,
        }
    }
}
