// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::SourcedValue;
use schemars::JsonSchema;
use serde::{Serialize, Serializer};

use crate::contract::every_field_required;
use crate::default_mount_editability::MountFlags;

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(super) struct PortFlagCells<'source> {
    /// The flags split at white space without a leading `$`, and their shared source.
    flags: &'source SourcedValue<Vec<String>>,
    /// Declared editability and spelling diagnostics from the effective port flags.
    mount_flags: SourcedValue<PortMountFlags<'source>>,
}

pub(super) fn serialize<S: Serializer>(
    flags: &SourcedValue<Vec<String>>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    PortFlagCells {
        flags,
        mount_flags: flags.map_ref(|words| PortMountFlags::read(words)),
    }
    .serialize(serializer)
}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PortMountFlags<'source> {
    #[serde(flatten)]
    declared: MountFlags,
    /// Unrecognised words in source order, including repeats.
    unknown_words: Vec<UnknownPortWord<'source>>,
}

impl<'source> PortMountFlags<'source> {
    pub(crate) fn read(words: &'source [String]) -> Self {
        let mut unknown_words = Vec::new();
        let declared = MountFlags::classify(words, |word| {
            unknown_words.push(UnknownPortWord::read(word));
        });
        Self {
            declared,
            unknown_words,
        }
    }
}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
struct UnknownPortWord<'source> {
    word: &'source str,
    /// Possible spelling correction excluded from the declaration and mount counts.
    suggested_editability: Option<SpellingSuggestion>,
}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(extend("x-p4kx-vocabularyClass" = "control"))]
enum SpellingSuggestion {
    Editable,
    Uneditable,
}

impl<'source> UnknownPortWord<'source> {
    const fn read(word: &'source str) -> Self {
        let suggested_editability =
            if word.eq_ignore_ascii_case("eneditable") || word.eq_ignore_ascii_case("£editable") {
                Some(SpellingSuggestion::Editable)
            } else if word.eq_ignore_ascii_case("£uneditable")
                || word.eq_ignore_ascii_case("4uneditable")
            {
                Some(SpellingSuggestion::Uneditable)
            } else {
                None
            };
        Self {
            word,
            suggested_editability,
        }
    }
}
