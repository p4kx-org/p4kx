// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_model::{LodSelection, MaterialReading, PositionBox};

use super::{Coordinates, ModelSource};
use crate::{ConversionError, PathIndex, ProvenanceMode, TextureVerdicts};

impl ModelSource {
    /// Reads an Archive model listing with original node, bone and material field evidence.
    ///
    /// # Errors
    /// Returns the original model-read or receipt-recording error.
    pub fn from_index_with_listing_origins(
        index: &PathIndex<'_>,
        path: &str,
        verdicts: &TextureVerdicts,
    ) -> Result<Self, ConversionError> {
        Self::from_index_with_listing_provenance(index, path, verdicts, ProvenanceMode::Full)
    }

    /// Reads an Archive model listing with the selected source detail profile.
    ///
    /// # Errors
    /// Returns the original model-read or evidence-recording error.
    pub fn from_index_with_listing_provenance(
        index: &PathIndex<'_>,
        path: &str,
        verdicts: &TextureVerdicts,
        mode: ProvenanceMode,
    ) -> Result<Self, ConversionError> {
        Self::read_archive(
            index,
            path,
            LodSelection::All,
            PositionBox::default(),
            MaterialReading::Plain,
            verdicts,
            Coordinates::Listing(mode),
        )
    }
}
