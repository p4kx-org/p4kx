// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::Path;

use p4kx_model::{LodSelection, MaterialReading};

use super::ModelSource;
use crate::ConversionError;
use crate::model_info_materials::receipt::{MaterialEvidence, Observations};

impl ModelSource {
    /// Adds unknown archive lineage to the material fields of a model read from disk.
    ///
    /// # Errors
    /// Returns an error if field origins could not be recorded.
    pub fn from_file_with_material_receipt(path: &Path) -> Result<Self, ConversionError> {
        Self::from_file_with_material_provenance(path, crate::ProvenanceMode::Full)
    }

    /// Reads a standalone model with the selected material evidence profile.
    ///
    /// # Errors
    /// Returns an error if field origins could not be recorded.
    pub fn from_file_with_material_provenance(
        path: &Path,
        mode: crate::ProvenanceMode,
    ) -> Result<Self, ConversionError> {
        let mut source = Self::from_file_reading(path, LodSelection::All, MaterialReading::Plain)?;
        source.material_evidence = Observations::default()
            .project(&source.model, None, None, mode)?
            .map(MaterialEvidence::Listing);
        Ok(source)
    }
}
