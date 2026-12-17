// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Resolves the airlock surround whose LOD1 UVs and positions match the LOD0 panel.

use p4kx_model::{Lod, Material, MaterialLibrary};

use crate::indexed_surface;

#[cfg(test)]
mod tests;

const LIBRARY: &str = "objects/spaceships/ships/orig/890jump/orig_890jump_ext";
const PLASTIC_TILE: &str =
    "Objects/spaceships/ships/orig/textures/interior/plastic/plastic_panels_tile_a_diff.tif";
const TRIM: u16 = 23;
const PANEL: u16 = 29;
const TRIM_FLAGS: u32 = 50_331_776;
const TRIM_INDICES: usize = 48 * 3;

// Indexed positions and primary UVs of the surround on Door_L001.
const SURROUND: [u8; 32] = [
    0x12, 0x4f, 0xc4, 0xc3, 0xeb, 0xbc, 0x14, 0x21, 0x24, 0x34, 0x96, 0x8a, 0x6b, 0x0a, 0x67, 0xe3,
    0x3d, 0x7a, 0xd1, 0x2c, 0xc2, 0xe1, 0x9a, 0xf1, 0xf8, 0xe1, 0x2b, 0x91, 0xe0, 0xb3, 0x8e, 0xd8,
];

pub(crate) fn candidate(id: u16, material: &Material) -> bool {
    id == TRIM && material.name.eq_ignore_ascii_case("trim_Unused")
}

fn opaque(material: &Material) -> bool {
    !material.hidden()
        && !material.tinted
        && material.palette.is_none()
        && material.opacity.to_bits() == 1.0_f32.to_bits()
        && material.alpha_test == 0.0
        && material.glow == 0.0
        && material.emissive.into_iter().all(|value| value == 0.0)
}

fn is_panel(panel: &Material) -> bool {
    opaque(panel)
        && panel.name.eq_ignore_ascii_case("Panel_Dark_Grey")
        && panel.shader.eq_ignore_ascii_case("HardSurface")
        && panel.surface_type.eq_ignore_ascii_case("plastic_hollow")
        && panel.layers.len() == 2
        && panel.textures.len() == 2
}

/// The plastic tile's unit diffuse scales its image. The panel carries the flat colour.
pub(crate) fn has_flat_panel_colour(panel: &Material) -> bool {
    let [base, wear] = panel.layers.as_slice() else {
        return false;
    };
    is_panel(panel)
        && panel.wear_blend() == 0.0
        && base.attribute("Name") == Some("Primary")
        && wear.attribute("Name") == Some("Wear")
        && base.palette_entry.is_none()
        && base.attribute("PaletteTint") == Some("0")
        && base.tint().map(f32::to_bits) == [1.0_f32.to_bits(); 3]
        && base.surface.as_ref().is_some_and(|surface| {
            surface.textures.iter().any(|slot| {
                slot.map == p4kx_model::DIFFUSE_SLOT && slot.file.eq_ignore_ascii_case(PLASTIC_TILE)
            })
        })
}

fn matches_library(library: &MaterialLibrary) -> bool {
    let (Some(trim), Some(panel)) = (library.material(TRIM), library.material(PANEL)) else {
        return false;
    };
    !library.single
        && !library.is_empty_slot(TRIM)
        && !library.is_empty_slot(PANEL)
        && candidate(TRIM, trim)
        && opaque(trim)
        && trim.flags.0 == TRIM_FLAGS
        && trim.shader.eq_ignore_ascii_case("Illum")
        && trim.string_gen_mask == "%VERTCOLORS"
        && trim.textures.is_empty()
        && trim.layers.is_empty()
        && trim.diffuse.map(f32::to_bits) == [1.0_f32.to_bits(); 3]
        && is_panel(panel)
        && p4kx_model::material_library_path(&library.path)
            .is_some_and(|path| path.eq_ignore_ascii_case(LIBRARY))
}

pub(crate) fn display_slot(library: &MaterialLibrary, level: &Lod, id: u16) -> Option<u16> {
    if id != TRIM || level.level != 1 || !matches_library(library) {
        return None;
    }
    let mut ranges = level.meshes.iter().flat_map(|mesh| {
        mesh.submeshes
            .iter()
            .filter(|range| range.material_id == TRIM)
            .map(move |range| (mesh, range))
    });
    let (Some((mesh, range)), None) = (ranges.next(), ranges.next()) else {
        return None;
    };
    let indices = mesh.submesh_indices(range)?;
    (indices.len() == TRIM_INDICES && indexed_surface::fingerprint(mesh, indices)? == SURROUND)
        .then_some(PANEL)
}
