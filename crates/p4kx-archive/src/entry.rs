// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::fmt;

use crate::{Checksum, Compression, EntryMetadata};

/// Where the stored data of an Entry begins.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DataStart {
    /// At the end of the local header at this offset, as in the v1 layout.
    LocalHeader(u64),
    /// At this offset, without a local header, as in the v2 layout.
    Direct(u64),
}

/// The directory CRC of decoded data, independent of the stored-byte digest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EntryCrc {
    Crc32c(u32),
    Crc32(u32),
}

/// One file inside an Archive, as described by the central directory.
#[derive(Clone, PartialEq, Eq)]
pub struct Entry {
    pub(crate) metadata: EntryMetadata,
    pub(crate) path: Box<str>,
    pub(crate) compressed_size: u64,
    pub(crate) uncompressed_size: u64,
    pub(crate) checksum: EntryCrc,
    pub(crate) sha256: Option<[u8; 32]>,
    pub(crate) data_offset: u64,
    pub(crate) index: u32,
    pub(crate) encrypted: bool,
    pub(crate) v2_installed_bytes: u64,
}

impl fmt::Debug for Entry {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let zip = self.metadata.zip_header().is_some();
        let installed = self
            .metadata
            .record_format()
            .installed_bytes(self.v2_installed_bytes);
        formatter
            .debug_struct("Entry")
            .field("metadata", &self.metadata)
            .field("path", &self.path)
            .field("compressed_size", &self.compressed_size)
            .field("uncompressed_size", &self.uncompressed_size)
            .field("checksum", &self.checksum)
            .field("sha256", &self.sha256)
            .field("sha256_checked", &zip)
            .field("data_offset", &self.data_offset)
            .field("compression", &self.compression())
            .field("index", &self.index)
            .field("encrypted", &self.encrypted)
            .field("local_header", &zip)
            .field("installed_bytes", &installed)
            .finish()
    }
}

impl Entry {
    /// Returns read-only source facts from this Entry's directory record.
    #[must_use]
    pub const fn metadata(&self) -> &EntryMetadata {
        &self.metadata
    }

    /// Returns the source installed-byte counter, or none when the layout provides none.
    /// This counter does not verify payload integrity.
    #[must_use]
    pub const fn installed_bytes(&self) -> Option<u64> {
        self.metadata
            .record_format()
            .installed_bytes(self.v2_installed_bytes)
    }

    /// Returns where the stored data begins.
    #[must_use]
    pub(crate) const fn data(&self) -> DataStart {
        if self.metadata.zip_header().is_some() {
            DataStart::LocalHeader(self.data_offset)
        } else {
            DataStart::Direct(self.data_offset)
        }
    }

    /// Returns the position of the Entry in [`Archive::entries`](crate::Archive::entries) of the
    /// Archive or container it was read from.
    #[must_use]
    pub const fn index(&self) -> usize {
        self.index as usize
    }

    /// Returns whether container admission removes this empty directory Entry.
    #[must_use]
    pub(crate) fn is_empty_folder(&self) -> bool {
        self.path.ends_with(['\\', '/']) && self.uncompressed_size == 0
    }

    /// Returns the Entry path within the Archive. Container paths use backslashes.
    #[must_use]
    pub fn path(&self) -> &str {
        &self.path
    }

    /// Returns the size of the Entry's data in the Archive.
    #[must_use]
    pub const fn compressed_size(&self) -> u64 {
        self.compressed_size
    }

    /// Returns the size of the Entry's data after decompression.
    #[must_use]
    pub const fn uncompressed_size(&self) -> u64 {
        self.uncompressed_size
    }

    /// Returns the checksum of the Entry's data after decryption and decompression.
    #[must_use]
    pub const fn checksum(&self) -> Checksum {
        match self.checksum {
            EntryCrc::Crc32c(value) => Checksum::Crc32c(value),
            EntryCrc::Crc32(value) => Checksum::Crc32(value),
        }
    }

    /// Returns the CRC-32C (Castagnoli) checksum of the Entry's data after decryption and
    /// decompression, or `None` when its directory states another checksum, as the plain ZIP CRC-32
    /// of containers.
    #[must_use]
    pub const fn crc32c(&self) -> Option<u32> {
        match self.checksum {
            EntryCrc::Crc32c(value) => Some(value),
            EntryCrc::Crc32(_) => None,
        }
    }

    /// Returns the SHA-256 the directory states for the Entry's data as stored in the Archive,
    /// before decryption and decompression, or `None` when it states none. A v2 record's digest is
    /// returned but not verified, because its layout is unconfirmed.
    #[must_use]
    pub const fn sha256(&self) -> Option<[u8; 32]> {
        self.sha256
    }

    /// Returns whether a verified read checks [`Entry::sha256`] against the stored bytes, which
    /// it does for the v1 layout only.
    #[must_use]
    pub const fn is_sha256_verified(&self) -> bool {
        self.sha256_for_verification().is_some()
    }

    /// Returns the stored-byte digest when its directory layout defines verification.
    #[must_use]
    pub(crate) const fn sha256_for_verification(&self) -> Option<[u8; 32]> {
        if self.metadata.zip_header().is_some() {
            self.sha256
        } else {
            None
        }
    }

    /// Returns the compression method.
    #[must_use]
    pub const fn compression(&self) -> Compression {
        Compression::from_method(self.metadata.raw_compression_method())
    }

    /// Returns whether the Entry's data is encrypted.
    #[must_use]
    pub const fn is_encrypted(&self) -> bool {
        self.encrypted
    }
}

/// Interprets the directory CRC words as plain ZIP CRC-32.
pub(crate) fn use_zip_crc(entries: &mut [Entry]) {
    for entry in entries {
        if let EntryCrc::Crc32c(value) = entry.checksum {
            entry.checksum = EntryCrc::Crc32(value);
        }
    }
}

/// Returns the digest in `bytes` when it is 32 bytes long and not all zero, which is how a
/// directory without a stored SHA-256 reads.
pub(crate) fn stated_sha256(bytes: &[u8]) -> Option<[u8; 32]> {
    let digest = <[u8; 32]>::try_from(bytes).ok()?;
    digest.iter().any(|&byte| byte != 0).then_some(digest)
}
