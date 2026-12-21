// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{BTreeMap, HashMap};

use super::build::SharedMesh;
use super::interior_bounds::InteriorBounds;
use super::pieces::Piece;
use super::scene_textures::SceneTextures;
use super::surface::{ResolvedSurface, Surface, SurfaceKey, range_key};
use super::{
    AssemblyScene, Group, Item, MAX_VIEW_ITEMS, MaterialSuppression, MaterialSuppressionEffect,
    MaterialSuppressionReason, PartDraw, PartInfo, SurfacePass,
};
use crate::scene::{Bounds, apply};

type GroupKey = (usize, usize, Group);

fn draw_group(
    range: &super::flatten::Range,
    surface: &Surface,
    texture: Option<u32>,
    textures: &SceneTextures,
) -> (Group, Option<f32>) {
    // A layer provides the body itself. Only a usable mask may clip its triangles.
    let cutoff = textures.layer_cutoff(surface, texture);
    let source = Group {
        first_index: range.first_index,
        index_count: range.index_count,
        texture,
        pass: if cutoff.is_some() {
            SurfacePass::Cutout
        } else if surface.pass == SurfacePass::BlendedTexture
            && !texture.is_some_and(|index| textures.uses_opacity(index))
        {
            SurfacePass::Translucent
        } else {
            surface.pass
        },
    };
    (source, cutoff)
}

struct Placement<'a> {
    surfaces: &'a HashMap<SurfaceKey, ResolvedSurface>,
    textures: &'a mut SceneTextures,
    groups: HashMap<GroupKey, u32>,
    hull: Option<Bounds>,
    suppressions: Option<BTreeMap<usize, MaterialSuppressionReason>>,
}

impl<'a> Placement<'a> {
    fn drawable(&mut self, key: SurfaceKey) -> Option<(&'a Surface, Option<u32>)> {
        let resolved = self.surfaces.get(&key)?;
        let Some(surface) = resolved.surface.as_ref() else {
            if let (Some(suppressed), Some(suppression)) =
                (self.suppressions.as_mut(), resolved.suppression)
            {
                suppressed
                    .entry(suppression.slot)
                    .or_insert(suppression.reason);
            }
            return None;
        };
        let texture = surface
            .texture
            .as_ref()
            .and_then(|path| self.textures.indices.get(path))
            .copied();
        let missing_mask = surface.decal.as_ref().map_or_else(
            || {
                surface.pass == SurfacePass::Cutout
                    && !texture.is_some_and(|index| self.textures.clips(index, surface.colour[3]))
            },
            |decal| {
                !texture.is_some_and(|index| {
                    // Continuous coverage needs a non-opaque texel, with no clipping of soft edges.
                    let limit = if decal.cutoff > 0.0 {
                        decal.cutoff
                    } else {
                        1.0
                    };
                    self.textures.uses_opacity(index) && self.textures.clips(index, limit)
                })
            },
        );
        if missing_mask {
            if let (Some(suppressed), Some(slot)) =
                (self.suppressions.as_mut(), surface.library_slot)
            {
                suppressed.insert(slot, MaterialSuppressionReason::Decal);
            }
            return None;
        }
        Some((surface, texture))
    }
}

