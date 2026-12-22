// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! The Railen cargo rack keeps its painted mesh behind the clipped air shield.

use std::error::Error;

use p4kx_render::{AssemblyPieceSource, MaterialSuppressionEffect, MaterialSuppressionReason};
use p4kx_settings::ModelMaterials;

use super::ship::Ship;

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn railen_air_shield_leaves_the_rack_visible() -> Result<(), Box<dyn Error>> {
    for mode in [ModelMaterials::Colours, ModelMaterials::Textures] {
        let ship = Ship::exterior("GAMA_Railen", 1, mode)?;
        let (index, rack) = ship
            .assembly
            .parts()
            .iter()
            .enumerate()
            .find(|(_, part)| part.name().starts_with("hardpoint_cargo_rack/"))
            .ok_or("missing cargo rack")?;
        let source = AssemblyPieceSource::Part(index);
        let library = rack.materials().library().ok_or("missing rack library")?;
        let slot = |name| {
            library
                .materials
                .iter()
                .position(|material| material.name == name)
                .ok_or("missing rack material")
        };
        let shield = slot("Glow_Airshield_Alpha")?;
        let paint = slot("Paint_Base")?;
        assert!(
            ship.scene.material_suppressions().any(|entry| {
                entry.source() == source
                    && entry.slot() == shield
                    && entry.reason() == MaterialSuppressionReason::Hidden
                    && entry.effect() == MaterialSuppressionEffect::DrawRange
            }),
            "the air shield must be clipped in {mode:?}"
        );
        let piece = ship
            .scene
            .placed_inputs()
            .find(|piece| piece.source() == source)
            .ok_or("cargo rack missing from the draw list")?;
        assert!(
            piece.material_slots().any(|id| id == paint),
            "rack paint in {mode:?}"
        );
        assert!(
            !piece.material_slots().any(|id| id == shield),
            "shield in {mode:?}"
        );
    }
    Ok(())
}
