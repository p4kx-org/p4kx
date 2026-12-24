// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::convert;

use p4kx_extraction::{CancelToken, EvidenceMode};

use super::process_api::{MiningGlobalConfiguration, RefiningProcessDefinition};
use super::read::{Observers, Query};
use super::rows::{self, Projector};
use super::{MineableBreakables, MineableEntity};
use crate::catalog_queries::{CatalogRecordSelection, RecordValues, ValuesOnly};
use crate::mining_locations::{MineableComposition, MineableElement};
use crate::resource_type_contract::ResourceDefinition;
use crate::{CatalogError, Kind};

impl ValuesOnly<'_, '_> {
    /// Supplies mineable elements with their original tuning and resource links.
    ///
    /// # Errors
    /// Returns input, Archive-change or cancellation errors.
    pub fn with_mineable_elements<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(RecordValues<'_, MineableElement>) -> T,
    ) -> Result<T, CatalogError> {
        self.mining_values::<rows::Elements, T>(selection, cancel, inspect)
    }

    /// Supplies ordered composition parts and the requested deposit labels.
    ///
    /// # Errors
    /// Returns input, localization, Archive-change or cancellation errors.
    pub fn with_mineable_compositions<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(RecordValues<'_, MineableComposition>) -> T,
    ) -> Result<T, CatalogError> {
        self.mining_values::<rows::Compositions, T>(selection, cancel, inspect)
    }

    /// Supplies mineable components and the scan value selected by the radar parameters.
    ///
    /// # Errors
    /// Returns input, Archive-change or cancellation errors.
    pub fn with_mineable_entities<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(RecordValues<'_, MineableEntity<'_>>) -> T,
    ) -> Result<T, CatalogError> {
        self.mining_values::<rows::Entities, T>(selection, cancel, inspect)
    }

    /// Supplies authored break overrides in physical component order.
    ///
    /// # Errors
    /// Returns input, Archive-change or cancellation errors.
    pub fn with_mineable_breakables<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(RecordValues<'_, MineableBreakables<'_>>) -> T,
    ) -> Result<T, CatalogError> {
        self.mining_values::<rows::Breakables, T>(selection, cancel, inspect)
    }

    /// Supplies resource definitions and observed group memberships without certifying absence.
    ///
    /// # Errors
    /// Returns input, localization, Archive-change or cancellation errors.
    pub fn with_resource_types<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(RecordValues<'_, ResourceDefinition<'_>>) -> T,
    ) -> Result<T, CatalogError> {
        self.mining_values::<rows::Resources, T>(selection, cancel, inspect)
    }

    /// Supplies refining definitions with the requested protected process labels.
    ///
    /// # Errors
    /// Returns input, localization, Archive-change or cancellation errors.
    pub fn with_refining_processes<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(RecordValues<'_, RefiningProcessDefinition<'_>>) -> T,
    ) -> Result<T, CatalogError> {
        self.mining_values::<rows::Refining, T>(selection, cancel, inspect)
    }

    /// Supplies mining globals without opening localization payloads.
    ///
    /// # Errors
    /// Returns input, Archive-change or cancellation errors.
    pub fn with_mining_global_params<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(RecordValues<'_, MiningGlobalConfiguration<'_>>) -> T,
    ) -> Result<T, CatalogError> {
        self.mining_values::<rows::Globals, T>(selection, cancel, inspect)
    }

    fn mining_values<P: Projector, T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl for<'source> FnOnce(RecordValues<'source, P::Row<'source>>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed.project(cancel, |archive, entry, forge| {
            let query = Query {
                archive,
                entry,
                forge,
                selection,
                requested_languages: if P::KIND == Kind::MineableEntities {
                    &[]
                } else {
                    self.parsed.languages()
                },
                cancel,
            };
            query.project::<P, T>(
                EvidenceMode::ValuesOnly,
                Observers::default(),
                |batch, _| Ok(inspect(batch.values(archive, cancel, convert::identity)?)),
            )
        })
    }
}
