// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::fmt;

use p4kx_cryxml::Document;
use p4kx_extraction::EvidenceMode;
use rayon::prelude::*;

use crate::cryxml_lines::{self, CryXmlLines};
use crate::decode::{Decoded, Encoding, LoadedEntry, load};
use crate::line_diff_values::LineInput;
use crate::path_key::eq_normalised;
use crate::{
    Archive, CancelToken, ChangeKind, DiffBody, Entry, LineDiffError, LineDiffValues, NotText,
    TextDiff,
};

/// The line diff of one Entry between an old and a new Archive.
#[derive(Clone)]
pub struct LineDiff<'a> {
    values: LineDiffValues<'a>,
    cryxml_lines: [CryXmlLines; 2],
}

impl fmt::Debug for LineDiff<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.values.fmt(formatter)
    }
}

impl PartialEq for LineDiff<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.values == other.values
    }
}

impl Eq for LineDiff<'_> {}

impl<'a> LineDiff<'a> {
    pub(crate) const fn original_inputs(&self) -> [LineInput<'a>; 2] {
        [self.values.old, self.values.new]
    }

    pub(crate) const fn cryxml_lines(&self) -> &[CryXmlLines; 2] {
        &self.cryxml_lines
    }

    /// Borrows the compared values independently of their source evidence.
    #[must_use]
    pub const fn values(&self) -> &LineDiffValues<'a> {
        &self.values
    }

    /// Returns the stored Entry path, preferring the new side.
    #[must_use]
    pub fn path(&self) -> &'a str {
        self.values.path()
    }

    /// Returns the change indicated by the central directory.
    #[must_use]
    pub fn kind(&self) -> Option<ChangeKind> {
        self.values.kind()
    }

    /// Returns the old Entry when present.
    #[must_use]
    pub const fn old_entry(&self) -> Option<&'a Entry> {
        self.values.old_entry()
    }

    /// Returns the new Entry when present.
    #[must_use]
    pub const fn new_entry(&self) -> Option<&'a Entry> {
        self.values.new_entry()
    }

    /// Returns the text encoding of the old side when available.
    #[must_use]
    pub const fn old_encoding(&self) -> Option<Encoding> {
        self.values.old_encoding()
    }

    /// Returns the text encoding of the new side when available.
    #[must_use]
    pub const fn new_encoding(&self) -> Option<Encoding> {
        self.values.new_encoding()
    }

    /// Borrows the hunks or the reason they are unavailable.
    #[must_use]
    pub const fn body(&self) -> &DiffBody {
        self.values.body()
    }

    /// Takes the hunks or the reason they are unavailable.
    #[must_use]
    pub fn into_body(self) -> DiffBody {
        self.values.into_body()
    }

    /// Returns whether the stored Entry or the decoded lines differ.
    #[must_use]
    pub fn has_differences(&self) -> bool {
        self.values.has_differences()
    }
}

/// Returns the line diff of the Entry at `path` between the `old` and the `new` Archive, with
/// `context` unchanged lines around each change.
///
/// The path matches with either separator and ignoring ASCII case. `CryXml` is converted to XML
/// first, UTF-16 text with a byte order mark is decoded strictly, and other text is compared byte
/// for byte; a side with a NUL byte, or UTF-16 that does not decode, is binary. A side larger than
/// [`MAX_DIFF_LEN`](crate::MAX_DIFF_LEN) or with more than
/// [`MAX_DIFF_LINES`](crate::MAX_DIFF_LINES) lines is too large. A missing side is diffed as empty
/// text. The patience diff falls back
/// to Myers where no line is unique; a region needing more than 1024 edits there, or any region
/// once a fixed work budget is spent, is shown as replaced as a whole, so the work stays bounded.
///
/// # Errors
///
/// Returns [`LineDiffError::UnknownEntry`] when neither Archive has the Entry, and another
/// [`LineDiffError`] when a side cannot be read or its `CryXml` is corrupt.
pub fn line_diff<'a>(
    old: &'a Archive,
    new: &'a Archive,
    path: &str,
    context: usize,
) -> Result<LineDiff<'a>, LineDiffError> {
    checked(old, new, path, context, None)
}

/// Returns the line diff of the Entry at `path` like [`line_diff`], stopping once `cancel` is
/// set: while a side is read or converted and between the steps.
///
/// # Errors
///
/// Returns [`LineDiffError::Cancelled`] once `cancel` is set, and otherwise the errors of
/// [`line_diff`].
pub fn line_diff_cancellable<'a>(
    old: &'a Archive,
    new: &'a Archive,
    path: &str,
    context: usize,
    cancel: &CancelToken,
) -> Result<LineDiff<'a>, LineDiffError> {
    checked(old, new, path, context, Some(cancel))
}

fn checked<'a>(
    old: &'a Archive,
    new: &'a Archive,
    path: &str,
    context: usize,
    cancel: Option<&CancelToken>,
) -> Result<LineDiff<'a>, LineDiffError> {
    let (values, cryxml_lines) = diff(old, new, path, context, EvidenceMode::Checked, cancel)?;
    Ok(LineDiff {
        values,
        cryxml_lines,
    })
}

