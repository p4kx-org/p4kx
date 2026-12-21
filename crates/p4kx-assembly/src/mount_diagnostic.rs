// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use thiserror::Error;

/// How a vehicle mount obtains geometry for a missing class.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum MountDiagnostic {
    /// The attachment class is missing but the parent already contains its geometry.
    #[error("the attachment class is absent, its geometry is part of the parent mesh {node}")]
    IntegratedGeometry {
        /// The node with nonempty geometry at the requested level of detail.
        node: String,
    },
    /// A shared vehicle attachment supplies the missing station-specific class.
    #[error("the class {requested} is absent, using {selected} with {model}")]
    VehicleClassFallback {
        /// The class requested by the Loadout.
        requested: &'static str,
        /// The class providing the ports and material.
        selected: String,
        /// The model selected for this station.
        model: String,
    },
}

impl MountDiagnostic {
    pub(crate) const fn code(&self) -> &'static str {
        match self {
            Self::IntegratedGeometry { .. } => "integrated_geometry",
            Self::VehicleClassFallback { .. } => "vehicle_class_fallback",
        }
    }
}
