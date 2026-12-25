// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

/// The on-disk directory record that supplies an Entry's metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum EntryRecordFormat {
    /// A ZIP central-directory record, including the P4K v1 layout.
    ZipCentralDirectory,
    /// A fixed P4K v2 directory record.
    P4kV2,
}

impl EntryRecordFormat {
    #[must_use]
    pub(crate) const fn installed_bytes(self, counter: u64) -> Option<u64> {
        match self {
            Self::ZipCentralDirectory => None,
            Self::P4kV2 => Some(counter),
        }
    }
}
