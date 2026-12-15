// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{CancelToken, Guid, RecordTree};

use super::{
    CatalogRecordSelection, ManufacturerDefinition, ManufacturerSnapshot, ParsedCatalogQueries,
    with_parsed,
};
use crate::CatalogError;
use crate::catalog_projection::CatalogProjection;
use crate::catalog_text_contract::PublicNameRef;
use crate::manufacturer::{self, ManufacturerRead};
use crate::record_observation::RecordObservation;

/// A physical manufacturer and its full public name, when declared.
#[derive(Debug)]
#[non_exhaustive]
pub struct ManufacturerName {
    /// Physical DataForge Record position.
    pub record_index: u32,
    /// Original manufacturer identifier.
    pub guid: Guid,
    /// Full name in the snapshot's public-name table.
    pub name: Option<PublicNameRef>,
}

/// Manufacturer identities with only the referenced full public names.
pub type ManufacturerNameSnapshot<'source> = ManufacturerSnapshot<'source, ManufacturerName>;

impl ParsedCatalogQueries<'_> {
    /// Reads selected manufacturer identities and full names in the session's locales.
    /// Short names, descriptions and presentation metadata are omitted.
    ///
    /// # Errors
    /// Returns input, source evidence or cancellation errors.
    pub fn with_manufacturer_names<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(ManufacturerNameSnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.project(cancel, |archive, entry, forge| {
            with_parsed::<Names, T>(
                archive,
                entry,
                forge,
                selection,
                self.languages(),
                cancel,
                inspect,
            )
        })
    }
}

pub(super) trait View {
    type Row<'source>;

    fn read<'source>(
        tree: &RecordTree<'source>,
        projection: &CatalogProjection<'_, 'source>,
        admission: &RecordObservation<'_, 'source>,
        cancel: Option<&CancelToken>,
    ) -> Result<ManufacturerRead<Self::Row<'source>>, CatalogError>;
}

pub(super) struct Definitions;
struct Names;

impl View for Definitions {
    type Row<'source> = ManufacturerDefinition<'source>;

    fn read<'source>(
        tree: &RecordTree<'source>,
        projection: &CatalogProjection<'_, 'source>,
        admission: &RecordObservation<'_, 'source>,
        cancel: Option<&CancelToken>,
    ) -> Result<ManufacturerRead<Self::Row<'source>>, CatalogError> {
        let decoded = manufacturer::read(tree, projection, admission, cancel)?;
        Ok(ManufacturerRead {
            value: decoded.value.definition,
            notes: decoded.notes,
        })
    }
}

impl View for Names {
    type Row<'source> = ManufacturerName;

    fn read<'source>(
        tree: &RecordTree<'source>,
        projection: &CatalogProjection<'_, 'source>,
        admission: &RecordObservation<'_, 'source>,
        cancel: Option<&CancelToken>,
    ) -> Result<ManufacturerRead<ManufacturerName>, CatalogError> {
        let decoded = manufacturer::read_name(tree, projection, admission, cancel)?;
        Ok(ManufacturerRead {
            value: ManufacturerName {
                record_index: tree.record_index(),
                guid: tree.guid(),
                name: decoded.value,
            },
            notes: decoded.notes,
        })
    }
}