impl AssemblyScene {
    pub(super) fn place(
        &mut self,
        pieces: &[Piece<'_>],
        (model_of, meshes): (&[Option<usize>], &[Option<SharedMesh>]),
        (surfaces, textures): (&HashMap<SurfaceKey, ResolvedSurface>, &mut SceneTextures),
    ) {
        let mut placement = Placement {
            surfaces,
            textures,
            groups: HashMap::new(),
            hull: None,
            suppressions: self.material_suppressions.as_ref().map(|_| BTreeMap::new()),
        };
        for (at, part) in pieces.iter().enumerate() {
            let mesh = model_of
                .get(at)
                .copied()
                .flatten()
                .and_then(|index| Some((index, meshes.get(index)?.as_ref()?)));
            // The piece list ends with all interior containers.
            if part.interior_anchor.is_some() {
                placement.hull.get_or_insert(self.bounds);
            }
            self.place_piece(at, part, mesh, &mut placement);
        }
    }

    fn place_piece(
        &mut self,
        at: usize,
        part: &Piece<'_>,
        mesh: Option<(usize, &SharedMesh)>,
        placement: &mut Placement<'_>,
    ) {
        let mut info = PartInfo {
            source: part.source,
            name: part.name.clone(),
            path: part.path.clone().into_owned(),
            parent: part.parent,
            triangles: 0,
            interior: part.interior_anchor.is_some(),
        };
        let Some((id, mesh)) = mesh else {
            if part.model.is_some_and(|model| {
                model.lods.is_empty() || model.lods.iter().any(|lod| !lod.meshes.is_empty())
            }) {
                self.left.parts += 1;
            }
            self.parts.push(info);
            return;
        };
        let first = self.items.len();
        let Some(placed) = Self::placed_bounds(&mesh.bounds, &part.world) else {
            self.left.parts += 1;
            self.parts.push(info);
            return;
        };
        let mut bounds = InteriorBounds::new(placement.hull, part.interior_anchor, placed);
        let pending = self.items_of(part, (id, mesh), placement, &mut bounds);
        if pending.is_empty() {
            self.record_suppressions(at, part, placement, MaterialSuppressionEffect::WholePiece);
            self.parts.push(info);
            return;
        }
        if first + pending.len() > MAX_VIEW_ITEMS {
            self.left.parts += 1;
            self.parts.push(info);
            return;
        }
        let placed = bounds.visible();
        self.bounds.union(&placed);
        self.record_suppressions(at, part, placement, MaterialSuppressionEffect::DrawRange);
        info.triangles = mesh.triangles;
        self.items.extend(pending);
        self.draws.push(PartDraw {
            part: at,
            lighting: super::Lighting::default(),
            mesh: id,
            world: part.world,
            centre: placed.centre(),
            radius: placed.radius(),
            bounds: placed,
            items: u32::try_from(first).unwrap_or(u32::MAX)
                ..u32::try_from(self.items.len()).unwrap_or(u32::MAX),
        });
        self.parts.push(info);
    }

    fn record_suppressions(
        &mut self,
        at: usize,
        part: &Piece<'_>,
        placement: &Placement<'_>,
        effect: MaterialSuppressionEffect,
    ) {
        if let (Some(target), Some(suppressed)) = (
            self.material_suppressions.as_mut(),
            placement.suppressions.as_ref(),
        ) {
            target.extend(
                suppressed
                    .iter()
                    .map(|(&slot, &reason)| MaterialSuppression {
                        source: part.source,
                        ordinal: at,
                        slot,
                        reason,
                        effect,
                    }),
            );
        }
    }

    fn items_of(
        &mut self,
        part: &Piece<'_>,
        (id, mesh): (usize, &SharedMesh),
        placement: &mut Placement<'_>,
        bounds: &mut InteriorBounds,
    ) -> Vec<Item> {
        if let Some(suppressed) = placement.suppressions.as_mut() {
            suppressed.clear();
        }
        let mut pending = Vec::new();
        for (position, range) in mesh.ranges.iter().enumerate() {
            let Some((surface, texture)) = placement.drawable(range_key(part, range)) else {
                continue;
            };
            let (source, cutoff) = draw_group(range, surface, texture, placement.textures);
            for &slice in bounds.groups(self, &part.world, &source).iter() {
                let next = u32::try_from(self.groups.len()).unwrap_or(u32::MAX);
                let group = *placement
                    .groups
                    .entry((id, position, slice))
                    .or_insert(next);
                if group == next {
                    if let Some(inputs) = self.mesh_node_inputs.as_mut() {
                        inputs.record_group(mesh, position, group);
                    }
                    self.groups.push(slice);
                }
                let mut colour = placement.textures.draw_colour(
                    surface,
                    source.texture,
                    group,
                    self,
                    range,
                    (part.model, mesh.lod),
                );
                if let Some(alpha_test) = cutoff {
                    colour[3] = alpha_test;
                }
                pending.push(Item {
                    library_slot: surface.library_slot,
                    group,
                    colour,
                });
                if self.items.len() + pending.len() > MAX_VIEW_ITEMS {
                    return pending;
                }
            }
        }
        pending
    }

    pub(super) fn placed_bounds(local: &Bounds, world: &[[f32; 4]; 3]) -> Option<Bounds> {
        let mut placed = Bounds::EMPTY;
        for corner in 0..8_usize {
            let pick = |axis: usize| {
                let side = if corner >> axis & 1 == 1 {
                    &local.max
                } else {
                    &local.min
                };
                side.get(axis).copied().unwrap_or(0.0)
            };
            placed.include(apply(world, [pick(0), pick(1), pick(2)]));
        }
        placed.is_valid().then_some(placed)
    }
}
