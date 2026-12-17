// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Detects triangular gaps with both a mirrored face and a finer source face.

use std::collections::{BTreeMap, BTreeSet};

use p4kx_model::{Lod, MaterialLibrary, Model};

use super::coverage::compound::Section;
use super::split_panel::{self, Triangle};
use super::{hierarchy, pair, panels};
use crate::world_box::transform_point;

const EXTERIOR: &str = "Objects/Spaceships/Ships/DRAK/Cutlass/Cutlass_Red/DRAK_Cutlass_Red.mtl";
const PAINT: &str = "Paint_Dark_Grey";
// Packed positions can differ by a fraction of a millimetre between detail levels.
const TOLERANCE_METRES: f32 = 0.001;
type Point = [u32; 3];
type Face = [[f32; 3]; 3];

fn boundary(faces: &BTreeSet<Triangle>) -> BTreeMap<Point, BTreeSet<Point>> {
    let mut edges = BTreeMap::new();
    for &[a, b, c] in faces {
        for edge in [(a, b), (a, c), (b, c)] {
            edges
                .entry(edge)
                .and_modify(|single| *single = false)
                .or_insert(true);
        }
    }
    let mut border = BTreeMap::<_, BTreeSet<_>>::new();
    for ((a, b), single) in edges {
        if single {
            border.entry(a).or_default().insert(b);
        }
    }
    border
}

fn matches(target: &Face, source: &Face) -> bool {
    let close = |a: &[f32; 3], b: &[f32; 3]| {
        a.iter().zip(b).map(|(x, y)| (x - y).powi(2)).sum::<f32>() <= TOLERANCE_METRES.powi(2)
    };
    target.iter().all(|a| source.iter().any(|b| close(a, b)))
        && source.iter().all(|b| target.iter().any(|a| close(a, b)))
}

fn filled(
    outer: &BTreeSet<Triangle>,
    all: &BTreeSet<Triangle>,
    reference: &BTreeSet<Triangle>,
    world: impl Fn(Triangle) -> Face,
) -> bool {
    let border = boundary(outer);
    for (&a, adjacent) in &border {
        for &b in adjacent {
            let Some(other) = border.get(&b) else {
                continue;
            };
            for &c in adjacent.intersection(other) {
                let key = [a, b, c];
                if all.contains(&key) {
                    continue;
                }
                let hole = world(key);
                let mirror = hole.map(|[x, y, z]| [-x, y, z]);
                if !matches(&hole, &mirror)
                    && outer.iter().any(|&tri| matches(&mirror, &world(tri)))
                    && reference.iter().any(|&tri| matches(&hole, &world(tri)))
                {
                    return true;
                }
            }
        }
    }
    false
}

pub(super) fn is_cutlass_red(model: &Model, library: &MaterialLibrary) -> bool {
    model.name.eq_ignore_ascii_case("DRAK_Cutlass_Red.cga")
        && library.path.eq_ignore_ascii_case(EXTERIOR)
}

pub(super) fn missing(model: &Model, coarse: &Lod, library: &MaterialLibrary) -> Option<usize> {
    if coarse.level != 3 || !is_cutlass_red(model, library) {
        return None;
    }
    let parent = hierarchy::unique(model, "DRAK_Cutlass_Red")?;
    let body = hierarchy::child(model, parent, "Body")?;
    let mesh = pair::mesh(coarse, body)?;
    (mesh.origin()?.lod == coarse.level
        && mesh
            .submeshes
            .iter()
            .any(|sub| pair::two_sided(library, sub.material_id, PAINT)))
    .then_some(body)
}

pub(super) fn restored(
    model: &Model,
    body: usize,
    coarse: &Lod,
    fine: &Lod,
    library: &MaterialLibrary,
) -> Option<usize> {
    let section = panels::section(model, body, coarse, fine, library)?;
    repaired(&section, library)?.then_some(body)
}

pub(super) fn repaired(section: &Section<'_>, library: &MaterialLibrary) -> Option<bool> {
    let outer = split_panel::triangles(section.coarse, library, PAINT)?;
    let reference = split_panel::triangles(section.fine, library, PAINT)?;
    let (faces, tail) = section.coarse.indices.as_chunks::<3>();
    if !tail.is_empty() {
        return None;
    }
    let all = faces
        .iter()
        .map(|&face| split_panel::triangle(section.coarse, face))
        .collect::<Option<BTreeSet<_>>>()?;
    let world =
        |tri: Triangle| tri.map(|point| transform_point(&section.frame, point.map(f32::from_bits)));
    Some(filled(&outer, &all, &reference, world))
}

#[cfg(test)]
mod tests {
    use super::{Face, Triangle, filled};

    fn key(face: Face) -> Triangle {
        let mut points = face.map(|p| p.map(f32::to_bits));
        points.sort_unstable();
        points
    }

    #[test]
    fn only_a_missing_face_confirmed_on_both_sources_closes_the_gap() {
        let [a, b, c] = [[1., 0., 0.], [2., 0., 0.], [1., 1., 0.]];
        let rim = [
            key([a, b, [1., -1., 0.]]),
            key([b, c, [2., 1., 0.]]),
            key([a, c, [0., 0., 0.]]),
        ];
        let mut outer = std::collections::BTreeSet::from(rim);
        let reference = [key([a, b, [1., 1., 0.0004]])].into();
        let world = |tri: Triangle| tri.map(|point| point.map(f32::from_bits));
        assert!(!filled(&outer, &outer, &reference, world));
        outer.insert(key([a, b, c].map(|[x, y, z]| [-x, y, z])));
        assert!(filled(&outer, &outer, &reference, world));
        assert!(!filled(&outer, &outer, &outer, world));
        let mut covered = outer.clone();
        covered.insert(key([a, b, c]));
        assert!(!filled(&outer, &covered, &reference, world));
        assert!(!filled(&covered, &covered, &reference, world));
    }
}
