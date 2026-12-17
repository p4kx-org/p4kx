// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Identifies an unpainted wing decal together with the opaque surfaces underneath.

use p4kx_model::{Lod, Material, MaterialLibrary, Mesh};
use sha2::{Digest, Sha256};

use crate::indexed_surface;

#[cfg(test)]
mod tests;

const DECAL: u16 = 29;
const DECAL_INDICES: usize = 14 * 3;
const DECAL_FLAGS: u32 = 0x0300_0080;
const BACKING: [(u16, &str); 2] = [(1, "hull_metal_a"), (3, "hull_metal_c")];
const LIBRARIES: [&str; 2] = [
    "objects/spaceships/ships/anvl/hornet/f7cm/anvl_hornet_f7cm",
    "objects/spaceships/ships/anvl/hornet/f7cm/anvl_hornet_f7cm_valentines",
];

// Each digest covers the indexed position and UV fingerprints of the decal and both hull ranges.
const WING: [[u8; 32]; 3] = [
    [
        0x72, 0x81, 0xe2, 0xea, 0x0d, 0xf5, 0xd3, 0x3c, 0xf4, 0x3e, 0xdd, 0xf3, 0x58, 0x3f, 0x89,
        0x37, 0x9b, 0x5e, 0x56, 0xe4, 0xb7, 0x75, 0x5d, 0x04, 0x41, 0x26, 0xf6, 0xf6, 0x04, 0xa9,
        0x89, 0xb5,
    ],
    [
        0x07, 0x5f, 0x56, 0xf1, 0xa9, 0xeb, 0x88, 0xf5, 0x9d, 0x8a, 0x4f, 0xa1, 0x3f, 0xd9, 0xea,
        0x49, 0x63, 0x79, 0xfa, 0xac, 0xf8, 0x21, 0x97, 0xd9, 0x3f, 0x96, 0xfa, 0x3d, 0x50, 0x0d,
        0x5c, 0x97,
    ],
    [
        0x62, 0x7e, 0x81, 0xd9, 0x23, 0xb2, 0x09, 0xdc, 0xea, 0x22, 0x0b, 0x89, 0x9e, 0x54, 0xeb,
        0x18, 0x58, 0xf1, 0x2d, 0xef, 0xe2, 0xb1, 0xaa, 0x6b, 0x73, 0xb2, 0x37, 0x9c, 0x06, 0xbf,
        0x34, 0xa9,
    ],
];

pub(crate) fn candidate(id: u16, material: &Material) -> bool {
    id == DECAL && material.name.eq_ignore_ascii_case("SubMtl30")
}

fn unpainted(material: &Material) -> bool {
    candidate(DECAL, material)
        && material.shader.eq_ignore_ascii_case("Illum")
        && material.flags.0 == DECAL_FLAGS
        && material.string_gen_mask.is_empty()
        && material.surface_type.is_empty()
        && material.textures.is_empty()
        && material.layers.is_empty()
        && material.palette.is_none()
        && !material.tinted
        && material.diffuse.map(f32::to_bits) == [1.0_f32.to_bits(); 3]
        && material.specular.into_iter().all(|value| value == 0.0)
        && material.emissive.into_iter().all(|value| value == 0.0)
        && material.opacity.to_bits() == 1.0_f32.to_bits()
        && material.glow == 0.0
        && material.alpha_test == 0.0
        && matches!(material.public_params.as_slice(), [(key, value)] if key == "AlphaGlowCutoff" && value == "0")
}

fn has_backing(library: &MaterialLibrary) -> bool {
    BACKING.iter().all(|&(id, name)| {
        !library.is_empty_slot(id)
            && library.material(id).is_some_and(|material| {
                material.name.eq_ignore_ascii_case(name)
                    && material.shader.eq_ignore_ascii_case("HardSurface")
                    && !material.hidden()
                    && material.opacity.to_bits() == 1.0_f32.to_bits()
                    && material.alpha_test == 0.0
            })
    })
}

fn matches_library(library: &MaterialLibrary) -> bool {
    !library.single
        && !library.is_empty_slot(DECAL)
        && library.material(DECAL).is_some_and(unpainted)
        && p4kx_model::material_library_path(&library.path)
            .is_some_and(|path| LIBRARIES.iter().any(|name| path.eq_ignore_ascii_case(name)))
        && has_backing(library)
}

fn fingerprint(mesh: &Mesh, overlay: &[u32]) -> Option<[u8; 32]> {
    let mut hash = Sha256::new();
    hash.update(indexed_surface::fingerprint(mesh, overlay)?);
    for (id, _) in BACKING {
        let mut ranges = mesh
            .submeshes
            .iter()
            .filter(|range| range.material_id == id);
        let (Some(range), None) = (ranges.next(), ranges.next()) else {
            return None;
        };
        hash.update(indexed_surface::fingerprint(
            mesh,
            mesh.submesh_indices(range)?,
        )?);
    }
    Some(hash.finalize().into())
}

/// Returns the slot occupied exclusively by an empty decal above a verified painted surface.
#[must_use]
pub fn empty_decal_slot(library: &MaterialLibrary, level: &Lod) -> Option<u16> {
    let expected = WING.get(usize::try_from(level.level).ok()?)?;
    if !matches_library(library) {
        return None;
    }
    let mut ranges = level.meshes.iter().flat_map(|mesh| {
        mesh.submeshes
            .iter()
            .filter(|range| range.material_id == DECAL)
            .map(move |range| (mesh, range))
    });
    let (Some((mesh, range)), None) = (ranges.next(), ranges.next()) else {
        return None;
    };
    if range.index_count != DECAL_INDICES {
        return None;
    }
    (fingerprint(mesh, mesh.submesh_indices(range)?)? == *expected).then_some(DECAL)
}
