// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Matches painted panels and opaque interior surfaces across detail levels.

use p4kx_model::{Lod, MaterialLibrary, Mesh, Model};

use super::{coverage, hierarchy};

#[derive(Clone, Copy)]
pub(super) struct Pair {
    outer: usize,
    inner: usize,
}

pub(super) fn mesh(level: &Lod, node: usize) -> Option<&Mesh> {
    let index = level.meshes.binary_search_by_key(&node, |m| m.node).ok()?;
    level.meshes.get(index)
}

pub(super) fn opaque(library: &MaterialLibrary, id: u16) -> Option<&str> {
    let material = library.material(id)?;
    (!library.is_empty_slot(id)
        && material.is_surface_shader()
        && !material.hidden()
        && !material.is_static_overlay(&library.path)
        && material.opacity >= 1.0
        && material.alpha_test <= 0.0)
        .then_some(material.name.as_str())
}

pub(super) fn two_sided(library: &MaterialLibrary, id: u16, role: &str) -> bool {
    opaque(library, id) == Some(role) && library.material(id).is_some_and(|m| m.flags.two_sided())
}

pub(super) fn masked(material: &p4kx_model::Material) -> bool {
    material.is_surface_shader()
        && !material.hidden()
        && material.opacity > 0.0
        && material.alpha_test > 0.0
}

fn damage(library: &MaterialLibrary, id: u16) -> bool {
    opaque(library, id).is_some_and(|name| {
        name.eq_ignore_ascii_case("Damage_Internal_Tile")
            || name.eq_ignore_ascii_case("Damage_Internal_Structure")
    })
}

fn paint(library: &MaterialLibrary, id: u16) -> bool {
    opaque(library, id).is_some_and(|name| starts_with(name, "Panel_LF_Paint_"))
}

fn insert(mesh: &Mesh, library: &MaterialLibrary) -> bool {
    mesh.submeshes
        .iter()
        .any(|sub| damage(library, sub.material_id))
}

fn starts_with(name: &str, prefix: &str) -> bool {
    name.get(..prefix.len())
        .is_some_and(|s| s.eq_ignore_ascii_case(prefix))
}

pub(super) fn usable(fine: &Mesh, library: &MaterialLibrary) -> bool {
    fine.non_finite_primary_uvs == 0
        && !fine.indices.is_empty()
        && fine.influences.is_none()
        && fine.submeshes.iter().all(|sub| {
            library.material(sub.material_id).is_some() && !library.is_empty_slot(sub.material_id)
        })
}

pub(super) fn intact(coarse: &Mesh, fine: &Mesh, library: &MaterialLibrary) -> bool {
    retains(coarse, fine, library, |_, _| false)
}

pub(super) fn retains(
    coarse: &Mesh,
    fine: &Mesh,
    library: &MaterialLibrary,
    equivalent: impl Fn(u16, u16) -> bool,
) -> bool {
    usable(fine, library)
        && coarse.influences.is_none()
        && coarse.submeshes.iter().all(|sub| {
            fine.submeshes.iter().any(|candidate| {
                candidate.material_id == sub.material_id
                    || equivalent(sub.material_id, candidate.material_id)
            })
        })
}

fn painted(mesh: &Mesh, library: &MaterialLibrary) -> bool {
    mesh.submeshes
        .iter()
        .any(|sub| paint(library, sub.material_id))
}

pub(super) fn combined(mesh: &Mesh, library: &MaterialLibrary) -> bool {
    mesh.influences.is_none() && insert(mesh, library) && painted(mesh, library)
}

pub(super) fn combined_cost(
    model: &Model,
    node: usize,
    coarse: &Lod,
    fine: &Lod,
    library: &MaterialLibrary,
) -> Option<usize> {
    let current = mesh(coarse, node)?;
    let replacement = mesh(fine, node)?;
    let children = coarse.meshes.iter().filter_map(|child| {
        let local = model.nodes.get(child.node)?;
        (local.parent == Some(node) && starts_with(&local.name, "DMG_") && insert(child, library))
            .then_some((child, &local.transform))
    });
    if !intact(current, replacement, library)
        || !coverage::enclosed(
            current,
            replacement,
            children,
            |id| paint(library, id),
            |id| damage(library, id),
        )
    {
        return None;
    }
    Some(
        replacement
            .positions
            .len()
            .saturating_sub(current.positions.len()),
    )
}

