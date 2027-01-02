// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use serde::{Deserialize, Serialize};

/// Authored optical parameters in the source kilometre convention.
#[derive(Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub(super) struct Atmosphere {
    #[serde(rename(deserialize = "General", serialize = "geometry"))]
    general: General,
    #[serde(rename(deserialize = "Rayleigh"))]
    rayleigh: Scattering,
    #[serde(rename(deserialize = "Mie"))]
    mie: Scattering,
    #[serde(rename(deserialize = "Absorption"))]
    absorption: Absorption,
    #[serde(rename(deserialize = "Shading"))]
    shading: Shading,
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub cloud_layer: Option<CloudLayer>,
}

#[derive(Deserialize, Serialize)]
struct General {
    #[serde(rename(deserialize = "AtmoHeight", serialize = "heightKm"))]
    height: f64,
}

#[derive(Deserialize, Serialize)]
struct Scattering {
    #[serde(rename(deserialize = "HeightScale", serialize = "scaleHeightKm"))]
    scale_height: f64,
    #[serde(rename(deserialize = "Beta", serialize = "betaPerKm"))]
    beta: [f64; 3],
    #[serde(
        rename(deserialize = "G", serialize = "anisotropy"),
        skip_serializing_if = "Option::is_none"
    )]
    asymmetry: Option<f64>,
}

#[derive(Deserialize, Serialize)]
struct Absorption {
    #[serde(rename(deserialize = "LayerHeight", serialize = "layerHeightKm"))]
    height: f64,
    #[serde(rename(deserialize = "LayerThickness", serialize = "thicknessKm"))]
    thickness: f64,
    #[serde(rename(deserialize = "Beta", serialize = "betaPerKm"))]
    beta: [f64; 3],
}

#[derive(Deserialize, Serialize)]
struct Shading {
    #[serde(rename(deserialize = "InscatterTint", serialize = "inscatterTint"))]
    tint: [f64; 3],
}

#[derive(Deserialize, Serialize)]
pub(super) struct CloudLayer {
    #[serde(rename(deserialize = "Enabled"), skip_serializing)]
    pub enabled: bool,
    #[serde(rename(deserialize = "MinCloudHeight", serialize = "baseKm"))]
    base: f64,
    #[serde(rename(deserialize = "MaxCloudHeight", serialize = "topKm"))]
    top: f64,
}
