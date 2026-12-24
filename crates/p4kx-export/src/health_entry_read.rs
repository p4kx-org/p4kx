// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::io::{self, Read};
use std::ops::Range;

use p4kx_assembly::LoadoutFileRead;
use p4kx_extraction::{
    Archive, ArchiveError, CancelToken, Entry, SourceLocation, SourceUse, SourceUseRole,
};

use super::health_entry_frame::EntryCapture;
use super::health_entry_receipt::EntryReceipt;
use crate::{CatalogError, ExportAccountingError};

use super::entry_selection_input::{EntrySelectionUse, SelectionSource};
use super::health_entry_selection::AuthoredEntryPath;

const READ_CHUNK_BYTES: usize = 8 * 1024;

/// A source read failure distinct from a fatal provenance-admission failure.
#[derive(Debug, thiserror::Error)]
pub(crate) enum EntryReadError {
    #[error("the file exceeds the read limit of {limit} bytes")]
    Limit { limit: u64 },
    #[error("the file cannot be opened: {0}")]
    Open(#[source] ArchiveError),
    #[error("the file cannot be read: {0}")]
    Read(#[source] io::Error),
}

/// Bytes paired privately to the exact Entry admitted before their actual read.
pub(crate) struct EntryRead {
    receipt: EntryReceipt,
    bytes: Vec<u8>,
    decoded_end_checked: bool,
}

#[derive(Clone, Copy)]
enum Integrity {
    Archive,
    Verified,
}

impl EntryRead {
    pub(crate) fn from_observed(
        capture: &EntryCapture<'_>,
        read: LoadoutFileRead,
    ) -> Result<Self, CatalogError> {
        let receipt = EntryReceipt::loadout(capture, &read)?;
        let bytes = read
            .into_result()
            .map_err(CatalogError::LoadoutSourceEvidence)?;
        receipt.attempted_payload()?;
        Ok(Self {
            receipt,
            bytes,
            decoded_end_checked: false,
        })
    }

    pub(crate) fn read(
        receipt: EntryReceipt,
        archive: &Archive,
        entry: &Entry,
        limit: u64,
    ) -> Result<Result<Self, EntryReadError>, CatalogError> {
        Self::read_with(
            receipt,
            archive,
            entry,
            Some(limit),
            None,
            Integrity::Archive,
        )
    }

    pub(crate) fn read_bounded_complete(
        receipt: EntryReceipt,
        archive: &Archive,
        entry: &Entry,
        limit: u64,
        cancel: Option<&CancelToken>,
    ) -> Result<Result<Self, EntryReadError>, CatalogError> {
        Self::read_bounded(receipt, archive, entry, limit, cancel, Integrity::Archive)
    }

    pub(crate) fn read_bounded_verified(
        receipt: EntryReceipt,
        archive: &Archive,
        entry: &Entry,
        limit: u64,
        cancel: Option<&CancelToken>,
    ) -> Result<Result<Self, EntryReadError>, CatalogError> {
        Self::read_bounded(receipt, archive, entry, limit, cancel, Integrity::Verified)
    }

    fn read_bounded(
        receipt: EntryReceipt,
        archive: &Archive,
        entry: &Entry,
        limit: u64,
        cancel: Option<&CancelToken>,
        integrity: Integrity,
    ) -> Result<Result<Self, EntryReadError>, CatalogError> {
        if entry.uncompressed_size() > limit {
            receipt.check_entry(archive, entry)?;
            if cancel.is_some_and(CancelToken::is_cancelled) {
                return Err(CatalogError::Cancelled);
            }
            return Ok(Err(EntryReadError::Limit { limit }));
        }
        Self::read_with(receipt, archive, entry, None, cancel, integrity)
    }

    pub(crate) fn read_all(
        receipt: EntryReceipt,
        archive: &Archive,
        entry: &Entry,
        cancel: Option<&CancelToken>,
    ) -> Result<Result<Self, EntryReadError>, CatalogError> {
        Self::read_with(receipt, archive, entry, None, cancel, Integrity::Archive)
    }

    pub(crate) fn read_verified(
        receipt: EntryReceipt,
        archive: &Archive,
        entry: &Entry,
        cancel: Option<&CancelToken>,
    ) -> Result<Result<Self, EntryReadError>, CatalogError> {
        Self::read_with(receipt, archive, entry, None, cancel, Integrity::Verified)
    }
    fn read_with(
        receipt: EntryReceipt,
        archive: &Archive,
        entry: &Entry,
        limit: Option<u64>,
        cancel: Option<&CancelToken>,
        integrity: Integrity,
    ) -> Result<Result<Self, EntryReadError>, CatalogError> {
        receipt.check_entry(archive, entry)?;
        if cancel.is_some_and(CancelToken::is_cancelled) {
            return Err(CatalogError::Cancelled);
        }
        if let Some(limit) = limit
            && entry.uncompressed_size() > limit
        {
            return Ok(Err(EntryReadError::Limit { limit }));
        }
        receipt.attempted_payload()?;
        #[cfg(test)]
        crate::catalog_queries::sdk_scope::Activity::ReadEntry(entry.index()).record();
        let opened = match integrity {
            Integrity::Archive => archive.open_entry(entry),
            Integrity::Verified => archive.open_entry_verified(entry),
        };
        let reader = match opened {
            Ok(reader) => reader,
            Err(error) => return Ok(Err(EntryReadError::Open(error))),
        };
        let mut bytes = Vec::new();
        let read = match limit {
            Some(limit) => reader
                .take(limit.saturating_add(1))
                .read_to_end(&mut bytes)
                .map(|_| ()),
            None => read_complete(
                reader.reject_overlong(),
                &mut bytes,
                entry.uncompressed_size(),
                cancel,
            )?,
        };
        if let Err(error) = read {
            return Ok(Err(EntryReadError::Read(error)));
        }
        if let Some(limit) = limit
            && !u64::try_from(bytes.len()).is_ok_and(|length| length <= limit)
        {
            return Ok(Err(EntryReadError::Limit { limit }));
        }
        Ok(Ok(Self {
            receipt,
            bytes,
            decoded_end_checked: limit.is_none(),
        }))
    }

    pub(crate) fn string_slot(
        &self,
        capture: &EntryCapture<'_>,
        offset: usize,
        value: &str,
    ) -> Result<AuthoredEntryPath, CatalogError> {
        self.receipt.check_frame(&capture.frame())?;
        let end = offset
            .checked_add(value.len())
            .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
        let original = self
            .bytes
            .get(offset..end)
            .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
        if !std::ptr::eq(original, value.as_bytes())
            || (offset > 0 && self.bytes.get(offset - 1) != Some(&0))
            || (end < self.bytes.len() && self.bytes.get(end) != Some(&0))
        {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        let entry = self.receipt.payload_entry()?;
        if !entry.collects_evidence() {
            entry.check_frame(capture.frame_handle())?;
            return AuthoredEntryPath::captured(capture, value, Vec::new());
        }
        let offset =
            u64::try_from(offset).map_err(|_| ExportAccountingError::ConflictingSourceDatum)?;
        let location = SourceLocation::Subresource {
            namespace: "shopSoc".to_owned(),
            indices: vec![offset],
            field: "string".to_owned(),
        };
        let payload = EntrySelectionUse::entry(
            SelectionSource::Entry(entry.clone()),
            location,
            SourceUseRole::Payload,
        );
        let conversion = payload.with_role(SourceUseRole::Conversion);
        AuthoredEntryPath::captured(capture, value, vec![payload, conversion])
    }

    /// Returns the payload evidence of a complete read with no decoded bytes.
    pub(crate) fn empty_payload(
        &self,
        capture: &EntryCapture<'_>,
    ) -> Result<Option<SourceUse>, CatalogError> {
        self.receipt.check_capture(capture)?;
        if !self.complete_bytes()?.is_empty() {
            return Ok(None);
        }
        self.receipt
            .payload_entry()?
            .payload_read(SourceUseRole::Conversion)
            .map(Some)
    }

    pub(crate) fn observe_payload_range(
        &self,
        capture: &EntryCapture<'_>,
        range: Range<u64>,
        namespace: &str,
        field: &str,
        role: SourceUseRole,
    ) -> Result<SourceUse, CatalogError> {
        self.receipt.check_capture(capture)?;
        let start = usize::try_from(range.start)
            .map_err(|_| ExportAccountingError::ConflictingSourceDatum)?;
        let end = usize::try_from(range.end)
            .map_err(|_| ExportAccountingError::ConflictingSourceDatum)?;
        self.complete_bytes()?
            .get(start..end)
            .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
        self.receipt.payload_entry()?.payload_at(
            SourceLocation::Subresource {
                namespace: namespace.to_owned(),
                indices: vec![range.start, range.end],
                field: field.to_owned(),
            },
            role,
        )
    }

    pub(crate) fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub(super) fn complete_bytes(&self) -> Result<&[u8], ExportAccountingError> {
        if !self.decoded_end_checked {
            return Err(ExportAccountingError::ConflictingSourceDatum);
        }
        Ok(&self.bytes)
    }

    pub(crate) const fn receipt(&self) -> &EntryReceipt {
        &self.receipt
    }
}

fn read_complete(
    mut reader: impl Read,
    bytes: &mut Vec<u8>,
    declared_size: u64,
    cancel: Option<&CancelToken>,
) -> Result<io::Result<()>, CatalogError> {
    let mut chunk = [0_u8; READ_CHUNK_BYTES];
    loop {
        if cancel.is_some_and(CancelToken::is_cancelled) {
            return Err(CatalogError::Cancelled);
        }
        let count = match reader.read(&mut chunk) {
            Ok(0) => return Ok(Ok(())),
            Ok(count) => count,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Ok(Err(error)),
        };
        let Some(data) = chunk.get(..count) else {
            return Ok(Err(io::Error::other("Entry reader exceeded its buffer")));
        };
        bytes
            .try_reserve(data.len())
            .map_err(|source| CatalogError::EntryPayloadAllocation {
                size: declared_size,
                source,
            })?;
        bytes.extend_from_slice(data);
    }
}
