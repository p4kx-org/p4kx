// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::io;

use super::{ModelFieldOrigins, ModelInfo};
use crate::{AnimationListing, ModelSource};

impl<'a> ModelInfo<'a> {
    /// Describes the model with original node, bone, mesh, chunk and animation evidence.
    ///
    /// # Errors
    /// Returns invalid evidence positions or an invalid source inventory.
    pub fn of_listing_with_submesh_origins(
        source: &'a ModelSource,
        listing: &AnimationListing,
    ) -> io::Result<Self> {
        Self::of_listing_with_provenance(source, listing, crate::ProvenanceMode::Full)
    }

    /// Describes a listing with the selected source detail profile.
    ///
    /// # Errors
    /// Returns invalid evidence positions or an invalid source inventory.
    pub fn of_listing_with_provenance(
        source: &'a ModelSource,
        listing: &AnimationListing,
        mode: crate::ProvenanceMode,
    ) -> io::Result<Self> {
        let mut info = Self::of_listing(source, listing);
        let origins = ModelFieldOrigins::capture(source, &info.material_ids, listing, mode)?;
        info.field_origins = Some(origins);
        Ok(info)
    }
}
