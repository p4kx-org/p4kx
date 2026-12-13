// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::Build;
use serde::{Serialize, Serializer};

/// Build identity supplied by the selected archive.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct QueryBuild<'a> {
    /// Channel branch.
    pub branch: &'a str,
    /// Game version.
    pub version: &'a str,
    /// Source change number.
    pub change_number: &'a str,
    /// Manifest build identifier.
    pub build_id: &'a str,
}

impl<'a> From<&'a Build> for QueryBuild<'a> {
    fn from(build: &'a Build) -> Self {
        Self {
            branch: build.branch(),
            version: build.version(),
            change_number: build.change_number(),
            build_id: build.build_id(),
        }
    }
}

pub(super) fn serialize<'a, S: Serializer>(
    build: impl Into<Option<&'a Build>>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    build.into().map(QueryBuild::from).serialize(serializer)
}
