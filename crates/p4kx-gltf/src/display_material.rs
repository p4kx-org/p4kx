// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Resolves static material bindings without changing the model's source indices.

use p4kx_model::{Lod, MaterialLibrary};

use crate::{airlock_trim, empty_decal, indexed_surface, texture_roles};

const EMPTY_DISPLAY: u16 = 21;
const LADDER_DECAL: u16 = 27;
const LADDER_C_INDICES: usize = 10 * 3;
const LADDER_D_INDICES: usize = 12 * 3;
const LIBRARIES: [&str; 2] = [
    "objects/spaceships/ships/aegs/sabre/sabre_raven",
    "objects/spaceships/ships/aegs/sabre/sabre_raven_wikelo_a",
];
const DIFFUSE: &str = "objects/spaceships/ships/aegs/retaliator/textures/diff_decals_diff.dds";
const NORMAL: &str = "objects/spaceships/ships/aegs/retaliator/textures/diff_decals_ddna.dds";

// Each LOD1 pair has the same indexed UVs and normals as the two LOD0 decal ranges.
const FIREBIRD: [[u8; 32]; 2] = [
    [
        0xf8, 0x45, 0x8f, 0x63, 0xad, 0xf6, 0x8b, 0xd7, 0xc9, 0x9c, 0x06, 0x51, 0x14, 0x0e, 0xcb,
        0xd4, 0x57, 0xf4, 0xb6, 0x6c, 0x64, 0x77, 0xbf, 0xbb, 0xe4, 0x30, 0xb8, 0x88, 0x45, 0x96,
        0x8c, 0x74,
    ],
    [
        0x99, 0x6a, 0x3c, 0xbb, 0xad, 0xcb, 0xa4, 0x3f, 0x03, 0x80, 0xa5, 0x08, 0x62, 0x31, 0x51,
        0xf4, 0x56, 0xf8, 0x41, 0xd9, 0xf0, 0x8f, 0x72, 0xbd, 0xc4, 0xbf, 0x02, 0xfb, 0xcb, 0xf8,
        0x4c, 0xca,
    ],
];
const PEREGRINE: [[u8; 32]; 2] = [
    [
        0xb1, 0x5a, 0xb6, 0xf7, 0xe1, 0xe1, 0x80, 0xb2, 0xf7, 0x37, 0x38, 0xe7, 0x6f, 0x77, 0xfb,
        0xed, 0xd5, 0x18, 0xa6, 0xd4, 0xc8, 0xf1, 0xe7, 0xe9, 0xee, 0x18, 0xbd, 0x33, 0xa1, 0xa0,
        0xf4, 0x43,
    ],
    [
        0xb2, 0xfe, 0xc5, 0x15, 0xdd, 0x80, 0x7c, 0x14, 0xad, 0x25, 0xa1, 0x88, 0xa2, 0x1b, 0x81,
        0xe7, 0x7a, 0xe3, 0xbd, 0xff, 0xb1, 0x95, 0x9b, 0xf4, 0x7d, 0x27, 0x1d, 0xf1, 0x99, 0xee,
        0xa7, 0x69,
    ],
];

/// Returns whether a cached surface for this slot needs the model's geometry as part of its key.
#[must_use]
pub fn display_needs_geometry(library: &MaterialLibrary, id: u16) -> bool {
    library.material(id).is_none_or(|material| {
        material.shader.eq_ignore_ascii_case("UIPlane")
            || empty_decal::candidate(id, material)
            || airlock_trim::candidate(id, material)
    })
}

/// Returns the display material ID for a raw ID shared by all its ranges at this level.
#[must_use]
pub fn display_material_id(library: &MaterialLibrary, level: &Lod, id: u16) -> u16 {
    if id == EMPTY_DISPLAY && level.level == 1 && matches_library(library) && matches_ladder(level)
    {
        LADDER_DECAL
    } else {
        airlock_trim::display_slot(library, level, id).unwrap_or(id)
    }
}

fn matches_library(library: &MaterialLibrary) -> bool {
    if library.single || library.is_empty_slot(EMPTY_DISPLAY) || library.is_empty_slot(LADDER_DECAL)
    {
        return false;
    }
    let (Some(source), Some(target)) = (
        library.material(EMPTY_DISPLAY),
        library.material(LADDER_DECAL),
    ) else {
        return false;
    };
    if !source.shader.eq_ignore_ascii_case("UIPlane")
        || !source.name.eq_ignore_ascii_case("RTT_Hud")
        || !source.textures.is_empty()
        || !source.layers.is_empty()
        || source.palette.is_some()
        || source.hidden()
        || source.diffuse.map(f32::to_bits) != [1.0_f32.to_bits(); 3]
        || source.opacity.to_bits() != 0.99_f32.to_bits()
        || !target.shader.eq_ignore_ascii_case("MeshDecal")
        || !target.name.eq_ignore_ascii_case("Decal_Diffuse_B")
        || target.alpha_test.to_bits() != 0.05_f32.to_bits()
        || target.opacity.to_bits() != 0.75_f32.to_bits()
        || target.hidden()
        || target.palette.is_some()
        || target.textures.len() != 2
    {
        return false;
    }
    let Some(path) = p4kx_model::material_library_path(&library.path) else {
        return false;
    };
    if !LIBRARIES.iter().any(|name| path.eq_ignore_ascii_case(name)) {
        return false;
    }
    let maps = texture_roles::sources(target);
    maps.diffuse
        .is_some_and(|map| map.path.eq_ignore_ascii_case(DIFFUSE))
        && maps
            .normal
            .is_some_and(|map| map.path.eq_ignore_ascii_case(NORMAL))
}

fn matches_ladder(level: &Lod) -> bool {
    let mut ranges = level.meshes.iter().flat_map(|mesh| {
        mesh.submeshes
            .iter()
            .filter(|range| range.material_id == EMPTY_DISPLAY)
            .map(move |range| (mesh, range))
    });
    let (Some((first, a)), Some((second, b)), None) = (ranges.next(), ranges.next(), ranges.next())
    else {
        return false;
    };
    if first.node == second.node
        || a.index_count != LADDER_C_INDICES
        || b.index_count != LADDER_D_INDICES
    {
        return false;
    }
    let (Some(left), Some(right)) = (
        first
            .submesh_indices(a)
            .and_then(|indices| indexed_surface::fingerprint(first, indices)),
        second
            .submesh_indices(b)
            .and_then(|indices| indexed_surface::fingerprint(second, indices)),
    ) else {
        return false;
    };
    matches!([left, right], FIREBIRD | PEREGRINE)
}
