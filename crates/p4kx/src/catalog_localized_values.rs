// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{CandidateLocalizationNote, QueryBuild};
use p4kx_extraction::{Build, Language, LocalizationNote};
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
#[must_use]
pub(super) struct LocalizedValues<'read> {
    build: Option<QueryBuild<'read>>,
    requested_languages: Vec<&'static str>,
    available_languages: Vec<&'static str>,
    localization_notes: Vec<CandidateLocalizationNote<'read>>,
}

impl<'read> LocalizedValues<'read> {
    pub(super) fn new(
        build: Option<&'read Build>,
        requested: &[Language],
        available: &[Language],
        notes: &'read [LocalizationNote],
    ) -> Self {
        Self {
            build: build.map(QueryBuild::from),
            requested_languages: requested.iter().copied().map(Language::code).collect(),
            available_languages: available.iter().copied().map(Language::code).collect(),
            localization_notes: notes.iter().map(CandidateLocalizationNote::from).collect(),
        }
    }
}
