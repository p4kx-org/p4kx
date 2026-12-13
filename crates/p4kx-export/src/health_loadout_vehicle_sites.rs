// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::{Arc, OnceLock};

use p4kx_extraction::{ProvenanceMode, SourceLocation, SourceUse, SourceUseRole};

use super::VehicleXmlInputs;
use crate::CatalogError;
use crate::catalog_read::original::{EntryFrame, OriginalDatum};

/// Shares the directory path for sites of one selected XML operation in one marker query.
#[derive(Debug, Clone, Default)]
pub(super) struct VehicleXmlSites(OnceLock<Arc<BoundVehicleXml>>);

#[derive(Debug)]
struct BoundVehicleXml {
    frame: Arc<EntryFrame>,
    inputs: VehicleXmlInputs,
    path: SourceUse,
}

impl VehicleXmlSites {
    pub(super) fn recorded(
        &self,
        frame: &Arc<EntryFrame>,
        location: Option<&SourceLocation>,
        role: SourceUseRole,
        read: impl FnOnce() -> Result<VehicleXmlInputs, CatalogError>,
    ) -> Result<OriginalDatum<()>, CatalogError> {
        // Full inventories must register the path in the current batch.
        if frame.sources().provenance_mode() == ProvenanceMode::Full {
            return read()?.recorded(location, role);
        }
        if let Some(bound) = self.0.get() {
            if !Arc::ptr_eq(frame, &bound.frame) {
                return read()?.recorded(location, role);
            }
            return bound.inputs.recorded_at(bound.path.clone(), location, role);
        }
        let inputs = read()?;
        let path = inputs.path()?;
        let datum = inputs.recorded_at(path.clone(), location, role)?;
        self.0.get_or_init(|| {
            Arc::new(BoundVehicleXml {
                frame: Arc::clone(frame),
                inputs,
                path,
            })
        });
        Ok(datum)
    }
}
