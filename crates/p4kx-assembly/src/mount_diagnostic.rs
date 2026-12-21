// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use thiserror::Error;

/// A missing vehicle mount, class or model and its effect on geometry.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum MountDiagnostic {
    /// A support engine without a mount would intersect the ship's interior.
    #[error("the nose engine has no mount or offset and would sit at the ship origin")]
    EngineMountMissing,
    /// The attachment class is missing but the parent already contains its geometry.
    #[error("the attachment class is absent, its geometry is part of the parent mesh {node}")]
    IntegratedGeometry {
        /// The node with nonempty geometry at the requested level of detail.
        node: String,
    },
    /// A separate model is absent and the engine has an integrated grille at this helper.
    #[error("the file {path} is absent, the engine mesh contains the thruster grille at {helper}")]
    IntegratedThruster {
        /// The absent model path.
        path: String,
        /// The helper on the engine mesh.
        helper: String,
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
            Self::EngineMountMissing => "engine_mount_missing",
            Self::IntegratedGeometry { .. } => "integrated_geometry",
            Self::IntegratedThruster { .. } => "integrated_thruster",
            Self::VehicleClassFallback { .. } => "vehicle_class_fallback",
        }
    }
}
