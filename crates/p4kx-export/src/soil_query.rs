// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Selective access to original loose soil definitions.

use p4kx_extraction::{Archive, CancelToken};

use super::loose_definitions::{DefinitionRead, LooseDefinitionSnapshot, LooseDefinitionValues};
use super::{ArchiveValuesOnly, terrain};
use crate::catalog_query_session;
pub use crate::catalog_read::loose_definition::{DefinitionIssue, LooseDefinitionSelection};
use crate::catalog_v3::catalog_definitions::{soil, soil_texture_set};
use crate::{CatalogError, Kind};

pub use crate::catalog_read::catalog_json_number::CatalogJsonNumber;
pub use crate::catalog_read::loose_archive_path::{LooseArchivePath, LooseArchivePathState};
pub use crate::catalog_read::original::{PhysicalEntryIdentity, PhysicalEntryRef};
pub use crate::guid_text::CatalogGuid;
pub use soil::{
    GroundLayer, LayerTextureLink, LayerTextureLinks, RawPlanetAssetMember, Soil,
    TerrainGuidCandidate, TerrainGuidLink, TerrainGuidLinkState, TextureLayer,
};
pub use soil_texture_set::SoilTextureSet;

/// Selected original soils with their encryption markers and coverage.
pub type SoilSnapshot = LooseDefinitionSnapshot<Soil>;

/// Selected original soil texture sets with their encryption markers and coverage.
pub type SoilTextureSetSnapshot = LooseDefinitionSnapshot<SoilTextureSet>;

const SOILS: DefinitionRead<Soil> = DefinitionRead::Entries(
    Kind::Soils,
    |archive, capture, ledger, options, selection| {
        let mut table = soil::read_selected(archive, capture, ledger, options, selection)?;
        let index = terrain::target_index(
            archive,
            capture,
            options.cancel,
            table.rows.iter().flat_map(Soil::required_guids),
        )?;
        for row in &mut table.rows {
            catalog_query_session::checkpoint(options.cancel)?;
            row.link(&index, capture, ledger)?;
        }
        Ok(table)
    },
);
const TEXTURE_SETS: DefinitionRead<SoilTextureSet> =
    DefinitionRead::Paths(Kind::SoilTextureSets, soil_texture_set::read_selected);

/// Reads selected soils and their authored texture-set links.
///
/// Nonzero links consult the canonical terrain GUID families. Duplicate diagnostics
/// cover the returned owner rows.
///
/// # Errors
/// Returns Archive-change, source-accounting or cancellation errors.
pub fn read_soils(
    archive: &Archive,
    selection: LooseDefinitionSelection<'_>,
    cancel: Option<&CancelToken>,
) -> Result<SoilSnapshot, CatalogError> {
    SOILS.read(archive, selection, cancel)
}

/// Reads selected original soil texture sets and their texture path directory links.
///
/// Duplicate diagnostics cover the returned owner rows.
///
/// # Errors
/// Returns Archive-change, source-accounting or cancellation errors.
pub fn read_soil_texture_sets(
    archive: &Archive,
    selection: LooseDefinitionSelection<'_>,
    cancel: Option<&CancelToken>,
) -> Result<SoilTextureSetSnapshot, CatalogError> {
    TEXTURE_SETS.read(archive, selection, cancel)
}

impl ArchiveValuesOnly<'_> {
    /// Reads selected soils and texture-set links without assessing field origins or coverage.
    ///
    /// # Errors
    /// Returns Archive-change, source-accounting or cancellation errors.
    pub fn read_soils(
        &self,
        selection: LooseDefinitionSelection<'_>,
        cancel: Option<&CancelToken>,
    ) -> Result<LooseDefinitionValues<Soil>, CatalogError> {
        SOILS.values(self.archive, selection, cancel)
    }

    /// Reads soil texture sets and directory links without assessing field origins or coverage.
    ///
    /// # Errors
    /// Returns Archive-change, source-accounting or cancellation errors.
    pub fn read_soil_texture_sets(
        &self,
        selection: LooseDefinitionSelection<'_>,
        cancel: Option<&CancelToken>,
    ) -> Result<LooseDefinitionValues<SoilTextureSet>, CatalogError> {
        TEXTURE_SETS.values(self.archive, selection, cancel)
    }
}
