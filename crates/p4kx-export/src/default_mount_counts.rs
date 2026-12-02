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

#[derive(Clone, Copy)]
pub(super) enum Editability {
    Editable,
    Uneditable,
    PresentUnmarked,
    AbsentFlags,
    NullFlags,
    Conflicting,
    UnreadableFlags,
}

#[derive(Clone, Copy)]
pub(super) struct Classification {
    state: Editability,
    swap_only: bool,
}

impl Classification {
    pub(super) fn from_flags(flags: &SourcedValue<Vec<String>>) -> Self {
        let Some(words) = flags.value() else {
            let state = match flags.state() {
                SourceValueState::Absent => Editability::AbsentFlags,
                SourceValueState::Null => Editability::NullFlags,
                _ => Editability::UnreadableFlags,
            };
            return Self {
                state,
                swap_only: false,
            };
        };
        let has = |flag: &str| words.iter().any(|word| word.eq_ignore_ascii_case(flag));
        let state = match (has("editable"), has("uneditable")) {
            (true, false) => Editability::Editable,
            (false, true) => Editability::Uneditable,
            (true, true) => Editability::Conflicting,
            (false, false) => Editability::PresentUnmarked,
        };
        Self {
            state,
            swap_only: has("swaponly"),
        }
    }
}

impl MountCounts {
    pub(super) fn observe(&mut self, mount: Classification) {
        let count = match mount.state {
            Editability::Editable => &mut self.editable,
            Editability::Uneditable => &mut self.uneditable,
            Editability::PresentUnmarked => &mut self.present_unmarked,
            Editability::AbsentFlags => &mut self.absent_flags,
            Editability::NullFlags => &mut self.null_flags,
            Editability::Conflicting => &mut self.conflicting,
            Editability::UnreadableFlags => &mut self.unreadable_flags,
        };
        *count += 1;
        self.swap_only += usize::from(mount.swap_only);
    }
}
