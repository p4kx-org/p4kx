// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;
use std::sync::LazyLock;

use crate::name_hash;

/// How a skin parameter is stored in the character file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CosmeticKind {
    /// A floating-point shader input.
    Scalar,
    /// A packed sRGB diffuse colour.
    Colour,
    /// A positive little-endian tile count in the colour array.
    TileCount,
    /// A signed little-endian UV offset in the colour array.
    Offset,
    /// The common opacity of a layer without per-channel opacities.
    LayerOpacity,
}

// Colour identifiers in the CHF differ from the shader's float parameter hashes.
const DIFFUSE_IDS: [[u32; 3]; 3] = [
    [0xb29b_1d90, 0xe323_0e2f, 0x2ec0_e736],
    [0x1a08_1a93, 0x4bb0_092c, 0x8653_e035],
    [0x7d86_e792, 0x2c3e_f42d, 0xe1dd_1d34],
];

type Parameters = BTreeMap<u32, (String, CosmeticKind)>;

fn parameters() -> Parameters {
    let mut params = Parameters::new();
    for name in [
        "FrecklesAmount",
        "FrecklesOpacity",
        "SunSpotsAmount",
        "SunSpotsOpacity",
        "TattooAge",
        "TattooHueRotation",
        "TattooMirror",
    ] {
        params.insert(name_hash(name), (name.to_owned(), CosmeticKind::Scalar));
    }
    for prefix in ["Tattoo", "Makeup1", "Makeup2", "Makeup3"] {
        for axis in ['U', 'V'] {
            let offset = format!("{prefix}Offset{axis}");
            params.insert(name_hash(&offset), (offset, CosmeticKind::Offset));
            let tiles = format!("{prefix}NumTiles{axis}");
            params.insert(name_hash(&tiles), (tiles, CosmeticKind::TileCount));
        }
    }
    for (index, colours) in DIFFUSE_IDS.into_iter().enumerate() {
        let prefix = format!("Makeup{}", index + 1);
        let opacity = format!("{prefix}Opacity");
        params.insert(name_hash(&opacity), (opacity, CosmeticKind::LayerOpacity));
        let cavity = format!("{prefix}CavityWeight");
        params.insert(name_hash(&cavity), (cavity, CosmeticKind::Scalar));
        for (channel, id) in ['R', 'G', 'B'].into_iter().zip(colours) {
            let diffuse = format!("{prefix}Diffuse{channel}");
            params.insert(id, (diffuse, CosmeticKind::Colour));
            for property in ["Metalness", "Smoothness", "Opacity"] {
                let name = format!("{prefix}{property}{channel}");
                params.insert(name_hash(&name), (name, CosmeticKind::Scalar));
            }
        }
    }
    params
}

/// Returns skin shader input names and encodings by CHF parameter identifier.
#[must_use]
pub fn cosmetic_parameters() -> &'static BTreeMap<u32, (String, CosmeticKind)> {
    static TABLE: LazyLock<Parameters> = LazyLock::new(parameters);
    &TABLE
}
