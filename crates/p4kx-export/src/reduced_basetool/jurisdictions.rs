// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Projects the identity and public name of the jurisdictions that starmap objects name.

use std::collections::BTreeMap;
use std::path::Path;

use p4kx_extraction::CancelToken;
use serde::Serialize;

use super::ReducedError;
use super::cell::Cell;
use super::completeness;
use super::record_identity::RecordIdentity;
use super::selected_texts::{SelectedTexts, TextRefs};
use crate::catalog_queries::law::JurisdictionDefinition;
use crate::catalog_queries::{ParsedCatalogQueries, PublicNameRef};
use crate::catalog_query_session;
use crate::catalog_rows::staged::{StagedCatalogRows, StagedCatalogTable};
use crate::catalog_v3::jurisdiction_definition::SOURCE_TYPE;
use crate::definition_reference::DefinitionStatus;
use crate::guid_text::CatalogGuid;
use crate::source_value_catalog::SourceRecordReference;

pub(super) const PATH: &str = "definitions.jurisdictions";

/// The physical `Jurisdiction` Records behind the links of the exported objects.
#[derive(Default)]
pub(super) struct NamedJurisdictions(BTreeMap<u32, CatalogGuid>);

impl NamedJurisdictions {
    /// Adds the target of a link and ignores a dangling link or a target of another type.
    pub(super) fn add(&mut self, link: &SourceRecordReference<'_>) -> Result<(), ReducedError> {
        if !matches!(link.status(), DefinitionStatus::Present)
            || link.target_type().value() != Some(&SOURCE_TYPE)
        {
            return Ok(());
        }
        let missing = || ReducedError::IncompleteScope(PATH);
        let index = link.target_record_index().value().ok_or_else(missing)?;
        let guid = link.guid.value().ok_or_else(missing)?;
        self.insert(*index, *guid)
    }

    fn insert(&mut self, index: u32, guid: CatalogGuid) -> Result<(), ReducedError> {
        match self.0.insert(index, guid) {
            Some(known) if known != guid => Err(unresolved(index)),
            _ => Ok(()),
        }
    }

    /// Verifies the identity of a requested Record and marks it as resolved.
    fn resolve(&mut self, index: u32, guid: CatalogGuid) -> Result<(), ReducedError> {
        if self.0.remove(&index) != Some(guid) {
            return Err(unresolved(index));
        }
        Ok(())
    }

    /// Fails with the first Record that no row resolved.
    fn finish(&self) -> Result<(), ReducedError> {
        self.0
            .keys()
            .next()
            .map_or(Ok(()), |index| Err(unresolved(*index)))
    }
}

#[must_use]
const fn unresolved(index: u32) -> ReducedError {
    ReducedError::UnresolvedRecordLink { path: PATH, index }
}

/// Stages one row per named jurisdiction and fails with the Record of one that has none.
pub(super) fn collect(
    parsed: &ParsedCatalogQueries<'_>,
    mut named: NamedJurisdictions,
    scratch: &Path,
    cancel: Option<&CancelToken>,
    texts: &mut SelectedTexts,
) -> Result<StagedCatalogTable, ReducedError> {
    let indices = named.0.keys().copied().collect();
    parsed.with_jurisdictions_at(indices, cancel, |snapshot| {
        let family = snapshot
            .jurisdictions
            .as_ref()
            .ok_or(ReducedError::IncompleteScope(PATH))?;
        let coverage = &snapshot.coverage;
        if let Some(index) = coverage
            .unreadable_headers
            .first()
            .or_else(|| coverage.unreadable_bodies.first())
        {
            return Err(unresolved(*index));
        }
        completeness::inventory(PATH, family.availability, coverage)?;
        let mut references = TextRefs::default();
        let mut rows = StagedCatalogRows::new(scratch, cancel);
        for source in &family.rows {
            catalog_query_session::checkpoint(cancel)?;
            let header = &source.source;
            completeness::value(PATH, header.record_index())?;
            completeness::value(PATH, &header.guid)?;
            let index = header
                .record_index()
                .value()
                .ok_or(ReducedError::IncompleteScope(PATH))?;
            let guid = header.guid.value().ok_or_else(|| unresolved(*index))?;
            named.resolve(*index, *guid)?;
            rows.append(&Jurisdiction::read(source, &mut references)?)?;
        }
        named.finish()?;
        let table = rows.finish(family.availability)?;
        texts.add(
            references,
            &snapshot.public_names,
            &snapshot.game_texts,
            cancel,
        )?;
        Ok(table)
    })?
}

#[derive(Serialize)]
struct Jurisdiction<'read> {
    #[serde(flatten)]
    identity: RecordIdentity<'read>,
    name: Cell<&'read PublicNameRef>,
}

impl<'read> Jurisdiction<'read> {
    fn read(
        source: &'read JurisdictionDefinition<'_>,
        references: &mut TextRefs<'read>,
    ) -> Result<Self, ReducedError> {
        completeness::value(PATH, source.source.class_name())?;
        completeness::value(PATH, source.source.record_path())?;
        let name = completeness::cell(PATH, &source.name)?;
        references.name(name.value);
        Ok(Self {
            identity: (&source.source).into(),
            name,
        })
    }
}

#[cfg(test)]
#[path = "jurisdictions_tests.rs"]
mod tests;
