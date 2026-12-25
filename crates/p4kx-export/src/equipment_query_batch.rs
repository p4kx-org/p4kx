// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, CancelToken, EvidenceMode, SourceUses};

use super::EquipmentSnapshot;
use super::read::Query;
use super::rows::Projector;
use crate::CatalogError;
use crate::catalog_queries::{CatalogRecordSelection, ValuesOnly};
use crate::catalog_query_session;

pub(super) use super::super::values_only::{Batch, origins};

impl<'source, Row, Dependencies> Batch<'source, Row, Dependencies> {
    pub(super) fn checked(
        self,
        archive: &Archive,
        uses: &SourceUses,
        cancel: Option<&CancelToken>,
    ) -> Result<EquipmentSnapshot<'source, Row, Dependencies>, CatalogError> {
        let source_inventory = uses.finish_with(|| catalog_query_session::checkpoint(cancel))?;
        catalog_query_session::checkpoint(cancel)?;
        Ok(EquipmentSnapshot {
            build: archive.build().cloned(),
            availability: self.table.availability,
            rows: self.table.rows,
            public_names: self.public_names,
            game_texts: self.game_texts,
            requested_languages: self.requested_languages,
            available_languages: self.available_languages,
            localization_notes: self.localization_notes,
            source_inventory,
            coverage: self.coverage,
            dependency_coverage: self.dependencies,
        })
    }
}

pub(super) fn project<P: Projector, T>(
    values: &ValuesOnly<'_, '_>,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    finish: impl for<'source> FnOnce(
        Batch<'source, P::Row<'source>>,
        &Archive,
    ) -> Result<T, CatalogError>,
) -> Result<T, CatalogError> {
    let parsed = values.parsed;
    parsed.project(cancel, |archive, entry, forge| {
        Query {
            archive,
            entry,
            forge,
            selection,
            languages: parsed.languages(),
            cancel,
        }
        .project::<P, T>(EvidenceMode::ValuesOnly, None, None, |batch, _| {
            finish(batch, archive)
        })
    })
}
