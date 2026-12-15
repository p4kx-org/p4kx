// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Verifies the two painted strips on the Freelancer wing flaps.

use p4kx_model::{Lod, MaterialLibrary, Mesh};

use super::pair;

pub(super) const EXTERIOR: &str =
    "Objects/Spaceships/Ships/MISC/Freelancer_v2/misc_freelancer_mis_ext";
pub(super) const GREEN_LIGHT: &str = "metal_painted_green_light";
pub(super) const GREEN_DARK: &str = "metal_painted_green_dark";
const LIGHT: &str = "metal_painted_light";

// Only the trailing strip has all three corners beyond this atlas boundary.
const STRIP_U: f32 = 0.8;

fn surfaces(mesh: &Mesh, library: &MaterialLibrary) -> usize {
    mesh.submeshes
        .iter()
        .filter(|sub| {
            library
                .material(sub.material_id)
                .is_some_and(p4kx_model::Material::is_surface_shader)
        })
        .count()
}

pub(super) fn paint_faces<'a>(
    mesh: &'a Mesh,
    library: &MaterialLibrary,
    role: &str,
) -> Option<&'a [[u32; 3]]> {
    let mut ranges = mesh
        .submeshes
        .iter()
        .filter(|sub| pair::opaque(library, sub.material_id) == Some(role));
    let range = ranges.next()?;
    if ranges.next().is_some() || library.material(range.material_id)?.shader != "HardSurface" {
        return None;
    }
    let (faces, tail) = mesh.submesh_indices(range)?.as_chunks::<3>();
    if !tail.is_empty() || mesh.uvs.len() != mesh.positions.len() {
        return None;
    }
    Some(faces)
}

/// Returns the triangle count of a paint range and the count on its trailing strip.
fn paint(mesh: &Mesh, library: &MaterialLibrary, role: &str) -> Option<(usize, usize)> {
    let faces = paint_faces(mesh, library, role)?;
    let mut strip = 0;
    for face in faces {
        let mut inside = true;
        for &index in face {
            let [u, _] = mesh.uvs.get(index as usize)?;
            inside &= *u > STRIP_U;
        }
        strip += usize::from(inside);
    }
    Some((faces.len(), strip))
}

fn complete(mesh: &Mesh, library: &MaterialLibrary) -> bool {
    surfaces(mesh, library) == 4
        && mesh.submeshes.iter().any(|sub| {
            sub.index_count > 0
                && pair::opaque(library, sub.material_id) == Some("internal_structure")
        })
        && paint(mesh, library, GREEN_LIGHT) == Some((56, 0))
        && paint(mesh, library, GREEN_DARK) == Some((31, 0))
        && paint(mesh, library, LIGHT) == Some((132, 132))
}

pub(super) fn restored(
    [right_node, left_node]: [usize; 2],
    coarse: &Lod,
    fine: &Lod,
    library: &MaterialLibrary,
) -> bool {
    let (Some(right), Some(left)) = (
        pair::mesh(coarse, right_node),
        pair::mesh(coarse, left_node),
    ) else {
        return false;
    };
    // Both strips have 24 triangles, but the left strip shares the adjacent paint range.
    library.path.eq_ignore_ascii_case(EXTERIOR)
        && pair::usable(right, library)
        && pair::usable(left, library)
        && surfaces(right, library) == 3
        && surfaces(left, library) == 2
        && paint(right, library, GREEN_LIGHT) == Some((24, 0))
        && paint(right, library, GREEN_DARK) == Some((12, 0))
        && paint(right, library, LIGHT) == Some((24, 24))
        && paint(left, library, GREEN_LIGHT) == Some((25, 0))
        && paint(left, library, GREEN_DARK) == Some((35, 24))
        && [right_node, left_node]
            .into_iter()
            .all(|node| pair::mesh(fine, node).is_some_and(|mesh| complete(mesh, library)))
}
