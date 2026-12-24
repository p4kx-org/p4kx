// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Selective access to original loose terrain definitions.

use p4kx_extraction::{Archive, CancelToken};

#[path = "material_surface_query.rs"]
mod material_surfaces;
pub use material_surfaces::{
    MaterialSurface, MaterialSurfaceValues, MaterialSurfaces, read_material_surfaces,
};

use super::ArchiveValuesOnly;
pub use super::geology_asset_query::{
    GeologyAssetSnapshot, GeologyGeometry, GeologyPlacement, GeologyReferences, GeologySubstrate,
    LooseRecordCandidate, LooseRecordLink, PlanetGeologyAsset, SunShadowMode, read_geology_assets,
    read_geology_assets_from,
};
use super::loose_definitions::{DefinitionRead, LooseDefinitionSnapshot, LooseDefinitionValues};
use crate::catalog_query_session;
pub use crate::catalog_read::loose_archive_path::{LooseArchivePath, LooseArchivePathState};
use crate::catalog_read::original::EntryCapture;
use crate::catalog_v3::catalog_definitions::planet_tech_definitions::TerrainGuidIndex;
use crate::catalog_v3::catalog_definitions::{
    ecosystem, geology_set, geology_texture_set, planet_tech_definitions, shading_class,
};
use crate::{CatalogError, Kind};

pub use crate::catalog_read::catalog_json_number::CatalogJsonNumber;
pub use crate::catalog_read::loose_definition::{DefinitionIssue, LooseDefinitionSelection};
pub use crate::catalog_read::original::{PhysicalEntryIdentity, PhysicalEntryRef};
pub use crate::catalog_v3::catalog_definitions::planet_asset_raw_fields::RawPlanetAssetMember;
pub use crate::catalog_v3::catalog_definitions::terrain_guid_link::{
    TerrainGuidCandidate, TerrainGuidLink, TerrainGuidLinkState,
};
pub use crate::catalog_v3::catalog_definitions::terrain_layers::{
    GroundLayer, LayerTextureLink, LayerTextureLinks, TextureLayer,
};
pub use crate::guid_text::CatalogGuid;
pub use ecosystem::{Ecosystem, EcosystemSoundEffect, EcosystemTextureLinks, EcosystemTextures};
pub use geology_set::{GeologyAssetSlot, GeologySet, GeologySetLinks};
pub use geology_texture_set::GeologyTextureSet;
pub use shading_class::ShadingClass;

/// Selected original ecosystem definitions and their physical Entry evidence.
pub type EcosystemSnapshot = LooseDefinitionSnapshot<Ecosystem>;

/// Selected original terrain shading classes and their physical Entry evidence.
pub type ShadingClassSnapshot = LooseDefinitionSnapshot<ShadingClass>;

/// Selected original geology sets and their physical Entry evidence.
pub type GeologySetSnapshot = LooseDefinitionSnapshot<GeologySet>;

/// Selected original geology texture sets and their physical Entry evidence.
pub type GeologyTextureSetSnapshot = LooseDefinitionSnapshot<GeologyTextureSet>;

const ECOSYSTEMS: DefinitionRead<Ecosystem> =
    DefinitionRead::Paths(Kind::Ecosystems, ecosystem::read_selected);
const SHADING_CLASSES: DefinitionRead<ShadingClass> =
    DefinitionRead::Paths(Kind::ShadingClasses, shading_class::read_selected);
const TEXTURE_SETS: DefinitionRead<GeologyTextureSet> =
    DefinitionRead::Paths(Kind::GeologyTextureSets, geology_texture_set::read_selected);
const GEOLOGY_SETS: DefinitionRead<GeologySet> = DefinitionRead::Entries(
    Kind::GeologySets,
    |archive, capture, ledger, options, selection| {
        let mut table = geology_set::read_selected(archive, capture, ledger, options, selection)?;
        let index = target_index(
            archive,
            capture,
            options.cancel,
            table.rows.iter().flat_map(GeologySet::required_guids),
        )?;
        for row in &mut table.rows {
            catalog_query_session::checkpoint(options.cancel)?;
            row.link(&index, capture, ledger, options.cancel)?;
        }
        Ok(table)
    },
);

