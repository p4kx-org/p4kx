// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Selection of intact room geometry for an assembled vehicle.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use p4kx_model::{Model, Transform};

mod island;

use super::{
    InteriorOptions, InteriorWatch, Key, Libraries, Loaded, Outcome, Placement, Walked,
    model_vertices,
};
use crate::world_box::{HULL_SLACK, WorldBox, node_chain, transform_point};
use crate::{Assembly, AssemblyError, Issue, IssueKind, ModelFailure, ModelProvider};

pub(crate) struct RoomHull {
    bounds: WorldBox,
    container: Transform,
}

struct Instances<'a> {
    path: &'a str,
    container: &'a str,
    name: &'a str,
    placements: Vec<(&'a Placement, Transform)>,
}

impl Instances<'_> {
    fn worlds(&self) -> impl Iterator<Item = &Transform> + Clone {
        self.placements.iter().map(|(_, world)| world)
    }

    fn visible(&self, libraries: &Libraries, read: &Loaded, slot: u16) -> bool {
        self.placements.iter().any(|&(placement, _)| {
            let materials = libraries.for_placement(0, read, placement);
            materials
                .status
                .library()
                .filter(|lib| !lib.is_empty_slot(slot))
                .and_then(|lib| lib.material(slot))
                .is_some_and(|m| !m.hidden())
        })
    }
}

