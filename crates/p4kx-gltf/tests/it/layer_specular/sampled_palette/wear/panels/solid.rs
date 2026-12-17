// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks one metallic colour on opaque surfaces without a stencil.

use super::{DIFFUSE, OTHER, REFLECTIVE, dielectric_layer, panel_status, tile, top_coat};
use crate::layer_specular::preview;
use crate::scene_support::{self, TestResult};
use p4kx_model::{TintEntry, TintPalette};
use p4kx_testkit::TestMtlMaterial;

fn solo() -> TestMtlMaterial {
    preview::painted_hull().string_gen_mask("%VERTCOLORS%USE_DAMAGE_MAP%USE_DETAIL_MAPS")
}

#[test]
fn a_normal_map_alone_cannot_tint_brushed_metal() -> TestResult {
    let metal = dielectric_layer("brushed")
        .diffuse([0.0; 3])
        .texture("TexSlot2", "objects/test/brushed_ddna.dds");
    let bronze = TintEntry {
        tint: [0.0546, 0.0415, 0.0328],
        specular: [0.275, 0.209, 0.165],
        ..REFLECTIVE
    };
    let palette = TintPalette::new("bronze", [bronze; 3], [1.0; 3]);
    for (parent, base, reflected) in [
        (solo(), metal.clone(), true),
        (solo(), tile(DIFFUSE), true),
        (top_coat("Wear", "0", "0"), metal.clone(), true),
        (top_coat("Wear", "0.5", "0"), metal.clone(), false),
        (top_coat("Wear", "bad", "0"), metal.clone(), false),
        (solo().opacity(0.5), metal.clone(), false),
        (solo().texture("TexSlot1", OTHER), metal.clone(), false),
        (solo(), metal.clone().diffuse([0.2, 0.1, 0.3]), false),
        (solo(), metal.texture("TexSlot1", OTHER), false),
    ] {
        let status = panel_status(parent, &base, &tile(OTHER));
        let raw = status
            .library()
            .and_then(|lib| lib.material(1))
            .ok_or("tile")?;
        let paint = palette.apply(raw).ok_or("paint")?;
        let flat = p4kx_gltf::base_colour_factor(&paint);
        assert_eq!(
            scene_support::close(flat, bronze.specular),
            reflected,
            "{flat:?}"
        );
        if reflected {
            assert!(scene_support::close(
                flat,
                p4kx_gltf::preview_base(&paint, false).0
            ));
        }
    }
    Ok(())
}
