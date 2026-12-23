// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::fmt;
use std::ops::Range;

use thiserror::Error;

use crate::needle_scan::{self, NeedleScan};

/// The text to search for is empty.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("the text to search for is empty")]
pub struct EmptyNeedle;

/// A text searched for as a substring, ignoring case.
///
/// Case is folded with Unicode lower-casing, character by character, and the final sigma `ς` is
/// folded to `σ`, so `GLADI` finds `AEGS_Gladius` and `STRASSE` does not find `Straße`. A needle
/// may end inside the expansion of a character: `i` finds `İ`. Searching a whole string allocates
/// nothing; text that is ASCII on both sides takes a byte loop.
#[derive(Clone, PartialEq, Eq)]
pub struct Needle {
    folded: Vec<char>,
    ascii: Option<Box<[u8]>>,
    prefix: Vec<usize>,
}

impl fmt::Debug for Needle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Needle")
            .field("folded", &self.folded)
            .field("ascii", &self.ascii)
            .finish_non_exhaustive()
    }
}

impl Needle {
    /// Creates the needle for `text`.
    ///
    /// # Errors
    ///
    /// Returns [`EmptyNeedle`] when `text` is empty.
    pub fn new(text: &str) -> Result<Self, EmptyNeedle> {
        if text.is_empty() {
            return Err(EmptyNeedle);
        }
        let ascii = text
            .is_ascii()
            .then(|| text.bytes().map(|byte| byte.to_ascii_lowercase()).collect());
        let folded: Vec<_> = text.chars().flat_map(fold).collect();
        let prefix = needle_scan::prefix(&folded);
        Ok(Self {
            folded,
            ascii,
            prefix,
        })
    }

    /// Returns the byte range of the first occurrence in `haystack`, or `None`.
    #[must_use]
    pub fn find(&self, haystack: &str) -> Option<Range<usize>> {
        match &self.ascii {
            Some(needle) if matches_start(haystack.as_bytes(), needle) => Some(0..needle.len()),
            Some(needle) if haystack.is_ascii() => find_after_start(haystack.as_bytes(), needle),
            _ => self.find_folded(haystack),
        }
    }

    /// Returns whether `haystack` holds the text.
    #[must_use]
    pub fn is_in(&self, haystack: &str) -> bool {
        self.find(haystack).is_some()
    }

    pub(crate) fn scanner(&self) -> NeedleScan<'_> {
        NeedleScan::new(&self.folded, &self.prefix)
    }

    pub(crate) const fn folded_len(&self) -> usize {
        self.folded.len()
    }

    fn find_folded(&self, haystack: &str) -> Option<Range<usize>> {
        let first = *self.folded.first()?;
        haystack.char_indices().find_map(|(start, c)| {
            if fold(c).next() != Some(first) {
                return None;
            }
            self.ends_at(haystack, start).map(|end| start..end)
        })
    }

    fn ends_at(&self, haystack: &str, start: usize) -> Option<usize> {
        let mut wanted = self.folded.iter();
        let mut end = start;
        for c in haystack.get(start..)?.chars() {
            end += c.len_utf8();
            for lower in fold(c) {
                match wanted.next() {
                    Some(&expected) if expected == lower => {}
                    Some(_) => return None,
                    None => return Some(end),
                }
            }
            if wanted.as_slice().is_empty() {
                return Some(end);
            }
        }
        None
    }
}

pub(crate) fn fold(c: char) -> impl Iterator<Item = char> {
    c.to_lowercase()
        .map(|lower| if lower == '\u{3c2}' { '\u{3c3}' } else { lower })
}

/// Returns the first byte range matching a nonempty pattern with ASCII case folded.
/// Empty patterns return `None`. Non-ASCII bytes must match exactly.
#[must_use]
pub fn find_ascii_case_insensitive(haystack: &[u8], needle: &[u8]) -> Option<Range<usize>> {
    if matches_start(haystack, needle) {
        return Some(0..needle.len());
    }
    find_after_start(haystack, needle)
}

fn matches_start(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty()
        && haystack
            .get(..needle.len())
            .is_some_and(|initial| initial.eq_ignore_ascii_case(needle))
}

fn find_after_start(haystack: &[u8], needle: &[u8]) -> Option<Range<usize>> {
    let first = needle.first()?;
    let initial = haystack.get(..needle.len())?;
    // A common leading byte makes a poor filter for candidate positions.
    let offset = if initial.iter().any(|byte| byte.eq_ignore_ascii_case(first)) {
        needle.len() - 1
    } else {
        0
    };
    let candidate = *needle.get(offset)?;
    let remaining = haystack.get(1..)?;
    let positions = remaining.get(offset..offset + (haystack.len() - needle.len()))?;
    let matches = |&at: &usize| {
        remaining
            .get(at..at + needle.len())
            .is_some_and(|window| window.eq_ignore_ascii_case(needle))
    };
    let start = if candidate.is_ascii_alphabetic() {
        memchr::memchr2_iter(
            candidate.to_ascii_lowercase(),
            candidate.to_ascii_uppercase(),
            positions,
        )
        .find(matches)
    } else {
        memchr::memchr_iter(candidate, positions).find(matches)
    }?;
    let start = start + 1;
    Some(start..start + needle.len())
}
