// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Selects mirrored wing surfaces and the joined sections of the Freelancer hull.

use std::collections::BTreeSet;

use p4kx_model::{Lod, MaterialLibrary, Mesh, Model};

use super::coverage::compound::Outside;
use super::coverage::{finish, recess};
use super::{flap, hierarchy, pair, panels, wing};

const DUR: &str = "MISC_Freelancer_DUR.cga";

pub(super) enum Freelancer {
    Standard {
        flaps: [usize; 2],
        wings: [usize; 2],
    },
    Dur,
}

impl Freelancer {
    pub(super) fn find(model: &Model, coarse: &Lod) -> Option<Self> {
        if model.name.eq_ignore_ascii_case(DUR) {
            let root = hierarchy::unique(model, "MISC_Freelancer_DUR")?;
            let nose = hierarchy::child(model, root, "Nose")?;
            let body = hierarchy::child(model, nose, "Body")?;
            let lining = hierarchy::child(model, body, "body_guts")?;
            for node in [nose, body, lining] {
                if pair::mesh(coarse, node)?.origin()?.lod != coarse.level {
                    return None;
                }
            }
            return Some(Self::Dur);
        }
        if !model.name.eq_ignore_ascii_case("MISC_Freelancer.cga") {
            return None;
        }
        let right = hierarchy::unique(model, "Wing_Right")?;
        let left = hierarchy::unique(model, "Wing_Left")?;
        let flaps = [
            hierarchy::child(model, right, "WingFlap_Right")?,
            hierarchy::child(model, left, "Wingflap_Left")?,
        ];
        let wings = [right, left];
        for node in flaps.into_iter().chain(wings) {
            if model.nodes.get(node)?.is_helper()
                || pair::mesh(coarse, node)?.origin()?.lod != coarse.level
            {
                return None;
            }
        }
        Some(Self::Standard { flaps, wings })
    }

    pub(super) fn restore_wings(
        self,
        coarse: &Lod,
        fine: &Lod,
        library: &MaterialLibrary,
        mut include: impl FnMut(BTreeSet<usize>),
    ) {
        let Self::Standard { flaps, wings } = self else {
            return;
        };
        if flap::restored(flaps, coarse, fine, library) {
            include(flaps.into());
        }
        if wing::restored(wings, coarse, fine, library) {
            include(wings.into());
        }
    }
}

pub(super) fn hull(
    model: &Model,
    coarse: &Lod,
    fine: &Lod,
    library: &MaterialLibrary,
    spare: usize,
) -> Option<impl Iterator<Item = usize>> {
    let nose = hierarchy::unique(model, "Nose")?;
    let body = hierarchy::child(model, nose, "Body")?;
    let tail = hierarchy::child(model, body, "Tail")?;
    let joint = model.nodes.get(tail)?;
    if (coarse.level, fine.level) != (3, 2)
        || joint.property("class") != Some("AnimatedJoint")
        || joint.property("detach") != Some("True")
        || !library.path.eq_ignore_ascii_case(flap::EXTERIOR)
    {
        return None;
    }
    // The cross sections at both hull joints must come from the same level.
    let sections = [nose, body, tail];
    if model.name.eq_ignore_ascii_case(DUR) {
        let lining = dur_recess(model, sections, coarse, fine, library, spare)?;
        return Some(sections.into_iter().chain(Some(lining)));
    }
    let mut remaining = spare;
    for section in sections {
        let before = pair::mesh(coarse, section)?;
        let after = pair::mesh(fine, section)?;
        if model.nodes.get(section)?.is_helper()
            || before.origin()?.lod != coarse.level
            || after.origin()?.lod != fine.level
        {
            return None;
        }
        remaining =
            remaining.checked_sub(after.positions.len().checked_sub(before.positions.len())?)?;
        let compatible = if section == tail {
            side_covers(before, after, library) && matching_panels(before, after, library)
        } else {
            pair::intact(before, after, library)
        };
        if !compatible {
            return None;
        }
    }
    Some(sections.into_iter().chain(None))
}

