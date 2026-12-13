// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Direct material surface declarations at physical XML positions.

use p4kx_extraction::cryxml::SourceElement;
use p4kx_extraction::{Archive, ArchiveWatch, CancelToken, SourceEncryption};

use crate::CatalogError;
use crate::catalog_queries::asset_query::{self, AssetReadError};
use crate::catalog_query_session;

/// One selected material and its immediate submaterial slots in document order.
#[derive(Debug)]
#[non_exhaustive]
pub struct MaterialSurfaces {
    /// Original Entry index within the supplied Archive.
    pub entry_index: usize,
    /// Encryption marker covering this document.
    pub encryption: SourceEncryption,
    /// Root material, followed by direct material slots.
    pub materials: Vec<MaterialSurface>,
}

/// Original attributes preserve absence, explicit empty strings and repetitions.
#[derive(Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct MaterialSurface {
    /// Physical `SubMaterials` and child element ordinals, absent at the root.
    pub slot: Option<(usize, usize)>,
    /// Authored Name values.
    pub names: Vec<String>,
    /// Authored `SurfaceType` values.
    pub surface_types: Vec<String>,
}

/// Reads an MTL selected by physical Entry index, including invisible proxy slots.
///
/// Pass each candidate from the geology material reference separately.
///
/// # Errors
/// Returns an error for an invalid selection, Archive change, failed read, malformed XML or cancellation.
pub fn read_material_surfaces(
    archive: &Archive,
    entry_index: usize,
    cancel: Option<&CancelToken>,
) -> Result<MaterialSurfaces, AssetReadError> {
    let watch = ArchiveWatch::new(archive);
    watch.check().map_err(CatalogError::from)?;
    let entry = asset_query::selected(archive, entry_index, "mtl")?;
    let (encryption, bytes) = asset_query::payload(archive, entry, cancel)?;
    let document = asset_query::document(entry, &bytes, "Material")?;
    let root = document.root();
    let mut materials = vec![surface(root, None)];
    for (section, group) in asset_query::children(root, "SubMaterials") {
        for (ordinal, element) in asset_query::children(group, "Material") {
            catalog_query_session::checkpoint(cancel)?;
            materials.push(surface(element, Some((section, ordinal))));
        }
    }
    catalog_query_session::checkpoint(cancel)?;
    watch.check().map_err(CatalogError::from)?;
    Ok(MaterialSurfaces {
        entry_index,
        encryption,
        materials,
    })
}

fn surface(element: SourceElement<'_>, slot: Option<(usize, usize)>) -> MaterialSurface {
    MaterialSurface {
        slot,
        names: asset_query::values(element, "Name"),
        surface_types: asset_query::values(element, "SurfaceType"),
    }
}
