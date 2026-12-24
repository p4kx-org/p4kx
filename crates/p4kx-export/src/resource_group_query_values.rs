// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::convert;

use p4kx_extraction::{
    Build, CancelToken, EvidenceMode, EvidenceStatus, Language, LocalizationNote,
};

use super::parents::Observers;
use super::request::Query;
use super::{ResourceGroupDefinition, ResourceGroupMembers, ResourceGroupParent};
use crate::CatalogError;
use crate::catalog_queries::{
    CatalogRecordSelection, DatasetAvailability, RecordValues, ValueSelection, ValuesOnly,
    values_only,
};
use crate::catalog_query_session::checkpoint;
use crate::catalog_text_contract::{CanonicalText, GameTextRef, PublicNameRef};

/// Selected physical groups and their ordered memberships without source assessment.
#[derive(Debug)]
#[must_use]
#[non_exhaustive]
pub struct ResourceGroupValues<'source> {
    /// Originating Archive Build when identified.
    pub build: Option<Build>,
    /// Presence of the group family in the schema.
    pub availability: DatasetAvailability,
    /// Direct group definitions in canonical order.
    pub definitions: Vec<ResourceGroupDefinition<'source>>,
    /// Authored membership slots in matching definition order.
    pub members: Vec<ResourceGroupMembers>,
    /// Referenced public names.
    pub public_names: Vec<CanonicalText<'source, PublicNameRef>>,
    /// Referenced protected texts.
    pub game_texts: Vec<CanonicalText<'source, GameTextRef>>,
    /// Requested languages including unavailable payloads.
    pub requested_languages: Vec<Language>,
    /// Languages read for this selection.
    pub available_languages: Vec<Language>,
    /// Diagnostics from the localization payloads read.
    pub localization_notes: Vec<LocalizationNote>,
    /// Physical selection failures and skipped leftovers.
    pub selection: ValueSelection,
    /// Source and dependency checks skipped by this query.
    pub evidence: EvidenceStatus,
}

impl<'source> ResourceGroupValues<'source> {
    /// Resolves a public name within this result.
    #[must_use]
    pub fn public_name(
        &self,
        reference: &PublicNameRef,
    ) -> Option<&CanonicalText<'source, PublicNameRef>> {
        values_only::public_name(&self.public_names, reference)
    }

    /// Resolves a protected text within this result.
    #[must_use]
    pub fn game_text(
        &self,
        reference: &GameTextRef,
    ) -> Option<&CanonicalText<'source, GameTextRef>> {
        values_only::game_text(&self.game_texts, reference)
    }
}

impl ValuesOnly<'_, '_> {
    /// Supplies direct group definitions and ordered memberships without reading parent candidates.
    ///
    /// # Errors
    /// Returns input, localization, Archive-change or cancellation errors.
    pub fn with_resource_groups<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(ResourceGroupValues<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed.project(cancel, |archive, entry, forge| {
            let query = Query {
                archive,
                entry,
                forge,
                selection,
                languages: self.parsed.languages(),
                cancel,
            };
            query.project_direct(EvidenceMode::ValuesOnly, None, |batch, members, _| {
                checkpoint(cancel)?;
                Ok(inspect(ResourceGroupValues {
                    build: archive.build().cloned(),
                    availability: batch.table.availability,
                    definitions: batch.table.rows,
                    members,
                    public_names: batch.public_names,
                    game_texts: batch.game_texts,
                    requested_languages: batch.requested_languages,
                    available_languages: batch.available_languages,
                    localization_notes: batch.localization_notes,
                    selection: ValueSelection::physical(batch.coverage),
                    evidence: EvidenceStatus::Unassessed,
                }))
            })
        })
    }

    /// Supplies the first observed non-self parent of each selected physical group.
    ///
    /// # Errors
    /// Returns input, Archive-change or cancellation errors.
    pub fn with_resource_group_parents<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(RecordValues<'_, ResourceGroupParent>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed.project(cancel, |archive, entry, forge| {
            let query = Query {
                archive,
                entry,
                forge,
                selection,
                languages: &[],
                cancel,
            };
            let origins = entry.record_values(archive)?;
            let batch = query.project_parents(&origins, Observers::default())?;
            Ok(inspect(batch.values(archive, cancel, convert::identity)?))
        })
    }
}
