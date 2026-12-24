// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::io::{self, Read};

use p4kx_extraction::{Archive, ArchiveError, Entry, EntryOrigin, ObservedEntry, PathIndex};
use p4kx_extraction::{PathIndexBuildError, PathIndexError};
use thiserror::Error;

use crate::archive_member_selection;

/// A physical SOC input with its verified payload or the original read failure.
#[derive(Debug)]
pub struct SocArchiveMember {
    origin: EntryOrigin,
    payload: Result<Vec<u8>, SocMemberError>,
}

impl SocArchiveMember {
    /// Reads and verifies an admitted SOC source member.
    ///
    /// # Errors
    /// Returns a capture error when reading cannot continue.
    pub fn read(
        archive: &Archive,
        entry: &Entry,
        check: impl FnMut() -> Result<(), super::SocCaptureError>,
    ) -> Result<Self, super::SocCaptureError> {
        let (origin, payload) =
            Self::read_with_origin(archive, entry, |member| member.snapshot(), check)?;
        Ok(Self { origin, payload })
    }

    /// Projects the admitted Entry before verifying its payload.
    ///
    /// # Errors
    /// Returns a capture error for foreign Entries or interrupted reads.
    /// The inner result preserves the original member's open or decoding error.
    pub fn read_with_origin<T>(
        archive: &Archive,
        entry: &Entry,
        project: impl FnOnce(ObservedEntry<'_>) -> T,
        check: impl FnMut() -> Result<(), super::SocCaptureError>,
    ) -> Result<(T, Result<Vec<u8>, SocMemberError>), super::SocCaptureError> {
        let member = archive
            .observed_entry(entry)
            .ok_or(super::SocCaptureError::Origin)?;
        let origin = project(member);
        let payload = read_payload(archive, entry, check)?;
        Ok((origin, payload))
    }

    /// Returns the admitted original Entry and containing context.
    #[must_use]
    pub const fn origin(&self) -> &EntryOrigin {
        &self.origin
    }

    /// Returns the verified bytes, or the failure at the admitted input.
    ///
    /// # Errors
    /// Returns the Archive decoder or byte-read error.
    pub fn payload(&self) -> Result<&[u8], &SocMemberError> {
        self.payload.as_deref()
    }
    /// Returns the observed physical Entry and its original payload or read failure.
    pub fn into_parts(self) -> (EntryOrigin, Result<Vec<u8>, SocMemberError>) {
        (self.origin, self.payload)
    }
}

/// The reason an admitted SOC payload could not be read.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum SocMemberError {
    /// The Archive could not open the selected Entry.
    #[error(transparent)]
    Open(#[from] ArchiveError),
    /// Reading the complete decoded payload failed.
    #[error(transparent)]
    Read(#[from] io::Error),
}

fn read_payload(
    archive: &Archive,
    entry: &Entry,
    mut check: impl FnMut() -> Result<(), super::SocCaptureError>,
) -> Result<Result<Vec<u8>, SocMemberError>, super::SocCaptureError> {
    let mut reader = match archive.open_entry_verified(entry) {
        Ok(reader) => reader.reject_overlong(),
        Err(error) => return Ok(Err(error.into())),
    };
    let mut bytes = Vec::new();
    let mut buffer = [0; 16 * 1024];
    loop {
        check()?;
        match reader.read(&mut buffer) {
            Ok(0) => return Ok(Ok(bytes)),
            Ok(count) => {
                bytes.try_reserve(count)?;
                bytes.extend_from_slice(
                    buffer
                        .get(..count)
                        .ok_or(super::SocCaptureError::ReadWidth)?,
                );
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Ok(Err(error.into())),
        }
    }
}

pub(super) fn origin(
    archive: &Archive,
    entry: &Entry,
) -> Result<EntryOrigin, super::SocCaptureError> {
    archive
        .entry_origin(entry)
        .ok_or(super::SocCaptureError::Origin)
}

pub(super) fn select<'archive>(
    index: &PathIndex<'archive>,
    paths: impl IntoIterator<Item = impl AsRef<str>>,
    check: impl FnMut() -> Result<(), super::SocCaptureError>,
) -> Result<Vec<&'archive Entry>, super::SocCaptureError> {
    archive_member_selection::first_matching(index, paths, check).map_err(path_error)
}

pub(super) fn path_error(
    error: PathIndexBuildError<super::SocCaptureError>,
) -> super::SocCaptureError {
    match error {
        PathIndexBuildError::Interrupted(error) => error,
        PathIndexBuildError::Index(error) => super::SocCaptureError::Index(error),
        _ => super::SocCaptureError::Index(PathIndexError::SourceMismatch),
    }
}
