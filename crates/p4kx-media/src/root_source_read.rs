// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use serde::{Deserialize, Deserializer};

use crate::{BuildProvenance, Digest, DirectoryIssue, RootSource};

/// Wire presence stays separate from original in-process Build authority.
#[derive(Deserialize)]
struct RootWire {
    path: String,
    digest: Digest,
    size: u64,
    #[serde(default)]
    build: NullableSlot<BuildProvenance>,
    #[serde(default)]
    installation_flags: NullableSlot<u8>,
    directory_issue_count: usize,
    directory_issues: Vec<DirectoryIssue>,
    directory_issue_samples_complete: bool,
    enumeration_complete: bool,
}

/// Whether a nullable member occurred in the original document.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum WirePresence {
    Missing,
    Present,
}

struct NullableSlot<T> {
    value: Option<T>,
    presence: WirePresence,
}

impl<T> Default for NullableSlot<T> {
    fn default() -> Self {
        Self {
            value: None,
            presence: WirePresence::Missing,
        }
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for NullableSlot<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(Self {
            value: Option::deserialize(deserializer)?,
            presence: WirePresence::Present,
        })
    }
}

impl<'de> Deserialize<'de> for RootSource {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let wire = RootWire::deserialize(deserializer)?;
        Ok(Self {
            path: wire.path,
            digest: wire.digest,
            size: wire.size,
            size_origin: None,
            build: wire.build.value,
            build_present: wire.build.presence == WirePresence::Present,
            build_origin: None,
            installation_flags: wire.installation_flags.value,
            installation_flags_presence: wire.installation_flags.presence,
            installation_flags_origin: None,
            directory_issue_count: wire.directory_issue_count,
            directory_issues: wire.directory_issues,
            directory_issue_samples_complete: wire.directory_issue_samples_complete,
            enumeration_complete: wire.enumeration_complete,
        })
    }
}