fn dur_recess(
    model: &Model,
    [nose, body, tail]: [usize; 3],
    coarse: &Lod,
    fine: &Lod,
    library: &MaterialLibrary,
    spare: usize,
) -> Option<usize> {
    let lining = hierarchy::child(model, body, "body_guts")?;
    let panel = |node| panels::section(model, node, coarse, fine, library);
    let deck = panel(body)?;
    let aft = panel(tail)?;
    let base = panel(lining)?;
    let needed = [&panel(nose)?, &deck, &aft, &base]
        .into_iter()
        .try_fold(0usize, |cost, part| {
            cost.checked_add(part.extra_vertices()?)
        })?;
    if needed > spare
        || !matching_panels(deck.coarse, deck.fine, library)
        || !matching_panels(aft.coarse, aft.fine, library)
    {
        return None;
    }
    let cap = |id| pair::two_sided(library, id, "mis_metal_a");
    let rim = |id| pair::two_sided(library, id, "mis_metal_b");
    let floor = |id| pair::opaque(library, id) == Some("internal_pom");
    if !recess::uncovered(&deck, &base, recess::Lining::Replaced, cap, floor)? {
        return None;
    }
    finish::reflected(
        &deck,
        &deck,
        finish::Area::Paired(Outside::Upper),
        cap,
        rim,
        |id| pair::opaque(library, id).is_some(),
    )?
    .then_some(lining)
}

pub(super) fn matching_panels(before: &Mesh, after: &Mesh, library: &MaterialLibrary) -> bool {
    let Some(original) = panels(before, library, DUPLICATE, flap::GREEN_LIGHT) else {
        return false;
    };
    panels(after, library, flap::GREEN_LIGHT, DUPLICATE).is_some_and(|paint| paint == original)
}

// The coarse side covers use a decal and an emissive slot in place of exterior paint.
fn side_covers(before: &Mesh, after: &Mesh, library: &MaterialLibrary) -> bool {
    let mut graphic = false;
    let mut emissive = false;
    for range in &before.submeshes {
        if after
            .submeshes
            .iter()
            .any(|r| r.material_id == range.material_id)
        {
            continue;
        }
        let Some(material) = library.material(range.material_id) else {
            return false;
        };
        match (material.name.as_str(), material.shader.as_str()) {
            ("decals_graphic_ext", "MeshDecal") => graphic = true,
            ("emissive", "Illum") => emissive = true,
            _ => return false,
        }
    }
    graphic
        && emissive
        && after.submeshes.iter().any(|range| {
            range.index_count > 0
                && pair::opaque(library, range.material_id) == Some("metal_painted_dark_ext")
        })
}

const DUPLICATE: &str = "metal_paint_dupe";
// Both aft panels use the same two UV triangles in the outer half of tile 2.
const PANEL_U: std::ops::Range<f32> = 2.5..3.0;
type Triangle = [[u32; 2]; 3];

fn panels(
    mesh: &Mesh,
    library: &MaterialLibrary,
    paint: &str,
    other: &str,
) -> Option<BTreeSet<Triangle>> {
    if !pair::usable(mesh, library) {
        return None;
    }
    let mut left = BTreeSet::new();
    let mut right = BTreeSet::new();
    for role in [paint, other] {
        for &[a, b, c] in flap::paint_faces(mesh, library, role)? {
            let at = |i: u32| mesh.uvs.get(i as usize).copied();
            let uv = [at(a)?, at(b)?, at(c)?];
            if !uv.iter().all(|[u, _]| PANEL_U.contains(u)) {
                continue;
            }
            if role != paint {
                return None;
            }
            let x = |i: u32| mesh.positions.get(i as usize).map(|p| p[0]);
            let points = [x(a)?, x(b)?, x(c)?];
            let side = if points.iter().all(|&x| x < 0.0) {
                &mut left
            } else if points.iter().all(|&x| x > 0.0) {
                &mut right
            } else {
                return None;
            };
            let mut key = uv.map(|point| point.map(f32::to_bits));
            key.sort_unstable();
            if !side.insert(key) {
                return None;
            }
        }
    }
    (left.len() == 2 && left == right).then_some(left)
}
