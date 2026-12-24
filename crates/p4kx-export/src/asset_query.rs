// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checked reads shared by selective material and placement queries.

use p4kx_assembly::{SocArchiveMember, SocCaptureError, SocMemberError};
use p4kx_extraction::cryxml::{SourceDocument, SourceElement, SourceReadError, SourceReadOptions};
use p4kx_extraction::model::SocContainerDescriptorError;
use p4kx_extraction::{Archive, ArchiveError, CancelToken, Entry, EntryOrigin, ObservedEntry};
use thiserror::Error;

use crate::CatalogError;
use crate::catalog_query_session;

/// A failure reading a selected authored XML asset or its dependencies.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum AssetReadError {
    /// The query was interrupted or a required Catalog input failed.
    #[error(transparent)]
    Catalog(#[from] CatalogError),
    /// The requested physical Entry does not exist.
    #[error("no Archive Entry at index {0}")]
    Entry(usize),
    /// The selected Entry is not a member of the requested family.
    #[error("unexpected asset path {0}")]
    Path(String),
    /// A nested Archive could not be opened.
    #[error(transparent)]
    Archive(#[from] ArchiveError),
    /// The selected Entry could not be verified.
    #[error("cannot read {path}")]
    Read {
        /// Physical member path.
        path: String,
        /// Original verification or decoding failure.
        #[source]
        source: SocMemberError,
    },
    /// A selected XML body exceeds the reader's size limit.
    #[error("XML Entry {0} exceeds the read limit")]
    Limit(String),
    /// XML parsing failed at the selected physical member.
    #[error("cannot parse {path}")]
    Xml {
        /// Physical member path.
        path: String,
        /// Original parser failure.
        #[source]
        source: SourceReadError,
    },
    /// An object container descriptor is malformed.
    #[error(transparent)]
    Descriptor(#[from] SocContainerDescriptorError),
    /// The named placement descriptor was absent or ambiguous.
    #[error("expected one named descriptor, found physical members {0:?}")]
    DescriptorSelection(Vec<usize>),
    /// An entity document or material has an unexpected root.
    #[error("unexpected XML root in {0}")]
    Root(String),
}

pub(super) fn verified_payload(
    archive: &Archive,
    entry: &Entry,
    cancel: Option<&CancelToken>,
) -> Result<(EntryOrigin, Vec<u8>), AssetReadError> {
    verified_payload_with(archive, entry, cancel, |member| member.snapshot())
}

pub(super) fn verified_payload_with<T>(
    archive: &Archive,
    entry: &Entry,
    cancel: Option<&CancelToken>,
    project: impl FnOnce(ObservedEntry<'_>) -> T,
) -> Result<(T, Vec<u8>), AssetReadError> {
    catalog_query_session::checkpoint(cancel)?;
    if entry.uncompressed_size() > crate::starmap_read::MAX_XML_LEN {
        return Err(AssetReadError::Limit(entry.path().to_owned()));
    }
    let (origin, bytes) = SocArchiveMember::read_with_origin(archive, entry, project, || {
        if cancel.is_some_and(CancelToken::is_cancelled) {
            Err(SocCaptureError::Cancelled)
        } else {
            Ok(())
        }
    })
    .map_err(|error| match error {
        SocCaptureError::Cancelled => CatalogError::Cancelled,
        other => CatalogError::from(other),
    })?;
    let bytes = bytes.map_err(|source| AssetReadError::Read {
        path: entry.path().to_owned(),
        source,
    })?;
    Ok((origin, bytes))
}

pub(super) fn children<'doc>(
    element: SourceElement<'doc>,
    name: &'static str,
) -> impl Iterator<Item = (usize, SourceElement<'doc>)> {
    element
        .elements()
        .enumerate()
        .filter(move |(_, child)| child.namespace().is_none() && child.name() == name)
}

pub(super) fn values(element: SourceElement<'_>, name: &str) -> Vec<String> {
    element
        .attributes()
        .filter(|attribute| attribute.namespace().is_none() && attribute.name() == name)
        .map(|attribute| attribute.value().to_owned())
        .collect()
}

pub(super) fn document<'a>(
    entry: &Entry,
    bytes: &'a [u8],
    root: &str,
) -> Result<SourceDocument<'a>, AssetReadError> {
    let document =
        SourceDocument::parse(bytes, SourceReadOptions::default()).map_err(|source| {
            AssetReadError::Xml {
                path: entry.path().to_owned(),
                source,
            }
        })?;
    if document.root().namespace().is_some() || document.root().name() != root {
        return Err(AssetReadError::Root(entry.path().to_owned()));
    }
    Ok(document)
}

pub(super) fn selected<'a>(
    archive: &'a Archive,
    index: usize,
    extension: &str,
) -> Result<&'a Entry, AssetReadError> {
    let entry = archive
        .entries()
        .get(index)
        .ok_or(AssetReadError::Entry(index))?;
    if !entry
        .path()
        .rsplit_once('.')
        .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case(extension))
    {
        return Err(AssetReadError::Path(entry.path().to_owned()));
    }
    Ok(entry)
}

#[cfg(test)]
#[path = "asset_query_tests.rs"]
mod tests;
