// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::num::NonZeroU32;

use crate::format_error::FormatError;

/// A checked half-open range relative to its immediately owning Archive source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MetadataRange {
    offset: u64,
    len: u64,
}

/// The checked ZIP directory record and any matching local flag word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ZipRecordCoordinates {
    offset: u64,
    len: NonZeroU32,
    pub(crate) local_flags: Option<NonZeroU32>,
}

impl ZipRecordCoordinates {
    #[must_use]
    pub(crate) const fn record_range(self) -> MetadataRange {
        MetadataRange {
            offset: self.offset,
            len: self.len.get() as u64,
        }
    }
}

impl MetadataRange {
    pub(crate) fn available_prefix(
        offset: u64,
        declared_len: u64,
        source_len: u64,
    ) -> Option<Self> {
        let left = source_len.checked_sub(offset)?;
        Some(Self {
            offset,
            len: left.min(declared_len),
        })
    }

    pub(crate) fn checked(offset: u64, len: u64, source_len: u64) -> Result<Self, FormatError> {
        if offset.checked_add(len).is_none_or(|end| end > source_len) {
            return Err(FormatError::corrupt(
                offset,
                "metadata range exceeds its owning source",
            ));
        }
        Ok(Self { offset, len })
    }

    pub(crate) fn zip_coordinates(self) -> Result<ZipRecordCoordinates, FormatError> {
        // A ZIP record has a fixed header and three u16-sized variable fields.
        let len = u32::try_from(self.len)
            .ok()
            .and_then(NonZeroU32::new)
            .ok_or_else(|| FormatError::corrupt(self.offset, "invalid ZIP record length"))?;
        Ok(ZipRecordCoordinates {
            offset: self.offset,
            len,
            local_flags: None,
        })
    }

    /// Returns the owning-source offset, without a backing-file coordinate conversion.
    #[must_use]
    pub const fn offset(self) -> u64 {
        self.offset
    }

    /// Returns the checked range length.
    #[must_use]
    pub const fn len(self) -> u64 {
        self.len
    }

    /// Returns whether the declared range contains no bytes.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.len == 0
    }

    pub(crate) const fn end(self) -> u64 {
        self.offset + self.len
    }
}