impl RoomHull {
    fn instances<'a>(
        &self,
        walked: &'a Walked<'_>,
        resolved: &'a [Option<(Key, String)>],
    ) -> BTreeMap<&'a Key, Instances<'a>> {
        let mut files = BTreeMap::new();
        for (placement, key) in walked.placements.iter().zip(resolved) {
            let Some((key @ (0, _), path)) = key else {
                continue;
            };
            let Some(part) = walked.parts.get(placement.part) else {
                continue;
            };
            let group = files.entry(key).or_insert_with(|| Instances {
                path,
                container: &placement.container,
                name: part.name(),
                placements: Vec::new(),
            });
            group
                .placements
                .push((placement, self.container.then(part.world())));
        }
        files
    }

    pub(crate) fn measure(assembly: &Assembly, options: &InteriorOptions) -> Option<WorldBox> {
        if options.lod == 0 || assembly.containers.iter().all(|list| list.is_empty()) {
            return None;
        }
        let mut bounds = None;
        for part in assembly.parts() {
            if let Some(model) = part.model() {
                WorldBox::grow_with_model(&mut bounds, model, part.world());
            }
        }
        bounds.filter(|b| b.volume() > 0.0)
    }

    pub(crate) const fn new(bounds: WorldBox, container: Transform) -> Self {
        Self { bounds, container }
    }

    pub(super) fn select_levels(
        &self,
        walked: &Walked<'_>,
        resolved: &[Option<(Key, String)>],
        outcomes: &mut HashMap<Key, Outcome>,
        (provider, libraries): (&dyn ModelProvider, &Libraries),
        limit: usize,
        watch: &InteriorWatch<'_>,
    ) -> Result<Vec<Issue>, AssemblyError> {
        let mut issues = Vec::new();
        let mut remaining = outcomes
            .values()
            .fold(limit, |available, outcome| match outcome {
                Outcome::Loaded(read) => available.saturating_sub(model_vertices(&read.model)),
                _ => available,
            });
        for (key, group) in self.instances(walked, resolved) {
            if watch.is_cancelled() {
                return Err(AssemblyError::Cancelled);
            }
            let Some(Outcome::Loaded(read)) = outcomes.get_mut(key) else {
                continue;
            };
            if !self.needs_check(&read.model, group.worlds()) {
                continue;
            }
            match provider.model(group.path, 0) {
                Ok(original) => {
                    let available = remaining.saturating_add(model_vertices(&read.model));
                    let size = model_vertices(&original.model);
                    if size <= available
                        && original.entry == read.entry
                        && original.model.material_library == read.model.material_library
                        && self.restores(&read.model, &original.model, group.worlds(), |slot| {
                            group.visible(libraries, read, slot)
                        })
                    {
                        remaining = available - size;
                        *read = Loaded {
                            entry: original.entry,
                            model: Arc::new(original.model),
                            archive_sources: original.archive_sources,
                        };
                    }
                }
                Err(ModelFailure::Fatal(error)) => return Err(AssemblyError::Provider(error)),
                Err(error) => issues.push(Issue {
                    path: group.container.to_owned(),
                    name: group.name.to_owned(),
                    kind: IssueKind::GeometryUnreadable {
                        path: group.path.to_owned(),
                        reason: error.to_string(),
                    },
                }),
            }
        }
        Ok(issues)
    }

    fn needs_check<'a>(
        &self,
        model: &Model,
        mut worlds: impl Iterator<Item = &'a Transform>,
    ) -> bool {
        let [lod] = model.lods.as_slice() else {
            return false;
        };
        lod.level > 0
            && (worlds.any(|world| self.protrudes(model, world))
                || lod.meshes.iter().any(island::split))
    }

    fn protrudes(&self, model: &Model, world: &Transform) -> bool {
        let mut bounds = None;
        WorldBox::grow_with_model(&mut bounds, model, world);
        bounds.is_some_and(|b| b.overshoot(&self.bounds) > HULL_SLACK)
    }

    fn restores<'a>(
        &self,
        model: &Model,
        original: &Model,
        worlds: impl Iterator<Item = &'a Transform> + Clone,
        visible: impl Fn(u16) -> bool,
    ) -> bool {
        let ([detail], [base]) = (model.lods.as_slice(), original.lods.as_slice()) else {
            return false;
        };
        if base.level != 0 || model.nodes != original.nodes {
            return false;
        }
        let mut bounds = None;
        let placements = worlds.clone();
        for world in worlds {
            WorldBox::grow_with_model(&mut bounds, original, world);
        }
        if !bounds.is_some_and(|b| b.overshoot(&self.bounds) == 0.0) {
            return false;
        }
        detail.meshes.iter().any(|mesh| {
            let Ok(index) = base
                .meshes
                .binary_search_by_key(&mesh.node, |item| item.node)
            else {
                return false;
            };
            let Some(reference) = base.meshes.get(index) else {
                return false;
            };
            let Some(chain) = node_chain(model, mesh.node) else {
                return false;
            };
            mesh.influences.is_none()
                && reference.influences.is_none()
                && island::separated(
                    mesh,
                    reference,
                    |p| {
                        placements.clone().any(|world| {
                            let pos = transform_point(&world.then(&chain), p);
                            WorldBox::point(pos)
                                .is_some_and(|b| b.overshoot(&self.bounds) > HULL_SLACK)
                        })
                    },
                    |slot| base.meshes.len() == detail.meshes.len() && visible(slot),
                )
        })
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error;

    use p4kx_chunks::ChunkFile;
    use p4kx_model::{CompanionError, CompanionPath, Model, Transform};
    use p4kx_testkit::TestModel;

    use super::{RoomHull, WorldBox};

    #[test]
    fn internal_island_requires_a_drawn_slot_with_matching_uvs() -> Result<(), Box<dyn Error>> {
        let file = ChunkFile::parse(TestModel::cube().single_file().cgf())?;
        let mut companions =
            |_: CompanionPath<'_>| -> Result<Option<Vec<u8>>, CompanionError> { Ok(None) };
        let base = Model::read("room.cgf", &file, &mut companions)?;
        let mut detail = Model::read("room.cgf", &file, &mut companions)?;
        let lod = detail.lods.first_mut().ok_or("level")?;
        lod.level = 1;
        let mesh = lod.meshes.first_mut().ok_or("mesh")?;
        let caps = mesh.submeshes.first().ok_or("caps")?;
        let slot = caps.material_id;
        let ids = mesh
            .indices
            .get(..caps.index_count)
            .ok_or("indices")?
            .iter()
            .copied()
            .collect::<std::collections::BTreeSet<_>>();
        for &index in &ids {
            mesh.positions.get_mut(index as usize).ok_or("vertex")?[0] += 20.;
        }
        let bounds = WorldBox::around([[-50.; 3], [50.; 3]]).ok_or("bounds")?;
        let hull = RoomHull::new(bounds, Transform::IDENTITY);
        let worlds = [Transform::IDENTITY];
        assert!(!hull.restores(&detail, &base, worlds.iter(), |id| id != slot));
        assert!(hull.restores(&detail, &base, worlds.iter(), |id| id == slot));
        let mesh = detail
            .lods
            .first_mut()
            .ok_or("level")?
            .meshes
            .first_mut()
            .ok_or("mesh")?;
        for index in ids {
            *mesh.uvs.get_mut(index as usize).ok_or("uv")? = [42.; 2];
        }
        assert!(!hull.restores(&detail, &base, worlds.iter(), |_| true));
        Ok(())
    }

    #[test]
    fn all_instances_must_fit_regardless_of_placement_order() -> Result<(), Box<dyn Error>> {
        let file = ChunkFile::parse(TestModel::cube().single_file().cgf())?;
        let mut companions =
            |_: CompanionPath<'_>| -> Result<Option<Vec<u8>>, CompanionError> { Ok(None) };
        let base = Model::read("room.cgf", &file, &mut companions)?;
        let mut detail = Model::read("room.cgf", &file, &mut companions)?;
        let lod = detail.lods.first_mut().ok_or("level")?;
        lod.level = 1;
        for mesh in &mut lod.meshes {
            for position in &mut mesh.positions {
                position[0] += 40.;
            }
        }
        let origin = Transform::IDENTITY;
        let mut near = origin;
        near.rows[0][3] = 2.;
        let mut far = origin;
        far.rows[0][3] = -40.;
        let mut bounds = None;
        WorldBox::grow_with_model(&mut bounds, &base, &origin);
        WorldBox::grow_with_model(&mut bounds, &base, &near);
        let hull = RoomHull::new(bounds.ok_or("bounds")?, origin);
        assert!(hull.restores(&detail, &base, [origin, near].iter(), |_| false));
        assert!(!hull.restores(&detail, &base, [origin, far].iter(), |_| false));
        assert!(!hull.restores(&detail, &base, [far, origin].iter(), |_| false));
        Ok(())
    }
}