/// Compares Entry lines without retaining or replaying `CryXml` documents for attribution.
///
/// # Errors
/// Returns the errors of [`line_diff`] or [`LineDiffError::Cancelled`] on cancellation.
pub fn line_diff_values<'a>(
    old: &'a Archive,
    new: &'a Archive,
    path: &str,
    context: usize,
    cancel: Option<&CancelToken>,
) -> Result<LineDiffValues<'a>, LineDiffError> {
    let (values, _) = diff(old, new, path, context, EvidenceMode::ValuesOnly, cancel)?;
    Ok(values)
}

fn diff<'a>(
    old: &'a Archive,
    new: &'a Archive,
    path: &str,
    context: usize,
    evidence: EvidenceMode,
    cancel: Option<&CancelToken>,
) -> Result<(LineDiffValues<'a>, [CryXmlLines; 2]), LineDiffError> {
    let check = || match cancel {
        Some(token) if token.is_cancelled() => Err(LineDiffError::Cancelled),
        _ => Ok(()),
    };
    check()?;
    let (old_entry, new_entry) = rayon::join(|| find(old, path), || find(new, path));
    if old_entry.is_none() && new_entry.is_none() {
        return Err(LineDiffError::UnknownEntry {
            path: path.to_owned(),
        });
    }
    let old_input = LineInput {
        archive: old,
        entry: old_entry,
        outcome: None,
    };
    let new_input = LineInput {
        archive: new,
        entry: new_entry,
        outcome: None,
    };
    let mut loaded = load_sides([old_input, new_input], cancel)?;
    let [old_loaded, new_loaded] = &mut loaded;
    let (old_side, new_side) = rayon::join(
        || decode_side(old_loaded, evidence, cancel),
        || decode_side(new_loaded, evidence, cancel),
    );
    let (old_side, new_side) = (old_side?, new_side?);
    check()?;
    let old = LineInput {
        outcome: old_side.as_ref().map(Decoded::outcome),
        ..old_input
    };
    let new = LineInput {
        outcome: new_side.as_ref().map(Decoded::outcome),
        ..new_input
    };
    let (body, cryxml_lines) = diff_text(old_side, new_side, context, cancel)?;
    check()?;
    Ok((LineDiffValues { old, new, body }, cryxml_lines))
}

fn load_sides<'archive>(
    inputs: [LineInput<'archive>; 2],
    cancel: Option<&CancelToken>,
) -> Result<[Option<LoadedEntry<'archive>>; 2], LineDiffError> {
    let [old, new] = inputs;
    let load_side = |side: LineInput<'archive>| {
        side.entry
            .map(|entry| load(side.archive, entry, cancel))
            .transpose()
    };
    let (old, new) = rayon::join(|| load_side(old), || load_side(new));
    let mut old = old?;
    let new = match new {
        Ok(new) => new,
        Err(error) => {
            drop(decode_side(&mut old, EvidenceMode::ValuesOnly, cancel)?);
            return Err(error);
        }
    };
    Ok([old, new])
}

fn decode_side<'raw>(
    loaded: &'raw mut Option<LoadedEntry<'_>>,
    evidence: EvidenceMode,
    cancel: Option<&CancelToken>,
) -> Result<Option<Decoded<'raw>>, LineDiffError> {
    loaded
        .as_mut()
        .map(|side| side.decode(evidence, cancel))
        .transpose()
}

fn diff_text(
    old: Option<Decoded<'_>>,
    new: Option<Decoded<'_>>,
    context: usize,
    cancel: Option<&CancelToken>,
) -> Result<(DiffBody, [CryXmlLines; 2]), LineDiffError> {
    let non_text = match (&old, &new) {
        (Some(Decoded::TooLarge(_)), _) | (_, Some(Decoded::TooLarge(_))) => {
            Some(NotText::TooLarge)
        }
        (Some(Decoded::Binary), _) | (_, Some(Decoded::Binary)) => Some(NotText::Binary),
        _ => None,
    };
    if let Some(reason) = non_text {
        return Ok((DiffBody::NotText(reason), Default::default()));
    }
    let (old_bytes, old_xml) = text_of(old);
    let (new_bytes, new_xml) = text_of(new);
    let text = TextDiff::new(old_bytes, new_bytes, context);
    let cryxml_lines = if old_xml.is_some() || new_xml.is_some() {
        cryxml_lines::capture(&text, [old_xml.as_deref(), new_xml.as_deref()], cancel)?
    } else {
        Default::default()
    };
    Ok((DiffBody::Text(text), cryxml_lines))
}

fn text_of(side: Option<Decoded<'_>>) -> (Vec<u8>, Option<Box<Document<'_>>>) {
    match side {
        Some(Decoded::Text(text)) => (text.bytes, text.cryxml),
        _ => (Vec::new(), None),
    }
}

fn find<'a>(archive: &'a Archive, path: &str) -> Option<&'a Entry> {
    archive
        .entries()
        .par_iter()
        .find_first(|entry| eq_normalised(entry.path(), path))
}
