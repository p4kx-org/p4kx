// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::num::NonZeroU32;

use crate::dos_timestamp::DosTimestamp;
use crate::encryption_declarations::EncryptionDeclarations;
use crate::entry_record_format::EntryRecordFormat;
use crate::metadata_range::MetadataRange;
use crate::zip_header_metadata::ZipHeaderMetadata;

/// Read-only source metadata from the Entry's directory record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryMetadata {
    dos_timestamp: DosTimestamp,
    original_directory_ordinal: Option<u64>,
    raw_compression_method: u16,
    header: RecordHeader,
    record: MetadataRange,
    encryption: EncryptionDeclarations,
    zip_local_flags: Option<NonZeroU32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RecordHeader {
    ZipCentralDirectory(ZipHeaderMetadata),
    P4kV2,
}

impl EntryMetadata {
    pub(crate) const fn from_zip(
        dos_timestamp: DosTimestamp,
        raw_compression_method: u16,
        original_directory_ordinal: Option<u64>,
        header: ZipHeaderMetadata,
        record: MetadataRange,
        encryption: EncryptionDeclarations,
    ) -> Self {
        Self {
            dos_timestamp,
            original_directory_ordinal,
            raw_compression_method,
            header: RecordHeader::ZipCentralDirectory(header),
            record,
            encryption,
            zip_local_flags: None,
        }
    }

    pub(crate) const fn from_v2(
        dos_timestamp: DosTimestamp,
        raw_compression_method: u16,
        original_directory_ordinal: u64,
        encryption: u16,
        encryption_offset: u64,
        record: MetadataRange,
    ) -> Self {
        Self {
            dos_timestamp,
            original_directory_ordinal: Some(original_directory_ordinal),
            raw_compression_method,
            header: RecordHeader::P4kV2,
            record,
            encryption: EncryptionDeclarations::v2(encryption_offset, encryption),
            zip_local_flags: None,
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
        self.record
    }

    /// Returns the physical directory-record format supplying these facts.
    #[must_use]
    pub const fn record_format(&self) -> EntryRecordFormat {
        match self.header {
            RecordHeader::ZipCentralDirectory(_) => EntryRecordFormat::ZipCentralDirectory,
            RecordHeader::P4kV2 => EntryRecordFormat::P4kV2,
        }
    }

    /// Returns the original zero-based directory position, unavailable for recovery-scanned records.
    /// The position precedes container folder removal and admitted-Entry reindexing.
    #[must_use]
    pub const fn original_directory_ordinal(&self) -> Option<u64> {
        self.original_directory_ordinal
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
            RecordHeader::ZipCentralDirectory(header) => Some(header),
            RecordHeader::P4kV2 => None,
        }
    }

    /// Returns the local zero flag word's offset for a matched standard ZIP member.
    ///
    /// The offset is relative to the owning container. The central flags are in the ZIP header.
    #[must_use]
    pub fn zip_local_flags_offset(&self) -> Option<u64> {
        self.zip_local_flags.map(|offset| u64::from(offset.get()))
    }

    pub(crate) const fn retain_zip_flags_offset(&mut self, offset: NonZeroU32) {
        self.zip_local_flags = Some(offset);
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
            RecordHeader::ZipCentralDirectory(_) => None,
            RecordHeader::P4kV2 => self.encryption.raw_v2_word(),
        }
    }
}
