// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Selective access to original loose climate-asset definitions.

use p4kx_extraction::{Archive, CancelToken, DataForgeEntry};

use super::guid_linked_definition_read::GuidLinkedDefinitionRead;
use super::loose_definitions::LooseDefinitionSnapshot;
use super::{
    ArchiveValuesOnly, CatalogQuerySession, LooseDefinitionValues, ParsedCatalogQueries, ValuesOnly,
};
use crate::catalog_query_session::checkpoint;
pub use crate::catalog_read::catalog_json_number::CatalogJsonNumber;
pub use crate::catalog_read::loose_archive_path::LooseArchivePathState;
pub use crate::catalog_read::loose_definition::{DefinitionIssue, LooseDefinitionSelection};
use crate::catalog_read::loose_record_link::GuidRecordLookup;
pub use crate::catalog_read::loose_record_link::{LooseRecordCandidate, LooseRecordLink};
use crate::catalog_read::original::EntryCapture;
pub use crate::catalog_read::original::{PhysicalEntryIdentity, PhysicalEntryRef};
use crate::catalog_table::CatalogTable;
pub use crate::catalog_v3::catalog_definitions::planet_asset_raw_fields::RawPlanetAssetMember;
use crate::catalog_v3::catalog_definitions::planet_climate_asset;
pub use crate::catalog_v3::catalog_definitions::planet_climate_asset::PlanetClimateAsset;
pub use crate::catalog_v3::catalog_definitions::planet_climate_properties::{
    ClimateAppearance, ClimateEnvelope, ClimateGrowth, ClimateGrowthBucket, ClimateShadingLinks,
};
pub use crate::catalog_v3::catalog_definitions::planet_climate_subasset::ClimateSubAsset;
use crate::catalog_v3::catalog_definitions::planet_tech_definitions::{
    TerrainGuidIndex, requested_terrain_guids, terrain_target_families,
};
pub use crate::catalog_v3::catalog_definitions::terrain_guid_link::{
    TerrainGuidCandidate, TerrainGuidLink, TerrainGuidLinkState,
};
use crate::export_ledger::ExportLedger;
pub use crate::guid_text::CatalogGuid;
use crate::{CatalogError, CatalogOptions, Kind};

const QUERY: GuidLinkedDefinitionRead<PlanetClimateAsset> =
    GuidLinkedDefinitionRead::new(Kind::ClimateAssets, read);

/// Selected original climate assets and their scoped marker and coverage results.
pub type ClimateAssetSnapshot = LooseDefinitionSnapshot<PlanetClimateAsset>;

/// Reads selected climate assets and the links declared by those owners.
/// DataForge is opened only for an admitted sub-asset with a nonzero Record GUID.
///
/// # Errors
/// Returns DataForge, Archive-change, source-accounting or cancellation errors.
pub fn read_climate_assets(
    archive: &Archive,
    selection: LooseDefinitionSelection<'_>,
    cancel: Option<&CancelToken>,
) -> Result<ClimateAssetSnapshot, CatalogError> {
    QUERY.read(archive, selection, cancel)
}

/// Reads selected climate assets with an already decoded DataForge Entry.
///
/// # Errors
/// Returns query errors or a source-origin mismatch for a foreign Entry.
pub fn read_climate_assets_from(
    archive: &Archive,
    entry: &DataForgeEntry,
    selection: LooseDefinitionSelection<'_>,
    cancel: Option<&CancelToken>,
) -> Result<ClimateAssetSnapshot, CatalogError> {
    QUERY.read_from(archive, entry, selection, cancel)
}

impl CatalogQuerySession<'_> {
    /// Reads selected climate assets through this Archive session.
    ///
    /// # Errors
    /// Returns DataForge, Archive-change, source-accounting or cancellation errors.
    pub fn read_climate_assets(
        &self,
        selection: LooseDefinitionSelection<'_>,
        cancel: Option<&CancelToken>,
    ) -> Result<ClimateAssetSnapshot, CatalogError> {
        self.parsed(cancel)?.read_climate_assets(selection, cancel)
    }
}

impl ArchiveValuesOnly<'_> {
    /// Reads climate values, opening DataForge only for selected sub-assets with Record links.
    ///
    /// # Errors
    /// Returns DataForge, Archive-change, source-accounting or cancellation errors.
    pub fn read_climate_assets(
        &self,
        selection: LooseDefinitionSelection<'_>,
        cancel: Option<&CancelToken>,
    ) -> Result<LooseDefinitionValues<PlanetClimateAsset>, CatalogError> {
        QUERY.read_archive_values(self.archive, selection, cancel)
    }
}

impl ValuesOnly<'_, '_> {
    /// Reads selected climate assets without assessing field origins or selection completeness.
    ///
    /// # Errors
    /// Returns Archive-change, source-accounting or cancellation errors.
    pub fn read_climate_assets(
        &self,
        selection: LooseDefinitionSelection<'_>,
        cancel: Option<&CancelToken>,
    ) -> Result<LooseDefinitionValues<PlanetClimateAsset>, CatalogError> {
        QUERY.read_values(self.parsed, selection, cancel)
    }
}

impl ParsedCatalogQueries<'_> {
    /// Reads selected climate assets using this parsed DataForge for Record targets.
    ///
    /// # Errors
    /// Returns Archive-change, source-accounting or cancellation errors.
    pub fn read_climate_assets(
        &self,
        selection: LooseDefinitionSelection<'_>,
        cancel: Option<&CancelToken>,
    ) -> Result<ClimateAssetSnapshot, CatalogError> {
        QUERY.read_parsed(self, selection, cancel)
    }
}

fn read(
    archive: &Archive,
    capture: &EntryCapture<'_>,
    ledger: &mut ExportLedger,
    options: &CatalogOptions<'_>,
    selection: LooseDefinitionSelection<'_>,
    lookup: &mut GuidRecordLookup<'_>,
) -> Result<CatalogTable<PlanetClimateAsset>, CatalogError> {
    let mut table =
        planet_climate_asset::read_selected(archive, capture, ledger, options, selection, lookup)?;
    let wanted = requested_terrain_guids(
        table
            .rows
            .iter()
            .flat_map(PlanetClimateAsset::required_shading_guids),
        options.cancel,
    )?;
    let index = TerrainGuidIndex::read(
        archive,
        capture,
        options.cancel,
        options.filter,
        terrain_target_families(),
        &wanted,
    )?;
    for row in &mut table.rows {
        checkpoint(options.cancel)?;
        row.link_shading(&index, capture, ledger)?;
    }
    Ok(table)
}
