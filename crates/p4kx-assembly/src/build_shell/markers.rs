// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Keeps engine attachment nodes without drawing their rigid marker boxes.

use p4kx_model::{Lod, MaterialLibrary, Mesh, Model};

use super::{hierarchy, pair};
use crate::WorldBox;

// Three corner bits encode the high end of each axis. A pair of
// triangles covers a box face if their common edge is its diagonal.
fn corner(bounds: WorldBox, point: [f32; 3]) -> Option<u8> {
    let mut bits = 0;
    for ((value, low), high) in point.into_iter().zip(bounds.min()).zip(bounds.max()) {
        bits <<= 1;
        if value.to_bits() == high.to_bits() {
            bits |= 1;
        } else if value.to_bits() != low.to_bits() {
            return None;
        }
    }
    Some(bits)
}

fn box_faces(positions: &[[f32; 3]], indices: &[u32]) -> Option<()> {
    if positions.len() != 24 || indices.len() != 36 {
        return None;
    }
    let bounds = WorldBox::around(positions.iter().copied())?;
    if bounds.volume() <= 0.0 {
        return None;
    }
    let at = |i: u32| corner(bounds, *positions.get(usize::try_from(i).ok()?)?);
    let mut faces = 0_u8;
    for &[a, b, c, d, e, f] in indices.as_chunks::<6>().0 {
        if a != f || c != d {
            return None;
        }
        let (a, b, c, e) = (at(a)?, at(b)?, at(c)?, at(e)?);
        let diagonal = a ^ c;
        if diagonal.count_ones() != 2 || b ^ e != diagonal || (a ^ b).count_ones() != 1 {
            return None;
        }
        let fixed = 0b111 ^ diagonal;
        if (a ^ b) & fixed != 0 {
            return None;
        }
        let side = fixed.trailing_zeros() * 2 + u32::from(a & fixed != 0);
        faces |= 1 << side;
    }
    (faces == 0b11_11_11).then_some(())
}

fn marker(mesh: &Mesh, library: &MaterialLibrary, finish: &str) -> Option<()> {
    let [range] = mesh.submeshes.as_slice() else {
        return None;
    };
    if mesh.influences.is_some()
        || !library
            .material(range.material_id)?
            .name
            .eq_ignore_ascii_case(finish)
        || mesh.indices.len() != range.index_count
    {
        return None;
    }
    box_faces(&mesh.positions, mesh.submesh_indices(range)?)
}

pub(super) fn find(model: &Model, level: &Lod, library: &MaterialLibrary) -> Option<[usize; 4]> {
    let joint = |parent: &str, name: &str, finish: &str| {
        let index = hierarchy::child(model, hierarchy::unique(model, parent)?, name)?;
        let node = model.nodes.get(index)?;
        let mesh = pair::mesh(level, index)?;
        if node.property("class") != Some("AnimatedJoint")
            || node.property("detach") != Some("True")
            || mesh.origin()?.lod != level.level
        {
            return None;
        }
        marker(mesh, library, finish)?;
        Some(index)
    };
    if model.name.eq_ignore_ascii_case("MISC_Prospector.cga") {
        let thruster = |name| joint(&format!("anim_{name}"), name, "Interior_Trims");
        return Some([
            thruster("dbr_MainThruster_left")?,
            thruster("dbr_MainThruster_right")?,
            thruster("dbr_RetroThruster_left")?,
            thruster("dbr_RetroThruster_right")?,
        ]);
    }
    if model.name.eq_ignore_ascii_case("aegs_tiburon.cga")
        || model.name.eq_ignore_ascii_case("aegs_hammerhead_gs.cga")
    {
        let engine = |parent, name| joint(parent, name, "Pipe_insulation_new");
        return Some([
            engine("Engine_mountA_Left", "dbr_engine_detach_main_top_left")?,
            engine("Engine_mountA_Right", "dbr_engine_detach_main_top_right")?,
            engine("Engine_MountB_Left", "dbr_engine_detach_main_bottom_left")?,
            engine("Engine_MountB_Right", "dbr_engine_detach_main_bottom_right")?,
        ]);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::box_faces;

    #[test]
    fn only_a_complete_flat_sided_box_matches() {
        let corners = [
            [0., 0., 0.],
            [0., 0., 1.],
            [0., 1., 0.],
            [0., 1., 1.],
            [1., 0., 0.],
            [1., 0., 1.],
            [1., 1., 0.],
            [1., 1., 1.],
        ];
        let mut points = corners.repeat(3);
        let mut indices = [
            1, 0, 4, 4, 5, 1, 3, 7, 6, 6, 2, 3, 9, 13, 15, 15, 11, 9, 13, 12, 14, 14, 15, 13, 20,
            16, 18, 18, 22, 20, 16, 17, 19, 19, 18, 16,
        ];
        assert!(box_faces(&points, &indices).is_some());
        assert!(box_faces(&points, &indices[..30]).is_none());
        indices.copy_within(0..6, 6);
        assert!(box_faces(&points, &indices).is_none());
        indices[6..12].copy_from_slice(&[3, 7, 6, 6, 2, 3]);
        points[1][0] = 0.5;
        assert!(box_faces(&points, &indices).is_none());
        points[1][0] = f32::NAN;
        assert!(box_faces(&points, &indices).is_none());
    }
}