impl Pair {
    pub(super) fn named(model: &Model, shell: &str, lining: &str) -> Option<Self> {
        let outer = hierarchy::unique(model, shell)?;
        let inner = hierarchy::child(model, outer, lining)?;
        if model.nodes.get(outer)?.is_helper() || model.nodes.get(inner)?.is_helper() {
            return None;
        }
        Some(Self { outer, inner })
    }

    pub(super) fn find(
        model: &Model,
        level: &Lod,
        child: &Mesh,
        library: &MaterialLibrary,
    ) -> Option<Self> {
        let node = model.nodes.get(child.node)?;
        if !starts_with(&node.name, "DMG_") || !insert(child, library) {
            return None;
        }
        let outer = node.parent?;
        let parent = mesh(level, outer)?;
        (outer != child.node && painted(parent, library)).then_some(Self {
            outer,
            inner: child.node,
        })
    }

    pub(super) const fn nodes(self) -> [usize; 2] {
        [self.outer, self.inner]
    }

    fn meshes(self, level: &Lod) -> Option<[&Mesh; 2]> {
        Some([mesh(level, self.outer)?, mesh(level, self.inner)?])
    }

    pub(super) fn cost(
        self,
        model: &Model,
        coarse: &Lod,
        fine: &Lod,
        library: &MaterialLibrary,
    ) -> Option<usize> {
        self.covered_cost(model, coarse, fine, library, paint, damage)
    }

    pub(super) fn covered_cost(
        self,
        model: &Model,
        coarse: &Lod,
        fine: &Lod,
        library: &MaterialLibrary,
        exterior: fn(&MaterialLibrary, u16) -> bool,
        interior: fn(&MaterialLibrary, u16) -> bool,
    ) -> Option<usize> {
        let current = self.meshes(coarse)?;
        let replacement = self.meshes(fine)?;
        let transform = &model.nodes.get(self.inner)?.transform;
        if !replacement[1]
            .submeshes
            .iter()
            .any(|sub| interior(library, sub.material_id))
            || !current
                .into_iter()
                .zip(replacement)
                .all(|(a, b)| intact(a, b, library))
            || !coverage::restored(
                current,
                replacement,
                transform,
                |id| exterior(library, id),
                |id| interior(library, id),
            )
        {
            return None;
        }
        let count = |[a, b]: [&Mesh; 2]| a.positions.len().saturating_add(b.positions.len());
        Some(count(replacement).saturating_sub(count(current)))
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error;

    use p4kx_chunks::ChunkFile;
    use p4kx_model::{CompanionError, CompanionPath, MaterialLibrary, Model};
    use p4kx_testkit::TestModel;

    #[test]
    fn extra_submesh_requires_an_authored_material() -> Result<(), Box<dyn Error>> {
        let chunks = ChunkFile::parse(TestModel::cube().single_file().cgf())?;
        let mut companions =
            |_: CompanionPath<'_>| -> Result<Option<Vec<u8>>, CompanionError> { Ok(None) };
        let mut model = Model::read("panels.cgf", &chunks, &mut companions)?;
        let mut fine = model
            .lods
            .pop()
            .ok_or("level")?
            .meshes
            .pop()
            .ok_or("mesh")?;
        let [first, second] = fine.submeshes.as_mut_slice() else {
            return Err("expected two mesh ranges".into());
        };
        first.material_id = 0;
        second.material_id = 1;
        let mut coarse = fine.clone();
        coarse.submeshes.truncate(1);
        let empty = MaterialLibrary::parse(
            "empty.mtl",
            b"<Material><SubMaterials><Material/><MaterialRef/></SubMaterials></Material>",
        )?;
        let full = MaterialLibrary::parse(
            "full.mtl",
            b"<Material><SubMaterials><Material/><Material/></SubMaterials></Material>",
        )?;
        assert!(super::intact(&coarse, &fine, &full));
        assert!(!super::intact(&coarse, &fine, &empty));
        Ok(())
    }
}
