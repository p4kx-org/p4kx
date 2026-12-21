// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashMap;

use p4kx_assembly::{Assembly, GearPoseInput};
use p4kx_extraction::model::Model;
use p4kx_extraction::{DisplayRanges, TextureLoader};
use p4kx_settings::ModelMaterials;
use rayon::prelude::*;
use thiserror::Error;

use self::bounds_exclusions::BoundsExclusions;
use super::flatten::{self, Flat, Range};
use super::gear_key_trace::GearKeyTrace;
use super::mesh_node_input::{MeshNodeCapture, MeshNodeInputs, MeshNodeTrace};
use super::pieces::{Piece, pieces_of};
use super::surface;
use super::{AssemblyScene, Left, MAX_VIEW_TRIANGLES, MAX_VIEW_VERTICES, MaterialSuppression};
use crate::scene::{Bounds, next_serial};

mod bounds_exclusions;

const WAVE: usize = 64;

/// Why an Assembly cannot be shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum BuildError {
    /// No part has triangles the viewer can show.
    #[error("the Assembly has no triangles to show")]
    Empty,
    /// Building was stopped.
    #[error("building the view was stopped")]
    Cancelled,
}

/// How far building the scene has come.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Progress {
    /// Models flattened of the distinct ones.
    Flattening {
        /// How many are done.
        done: usize,
        /// How many there are.
        total: usize,
    },
    /// Textures read of the distinct ones.
    Textures {
        /// How many are done.
        done: usize,
        /// How many there are.
        total: usize,
    },
}

/// What the scene is drawn with.
#[derive(Clone, Copy)]
pub struct BuildOptions<'a> {
    /// Plain colours, or the diffuse textures over them.
    pub materials: ModelMaterials,
    /// Where the textures come from; without it the materials keep their plain colours.
    pub textures: Option<&'a dyn TextureLoader>,
}

/// The ways to stop building and to watch it.
#[derive(Clone, Copy)]
pub struct Hooks<'a> {
    /// Returns whether building should stop.
    pub cancelled: &'a (dyn Fn() -> bool + Sync),
    /// Called as building advances, from any thread.
    pub progress: &'a (dyn Fn(Progress) + Sync),
}

pub(super) struct SharedMesh {
    pub(super) lod: u32,
    pub(super) ranges: Vec<Range>,
    pub(super) bounds: Bounds,
    pub(super) triangles: usize,
    pub(super) mesh_node_trace: Option<MeshNodeTrace>,
    pub(super) gear_key_trace: Option<GearKeyTrace>,
}

struct DistinctModel<'a> {
    model: &'a Model,
    gear: Option<GearPoseInput<'a>>,
    exclusions: BoundsExclusions<'a>,
    ranges: DisplayRanges<'a>,
}

impl DistinctModel<'_> {
    fn flatten(&self, lod: u32, capture: MeshNodeCapture) -> Option<Flat> {
        let gear = match capture {
            MeshNodeCapture::Enabled => self.gear,
            MeshNodeCapture::Disabled => None,
        };
        flatten::flatten(
            self.model,
            lod,
            capture,
            gear,
            self.exclusions.ordinals(),
            self.ranges,
        )
    }
}

fn address<T>(value: &T) -> usize {
    std::ptr::from_ref(value) as usize
}

fn distinct_models<'a>(
    pieces: &[Piece<'a>],
    lod: u32,
) -> (Vec<DistinctModel<'a>>, Vec<Option<usize>>) {
    let mut ids = HashMap::new();
    let mut distinct: Vec<DistinctModel> = Vec::new();
    let model_of: Vec<Option<usize>> = pieces
        .iter()
        .map(|piece| {
            piece.model.map(|model| {
                let ranges = model
                    .nearest_lod(lod)
                    .map_or_else(DisplayRanges::default, |level| {
                        DisplayRanges::new(piece.materials.library(), level)
                    });
                let ordinal = *ids
                    .entry((address(model), ranges.shared_material()))
                    .or_insert(distinct.len());
                if let Some(input) = distinct.get_mut(ordinal) {
                    input.exclusions.retain_shared(piece.materials);
                } else {
                    distinct.push(DistinctModel {
                        model,
                        gear: piece.gear_pose,
                        ranges,
                        exclusions: BoundsExclusions::new(model, lod, piece.materials),
                    });
                }
                ordinal
            })
        })
        .collect();
    (distinct, model_of)
}

fn observed_bounds(inputs: &mut MeshNodeInputs, meshes: Vec<Option<SharedMesh>>) {
    inputs.bounds.reserve(meshes.len());
    for (ordinal, mesh) in meshes.into_iter().enumerate() {
        let Some(mesh) = mesh else {
            inputs.bounds.push(Vec::new());
            continue;
        };
        inputs.bounds.push(
            mesh.mesh_node_trace
                .map_or_else(Vec::new, MeshNodeTrace::into_bound_inputs),
        );
        if let Some(trace) = mesh.gear_key_trace {
            let keys = trace.bound_keys();
            if !keys.is_empty() {
                inputs.gear_bounds.insert(ordinal, keys);
            }
        }
    }
}

impl AssemblyScene {
    fn empty(material_suppressions: Option<Vec<MaterialSuppression>>) -> Self {
        Self {
            vertices: Vec::new(),
            vertex_tints: None,
            indices: Vec::new(),
            groups: Vec::new(),
            items: Vec::new(),
            draws: Vec::new(),
            parts: Vec::new(),
            mesh_node_inputs: material_suppressions
                .as_ref()
                .map(|_| MeshNodeInputs::default()),
            material_suppressions,
            textures: Vec::new(),
            meshes: 0,
            bounds: Bounds::EMPTY,
            left: Left::default(),
            serial: next_serial(),
        }
    }