pub(super) fn target_index(
    archive: &Archive,
    capture: &EntryCapture<'_>,
    cancel: Option<&CancelToken>,
    guids: impl IntoIterator<Item = CatalogGuid>,
) -> Result<TerrainGuidIndex, CatalogError> {
    let wanted = planet_tech_definitions::requested_terrain_guids(guids, cancel)?;
    TerrainGuidIndex::read(
        archive,
        capture,
        cancel,
        None,
        planet_tech_definitions::terrain_target_families(),
        &wanted,
    )
}

/// Reads selected original ecosystem definitions and their texture directory links.
/// Duplicate-owner issues describe only the physical owners admitted by this selection.
///
/// # Errors
/// Returns Archive-change, source-accounting or cancellation errors.
pub fn read_ecosystems(
    archive: &Archive,
    selection: LooseDefinitionSelection<'_>,
    cancel: Option<&CancelToken>,
) -> Result<EcosystemSnapshot, CatalogError> {
    ECOSYSTEMS.read(archive, selection, cancel)
}

/// Reads original terrain shading classes and their ground texture directory links.
/// Duplicate-owner issues describe only the physical owners admitted by this selection.
///
/// # Errors
/// Returns Archive-change, source-accounting or cancellation errors.
pub fn read_shading_classes(
    archive: &Archive,
    selection: LooseDefinitionSelection<'_>,
    cancel: Option<&CancelToken>,
) -> Result<ShadingClassSnapshot, CatalogError> {
    SHADING_CLASSES.read(archive, selection, cancel)
}

/// Reads original geology sets and the targets of their authored terrain GUIDs.
/// Duplicate-owner issues describe only the physical owners admitted by this selection.
///
/// # Errors
/// Returns Archive-change, source-accounting or cancellation errors.
pub fn read_geology_sets(
    archive: &Archive,
    selection: LooseDefinitionSelection<'_>,
    cancel: Option<&CancelToken>,
) -> Result<GeologySetSnapshot, CatalogError> {
    GEOLOGY_SETS.read(archive, selection, cancel)
}

/// Reads original geology texture sets and their layer texture directory links.
/// Duplicate-owner issues describe only the physical owners admitted by this selection.
///
/// # Errors
/// Returns Archive-change, source-accounting or cancellation errors.
pub fn read_geology_texture_sets(
    archive: &Archive,
    selection: LooseDefinitionSelection<'_>,
    cancel: Option<&CancelToken>,
) -> Result<GeologyTextureSetSnapshot, CatalogError> {
    TEXTURE_SETS.read(archive, selection, cancel)
}

impl ArchiveValuesOnly<'_> {
    /// Reads ecosystems and texture links without assessing field origins or coverage.
    ///
    /// # Errors
    /// Returns Archive-change, source-accounting or cancellation errors.
    pub fn read_ecosystems(
        &self,
        selection: LooseDefinitionSelection<'_>,
        cancel: Option<&CancelToken>,
    ) -> Result<LooseDefinitionValues<Ecosystem>, CatalogError> {
        ECOSYSTEMS.values(self.archive, selection, cancel)
    }

    /// Reads shading classes and ground texture links without assessing field origins or coverage.
    ///
    /// # Errors
    /// Returns Archive-change, source-accounting or cancellation errors.
    pub fn read_shading_classes(
        &self,
        selection: LooseDefinitionSelection<'_>,
        cancel: Option<&CancelToken>,
    ) -> Result<LooseDefinitionValues<ShadingClass>, CatalogError> {
        SHADING_CLASSES.values(self.archive, selection, cancel)
    }

    /// Reads geology sets and GUID targets without assessing field origins or coverage.
    ///
    /// # Errors
    /// Returns Archive-change, source-accounting or cancellation errors.
    pub fn read_geology_sets(
        &self,
        selection: LooseDefinitionSelection<'_>,
        cancel: Option<&CancelToken>,
    ) -> Result<LooseDefinitionValues<GeologySet>, CatalogError> {
        GEOLOGY_SETS.values(self.archive, selection, cancel)
    }

    /// Reads geology texture sets and directory links without assessing field origins or coverage.
    ///
    /// # Errors
    /// Returns Archive-change, source-accounting or cancellation errors.
    pub fn read_geology_texture_sets(
        &self,
        selection: LooseDefinitionSelection<'_>,
        cancel: Option<&CancelToken>,
    ) -> Result<LooseDefinitionValues<GeologyTextureSet>, CatalogError> {
        TEXTURE_SETS.values(self.archive, selection, cancel)
    }
}
