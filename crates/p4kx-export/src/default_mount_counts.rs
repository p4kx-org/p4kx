// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{SourceValueState, SourcedValue};
use schemars::JsonSchema;
use serde::Serialize;

/// Mutually exclusive port-flag counts and the independent swap-only condition.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct MountCounts {
    /// Mounts with an editable flag and no uneditable flag.
    pub editable: usize,
    /// Mounts with an uneditable flag and no editable flag.
    pub uneditable: usize,
    /// Mounts with a present flag list containing neither editability word.
    pub present_unmarked: usize,
    /// Mounts whose effective flags are absent.
    pub absent_flags: usize,
    /// Mounts whose effective flags are explicitly null.
    pub null_flags: usize,
    /// Mounts whose flag list declares both editability words.
    pub conflicting: usize,
    /// Mounts whose flags are unreadable, invalid or unsupported.
    pub unreadable_flags: usize,
    /// Mounts carrying the additional swap-only condition.
    pub swap_only: usize,
}

/// Editability words found together on one effective port.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(extend("x-p4kx-vocabularyClass" = "control"))]
#[non_exhaustive]
pub enum MountEditability {
    /// Only the editable word is set.
    Editable,
    /// Only the uneditable word is set.
    Uneditable,
    /// Neither editability word is set in the present list.
    PresentUnmarked,
    /// Both editability words are set.
    Conflicting,
}

/// Editability and the independent swap condition of a present port flag list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct MountFlags {
    /// Interpretation of the two editability words.
    pub editability: MountEditability,
    /// Whether the list also contains the swap-only word.
    pub swap_only: bool,
}

impl MountFlags {
    pub(crate) fn from_words(words: &[String]) -> Self {
        Self::classify(words, |_| {})
    }

    pub(crate) fn classify<'source>(
        words: &'source [String],
        mut unknown: impl FnMut(&'source str),
    ) -> Self {
        let mut editable = false;
        let mut uneditable = false;
        let mut swap_only = false;
        for word in words {
            if word.eq_ignore_ascii_case("editable") {
                editable = true;
            } else if word.eq_ignore_ascii_case("uneditable") {
                uneditable = true;
            } else if word.eq_ignore_ascii_case("swaponly") {
                swap_only = true;
            } else if !word.eq_ignore_ascii_case("invisible") {
                unknown(word);
            }
        }
        let editability = match (editable, uneditable) {
            (true, false) => MountEditability::Editable,
            (false, true) => MountEditability::Uneditable,
            (true, true) => MountEditability::Conflicting,
            (false, false) => MountEditability::PresentUnmarked,
        };
        Self {
            editability,
            swap_only,
        }
    }
}

impl MountCounts {
    pub(super) fn observe<'a>(
        flags: &SourcedValue<Vec<String>>,
        totals: impl IntoIterator<Item = &'a mut Self>,
    ) {
        let mount = flags.value().map(|words| MountFlags::from_words(words));
        for counts in totals {
            if let Some(mount) = mount {
                let count = match mount.editability {
                    MountEditability::Editable => &mut counts.editable,
                    MountEditability::Uneditable => &mut counts.uneditable,
                    MountEditability::PresentUnmarked => &mut counts.present_unmarked,
                    MountEditability::Conflicting => &mut counts.conflicting,
                };
                *count += 1;
                counts.swap_only += usize::from(mount.swap_only);
            } else {
                match flags.state() {
                    SourceValueState::Absent => counts.absent_flags += 1,
                    SourceValueState::Null => counts.null_flags += 1,
                    _ => counts.unreadable_flags += 1,
                }
            }
        }
    }
}
