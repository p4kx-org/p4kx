// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::fmt;

use crate::decode::DecodeOutcome;
use crate::{Archive, ChangeKind, Encoding, Entry, TextDiff};

/// Why an Entry pair has no line diff.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NotText {
    /// A side holds a NUL byte, or UTF-16 that does not decode, so it is binary.
    Binary,
    /// A side, or the XML converted from it, is larger than
    /// [`MAX_DIFF_LEN`](crate::MAX_DIFF_LEN) or has more than
    /// [`MAX_DIFF_LINES`](crate::MAX_DIFF_LINES) lines.
    TooLarge,
}

/// What the line diff of an Entry pair holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiffBody {
    /// Both sides are text; a missing side is empty.
    Text(TextDiff),
    /// A side is not diffable line by line.
    NotText(NotText),
}

#[derive(Clone, Copy)]
pub(crate) struct LineInput<'a> {
    pub(crate) archive: &'a Archive,
    pub(crate) entry: Option<&'a Entry>,
    pub(crate) outcome: Option<DecodeOutcome>,
}

impl LineInput<'_> {
    const fn encoding(self) -> Option<Encoding> {
        match self.outcome {
            Some(DecodeOutcome::Text(encoding)) => Some(encoding),
            _ => None,
        }
    }
}

/// A line comparison without a source assessment or a report writer.
#[derive(Clone)]
pub struct LineDiffValues<'a> {
    pub(crate) old: LineInput<'a>,
    pub(crate) new: LineInput<'a>,
    pub(crate) body: DiffBody,
}

impl fmt::Debug for LineDiffValues<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("LineDiff")
            .field("old", &self.old.entry)
            .field("new", &self.new.entry)
            .field("old_encoding", &self.old_encoding())
            .field("new_encoding", &self.new_encoding())
            .field("body", &self.body)
            .finish()
    }
}

impl PartialEq for LineDiffValues<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.old.entry == other.old.entry
            && self.new.entry == other.new.entry
            && self.old_encoding() == other.old_encoding()
            && self.new_encoding() == other.new_encoding()
            && self.body == other.body
    }
}

impl Eq for LineDiffValues<'_> {}

impl<'a> LineDiffValues<'a> {
    /// Returns the Entry path as the new side stores it, or as the old side does for a removed
    /// Entry.
    #[must_use]
    pub fn path(&self) -> &'a str {
        self.new.entry.or(self.old.entry).map_or("", Entry::path)
    }

    /// Returns the change in size or checksum, or `None` for an unchanged Entry.
    #[must_use]
    pub fn kind(&self) -> Option<ChangeKind> {
        match (self.old.entry, self.new.entry) {
            (Some(old), Some(new)) => (old.uncompressed_size() != new.uncompressed_size()
                || old.checksum() != new.checksum())
            .then_some(ChangeKind::Changed),
            (Some(_), None) => Some(ChangeKind::Removed),
            (None, _) => Some(ChangeKind::Added),
        }
    }

    /// Returns the Entry of the old side, `None` when it was added.
    #[must_use]
    pub const fn old_entry(&self) -> Option<&'a Entry> {
        self.old.entry
    }

    /// Returns the Entry of the new side, `None` when it was removed.
    #[must_use]
    pub const fn new_entry(&self) -> Option<&'a Entry> {
        self.new.entry
    }

    /// Returns how the old side was read, `None` when it is missing or not text.
    #[must_use]
    pub const fn old_encoding(&self) -> Option<Encoding> {
        self.old.encoding()
    }

    /// Returns how the new side was read, `None` when it is missing or not text.
    #[must_use]
    pub const fn new_encoding(&self) -> Option<Encoding> {
        self.new.encoding()
    }

    /// Returns the hunks, or why there are none.
    #[must_use]
    pub const fn body(&self) -> &DiffBody {
        &self.body
    }

    /// Returns the hunks, or why there are none, owned.
    #[must_use]
    pub fn into_body(self) -> DiffBody {
        self.body
    }

    /// Returns whether the Entry was added, removed or changed in size, checksum or text.
    #[must_use]
    pub fn has_differences(&self) -> bool {
        self.kind().is_some()
            || matches!(&self.body, DiffBody::Text(text) if text.has_differences())
    }
}
