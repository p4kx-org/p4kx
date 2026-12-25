// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::fmt;
use std::num::{NonZeroU32, NonZeroU64};

use crate::dos_timestamp::DosTimestamp;
use crate::encryption_declarations::EncryptionDeclarations;
use crate::entry_record_format::EntryRecordFormat;
use crate::metadata_range::{MetadataRange, ZipRecordCoordinates};
use crate::zip_header_metadata::ZipHeaderMetadata;

/// Read-only source metadata from the Entry's directory record.
#[derive(Clone, PartialEq, Eq)]
pub struct EntryMetadata {
    dos_timestamp: DosTimestamp,
    // Positions are one-based so recovery can represent an unknown position without a separate tag.
    directory_position: Option<NonZeroU64>,
    raw_compression_method: u16,
    header: RecordHeader,
    encryption: EncryptionDeclarations,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RecordHeader {
    ZipCentralDirectory {
        words: ZipHeaderMetadata,
        coordinates: ZipRecordCoordinates,
    },
    P4kV2(MetadataRange),
}

#[must_use]
const fn ordinal(position: Option<NonZeroU64>) -> Option<u64> {
    match position {
        Some(position) => Some(position.get() - 1),
        None => None,
    }
}

impl fmt::Debug for RecordHeader {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZipCentralDirectory { words, .. } => formatter
                .debug_tuple("ZipCentralDirectory")
                .field(words)
                .finish(),
            Self::P4kV2(_) => formatter.write_str("P4kV2"),
        }
    }
}

impl fmt::Debug for EntryMetadata {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("EntryMetadata")
            .field("dos_timestamp", &self.dos_timestamp)
            .field(
                "original_directory_ordinal",
                &ordinal(self.directory_position),
            )
            .field("raw_compression_method", &self.raw_compression_method)
            .field("header", &self.header)
            .field("record", &self.record_range())
            .field("encryption", &self.encryption)
            .field("zip_local_flags", &self.zip_local_flags_offset())
            .finish()
    }
}

impl EntryMetadata {
    #[must_use]
    pub(crate) const fn from_zip(
        dos_timestamp: DosTimestamp,
        raw_compression_method: u16,
        directory_position: Option<NonZeroU64>,
        header: ZipHeaderMetadata,
        coordinates: ZipRecordCoordinates,
        encryption: EncryptionDeclarations,
    ) -> Self {
        Self {
            dos_timestamp,
            directory_position,
            raw_compression_method,
            header: RecordHeader::ZipCentralDirectory {
                words: header,
                coordinates,
            },
            encryption,
        }
    }

    #[must_use]
    pub(crate) const fn from_v2(
        dos_timestamp: DosTimestamp,
        raw_compression_method: u16,
        directory_position: NonZeroU64,
        encryption: u16,
        encryption_offset: u64,
        record: MetadataRange,
    ) -> Self {
        Self {
            dos_timestamp,
            directory_position: Some(directory_position),
            raw_compression_method,
            header: RecordHeader::P4kV2(record),
            encryption: EncryptionDeclarations::v2(encryption_offset, encryption),
        }
    }

    /// Returns both stored DOS words; zero values remain present.
    #[must_use]
    pub const fn dos_timestamp(&self) -> DosTimestamp {
        self.dos_timestamp
    }

    /// Returns original directory-record coordinates, without a raw-retention claim.
    #[must_use]
    pub const fn record_range(&self) -> MetadataRange {
        match self.header {
            RecordHeader::ZipCentralDirectory { coordinates, .. } => coordinates.record_range(),
            RecordHeader::P4kV2(record) => record,
        }
    }

    /// Returns the physical directory-record format supplying these facts.
    #[must_use]
    pub const fn record_format(&self) -> EntryRecordFormat {
        match self.header {
            RecordHeader::ZipCentralDirectory { .. } => EntryRecordFormat::ZipCentralDirectory,
            RecordHeader::P4kV2(_) => EntryRecordFormat::P4kV2,
        }
    }

    /// Returns the original zero-based directory position, unavailable for recovery-scanned records.
    /// The position precedes container folder removal and admitted-Entry reindexing.
    #[must_use]
    pub const fn original_directory_ordinal(&self) -> Option<u64> {
        ordinal(self.directory_position)
    }

    /// Returns the complete source method word, independently of decoder selection.
    #[must_use]
    pub const fn raw_compression_method(&self) -> u16 {
        self.raw_compression_method
    }

    /// Returns original ZIP header words, absent for a v2 fixed record.
    #[must_use]
    pub const fn zip_header(&self) -> Option<&ZipHeaderMetadata> {
        match &self.header {
            RecordHeader::ZipCentralDirectory { words, .. } => Some(words),
            RecordHeader::P4kV2(_) => None,
        }
    }

    /// Returns the local zero flag word's offset for a matched standard ZIP member.
    ///
    /// The offset is relative to the owning container. The central flags are in the ZIP header.
    #[must_use]
    pub fn zip_local_flags_offset(&self) -> Option<u64> {
        match self.header {
            RecordHeader::ZipCentralDirectory { coordinates, .. } => coordinates
                .local_flags
                .map(|offset| u64::from(offset.get())),
            RecordHeader::P4kV2(_) => None,
        }
    }

    pub(crate) const fn retain_zip_flags_offset(&mut self, offset: NonZeroU32) {
        if let RecordHeader::ZipCentralDirectory { coordinates, .. } = &mut self.header {
            coordinates.local_flags = Some(offset);
        }
    }

    /// Returns every stored CIG or v2 declaration independently of decoder selection.
    #[must_use]
    pub const fn encryption_declarations(&self) -> &EncryptionDeclarations {
        &self.encryption
    }

    /// Returns the stored v2 encryption word, absent for a ZIP directory record.
    #[must_use]
    pub const fn raw_v2_encryption_word(&self) -> Option<u16> {
        match self.header {
            RecordHeader::ZipCentralDirectory { .. } => None,
            RecordHeader::P4kV2(_) => self.encryption.raw_v2_word(),
        }
    }
}
