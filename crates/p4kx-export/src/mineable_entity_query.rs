// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, CancelToken, DataForgeEntry};

use super::snapshot::MiningDefinitionSnapshot;
use super::{read, rows};
use crate::CatalogError;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};

pub use crate::catalog_v3::mineable_entity_definition::{
    MineableBaseSignature, MineableEntity, MineableParameters, MineableRadarProperties,
    MineableSignature,
};

/// Selected physical mineable entities with their own original evidence.
pub type MineableEntitySnapshot<'source> =
    MiningDefinitionSnapshot<'source, MineableEntity<'source>>;

/// Selected mineable owners and the original break overrides in their component slots.
pub type MineableBreakablesSnapshot<'source> =
    MiningDefinitionSnapshot<'source, super::MineableBreakables<'source>>;

macro_rules! entity_query {
    ($projector:ident, $snapshot:ident, $with:ident, $from:ident, $summary:literal) => {
        #[doc = $summary]
        ///
        /// # Errors
        /// Returns input, source-evidence, Archive-change or cancellation errors.
        pub fn $with<T>(
            archive: &Archive,
            selection: CatalogRecordSelection,
            cancel: Option<&CancelToken>,
            inspect: impl FnOnce($snapshot<'_>) -> T,
        ) -> Result<T, CatalogError> {
            read::with_archive::<rows::$projector, T>(
                archive,
                None,
                selection,
                CatalogLanguageSelection::Selected(&[]),
                cancel,
                inspect,
            )
        }

        #[doc = $summary]
        /// Uses an already decoded Entry of the same Archive.
        ///
        /// # Errors
        /// Returns input, source-origin, source-evidence, Archive-change or cancellation errors.
        pub fn $from<T>(
            archive: &Archive,
            entry: &DataForgeEntry,
            selection: CatalogRecordSelection,
            cancel: Option<&CancelToken>,
            inspect: impl FnOnce($snapshot<'_>) -> T,
        ) -> Result<T, CatalogError> {
            read::with_archive::<rows::$projector, T>(
                archive,
                Some(entry),
                selection,
                CatalogLanguageSelection::Selected(&[]),
                cancel,
                inspect,
            )
        }

        impl CatalogQuerySession<'_> {
            #[doc = $summary]
            ///
            /// # Errors
            /// Returns input, source-evidence, Archive-change or cancellation errors.
            pub fn $with<T>(
                &self,
                selection: CatalogRecordSelection,
                cancel: Option<&CancelToken>,
                inspect: impl FnOnce($snapshot<'_>) -> T,
            ) -> Result<T, CatalogError> {
                self.parsed(cancel)?.$with(selection, cancel, inspect)
            }
        }

        impl ParsedCatalogQueries<'_> {
            #[doc = $summary]
            ///
            /// # Errors
            /// Returns input, source-evidence, Archive-change or cancellation errors.
            pub fn $with<T>(
                &self,
                selection: CatalogRecordSelection,
                cancel: Option<&CancelToken>,
                inspect: impl FnOnce($snapshot<'_>) -> T,
            ) -> Result<T, CatalogError> {
                self.project(cancel, |archive, entry, forge| {
                    read::with_parsed::<rows::$projector, T>(
                        archive,
                        entry,
                        forge,
                        selection,
                        &[],
                        cancel,
                        inspect,
                    )
                })
            }
        }
    };
}

entity_query!(
    Entities,
    MineableEntitySnapshot,
    with_mineable_entities,
    with_mineable_entities_from,
    "Supplies mineable entities without building the Catalog or reading placements."
);
entity_query!(
    Breakables,
    MineableBreakablesSnapshot,
    with_mineable_breakables,
    with_mineable_breakables_from,
    "Reads each mineable owner's ordered break overrides without evaluating spawns or yield."
);