    /// Flattens `assembly`: each distinct model once, in parallel, then the parts as instances
    /// of those meshes with the surface each material range resolves to.
    ///
    /// # Errors
    ///
    /// Returns [`BuildError::Cancelled`] when `hooks` ask to stop and [`BuildError::Empty`] when
    /// nothing can be shown.
    pub fn build(
        assembly: &Assembly,
        options: &BuildOptions<'_>,
        hooks: &Hooks<'_>,
    ) -> Result<Self, BuildError> {
        Self::build_inner(assembly, options, hooks, None)
    }

    /// Builds the scene and retains material suppressions and consumed mesh node inputs.
    ///
    /// # Errors
    /// Returns a cancellation or empty-scene error.
    pub fn build_observed(
        assembly: &Assembly,
        options: &BuildOptions<'_>,
        hooks: &Hooks<'_>,
    ) -> Result<Self, BuildError> {
        Self::build_inner(assembly, options, hooks, Some(Vec::new()))
    }

    fn build_inner(
        assembly: &Assembly,
        options: &BuildOptions<'_>,
        hooks: &Hooks<'_>,
        material_suppressions: Option<Vec<MaterialSuppression>>,
    ) -> Result<Self, BuildError> {
        let pieces = pieces_of(assembly);
        let (distinct, model_of) = distinct_models(&pieces, assembly.lod());
        let mut scene = Self::empty(material_suppressions);
        let meshes = scene.merge_meshes(&distinct, assembly.lod(), hooks)?;
        scene.meshes = meshes.iter().flatten().count();
        let mut wanted = surface::surfaces_of(&pieces, &model_of, &meshes, options, assembly);
        if wanted.surfaces.values().any(|resolved| {
            resolved
                .surface
                .as_ref()
                .is_some_and(|s| s.pass.uses_vertex_tints())
        }) {
            let levels = distinct.iter().zip(&meshes).filter_map(|(input, mesh)| {
                mesh.as_ref()?;
                input.model.nearest_lod(assembly.lod())
            });
            scene.vertex_tints = Some(super::vertex_tint::stream(levels, scene.vertices.len()));
        }
        let mut textures = scene.read_textures(&mut wanted, options, hooks)?;
        scene.place(
            &pieces,
            (&model_of, &meshes),
            (&wanted.surfaces, &mut textures),
        );
        super::room_lighting::assign(assembly, &pieces, &mut scene.draws);
        if let Some(inputs) = scene.mesh_node_inputs.as_mut() {
            observed_bounds(inputs, meshes);
        }
        if scene.draws.is_empty() || !scene.bounds.is_valid() {
            return Err(BuildError::Empty);
        }
        Ok(scene)
    }

    fn reserve_geometry(&mut self, distinct: &[DistinctModel<'_>], lod: u32) {
        let levels = distinct
            .iter()
            .filter_map(|input| input.model.nearest_lod(lod));
        let (mut vertices, mut triangles) = (0_usize, 0_usize);
        for level in levels {
            vertices = vertices.saturating_add(level.vertex_count());
            triangles = triangles.saturating_add(level.triangle_count());
        }
        self.vertices.reserve_exact(vertices.min(MAX_VIEW_VERTICES));
        self.indices
            .reserve_exact(3 * triangles.min(MAX_VIEW_TRIANGLES));
    }

    fn merge_meshes(
        &mut self,
        distinct: &[DistinctModel<'_>],
        lod: u32,
        hooks: &Hooks<'_>,
    ) -> Result<Vec<Option<SharedMesh>>, BuildError> {
        if (hooks.cancelled)() {
            return Err(BuildError::Cancelled);
        }
        self.reserve_geometry(distinct, lod);
        let capture = if self.mesh_node_inputs.is_some() {
            MeshNodeCapture::Enabled
        } else {
            MeshNodeCapture::Disabled
        };
        let mut meshes = Vec::with_capacity(distinct.len());
        for wave in distinct.chunks(WAVE) {
            if (hooks.cancelled)() {
                return Err(BuildError::Cancelled);
            }
            let flats: Vec<_> = wave
                .par_iter()
                .map(|input| input.flatten(lod, capture))
                .collect();
            for flat in flats {
                let mesh = flat.and_then(|mut flat| {
                    let vertices = self.vertices.len().checked_add(flat.vertices.len())?;
                    let triangles = (self.indices.len() + flat.indices.len()) / 3;
                    if vertices > MAX_VIEW_VERTICES || triangles > MAX_VIEW_TRIANGLES {
                        return None;
                    }
                    let base = u32::try_from(self.vertices.len()).ok()?;
                    let first = u32::try_from(self.indices.len()).ok()?;
                    let count = flat.indices.len() / 3;
                    self.indices
                        .extend(flat.indices.iter().map(|index| index.saturating_add(base)));
                    self.vertices.extend(flat.vertices);
                    for range in &mut flat.ranges {
                        range.first_index += first;
                    }
                    Some(SharedMesh {
                        lod,
                        ranges: flat.ranges,
                        bounds: flat.bounds,
                        triangles: count,
                        mesh_node_trace: flat.mesh_node_trace,
                        gear_key_trace: flat.gear_key_trace,
                    })
                });
                meshes.push(mesh);
            }
            (hooks.progress)(Progress::Flattening {
                done: meshes.len(),
                total: distinct.len(),
            });
        }
        Ok(meshes)
    }
}
