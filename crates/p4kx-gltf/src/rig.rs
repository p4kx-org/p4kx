// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::io::Write;

use gltf_json as json;
use json::validation::USize64;
use p4kx_model::{Bone, BoneMatch, Influences, Material, MaterialStatus, Model};

use crate::GltfError;
use crate::animations::AnimationPlan;
use crate::document::{GENERATOR, NodeMeshes, push_accessor, push_images, push_meshes};
use crate::glb::{GlbOptions, GlbSummary, MaterialMode};
use crate::instance::{Instance, MaterialIds, materials};
use crate::layout::Layout;
use crate::materials::MaterialPlan;
use crate::morphs::MorphTarget;
use crate::nodes::{RigModel, push_rig_nodes};
use crate::rig_animation::{RigAnimation, RigNodes, plan_all};
use crate::rig_mount::RigMount;
use crate::texture_loader::{NoTextures, TextureLoader};
use crate::texture_plan::TextureSet;

#[path = "rig_write.rs"]
mod write;

pub use write::{
    write_rigged_glb_animated_observed, write_rigged_glb_animated_observed_with_vertex_maps,
    write_rigged_glb_animated_with, write_rigged_glb_with_vertex_maps,
};

/// A skinned model worn on a shared skeleton, with the material library it is drawn with.
///
/// The model's bones are matched to the skeleton by name, see [`BoneMatch`]; its vertices are in
/// the skeleton's space, as the skins of a character are.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct RigPiece<'m> {
    /// The name of the piece's node, e.g. `Armor_Torso/rsi_odyssey_undersuit_01`.
    pub name: &'m str,
    /// The model of the piece.
    pub model: &'m Model,
    /// The material library of the model, see [`MaterialStatus::library`].
    pub materials: &'m MaterialStatus,
    /// Physical fallback for missing or empty authored slots, when verified.
    pub fallback: Option<&'m Material>,
    /// The morph targets of the piece's first mesh, see [`RigPiece::with_morphs`].
    pub morphs: &'m [MorphTarget],
    /// The bone an unskinned piece hangs on, see [`RigPiece::mounted`].
    pub mount: Option<RigMount>,
}

impl<'m> RigPiece<'m> {
    /// Places `model`, drawn with the library of `materials`, in a node called `name`.
    #[must_use]
    pub const fn new(name: &'m str, model: &'m Model, materials: &'m MaterialStatus) -> Self {
        Self {
            name,
            model,
            materials,
            fallback: None,
            morphs: &[],
            mount: None,
        }
    }

    /// Sets the physical fallback for this piece's missing assignments.
    #[must_use]
    pub const fn with_fallback(mut self, material: &'m Material) -> Self {
        self.fallback = Some(material);
        self
    }

    /// Hangs the piece, whose model has no skinned mesh, below the bone of `mount`, so that it
    /// follows the bone. The root nodes of the model become children of the bone node and take
    /// the transform of the mount; a bone the skeleton lacks leaves the piece a root.
    #[must_use]
    pub const fn mounted(mut self, mount: Option<RigMount>) -> Self {
        self.mount = mount;
        self
    }

    /// Gives the piece's first mesh the morph targets `morphs`, as sparse `POSITION` targets named
    /// by the mesh's `extras.targetNames`, all with the weight 0.
    ///
    /// The vertices of a target index the mesh, whose vertices the piece's skin shapes; a target
    /// that moves no vertex or one the mesh lacks, or whose deltas are not finite, is left out.
    /// They deform the mesh before the skin does, so they combine with the skeleton.
    #[must_use]
    pub const fn with_morphs(mut self, morphs: &'m [MorphTarget]) -> Self {
        self.morphs = morphs;
        self
    }
}

/// Writes `pieces` worn on `skeleton` as one GLB file to `out`; `out` should be buffered.
///
/// The bones become nodes once, one glTF skin over them has the inverse bind matrices of
/// `skeleton`, and every skinned mesh of every piece uses that skin with its bones turned into the
/// skeleton's by name; a bone the skeleton lacks takes its nearest ancestor that it has. A piece
/// whose model has no skinned mesh is placed like in [`write_scene_glb`](crate::write_scene_glb).
/// The materials are plain colours and equal materials are written once; see
/// [`write_rigged_glb_with`] for textures. Each piece is drawn at the level of detail `options`
/// asks for, or at the nearest lower one it has; [`GlbSummary::lod_fallbacks`] counts those.
///
/// # Errors
///
/// Returns [`GltfError::TooLarge`] when the pieces do not fit in a GLB file and
/// [`GltfError::Write`] when `out` fails.
pub fn write_rigged_glb(
    skeleton: &[Bone],
    pieces: &[RigPiece<'_>],
    options: &GlbOptions,
    out: &mut impl Write,
) -> Result<GlbSummary, GltfError> {
    let plain = GlbOptions {
        materials: MaterialMode::Colours,
        ..*options
    };
    write_rigged_glb_animated_with(skeleton, pieces, &[], &plain, &NoTextures, out)
}

/// Writes `pieces` worn on `skeleton` as one GLB file to `out` like [`write_rigged_glb`], taking
/// the textures of [`MaterialMode::Textures`] from `textures`.
///
/// The textures of all pieces are decoded, combined and PNG-encoded before the first byte is
/// written, a few at a time, at the mip level [`GlbOptions::texture_mip`] names; an image that
/// several materials use is embedded once, and a texture that cannot be loaded leaves the plain
/// colour and is listed in [`GlbSummary::texture_fallbacks`].
///
/// # Errors
///
/// As [`write_rigged_glb`].
pub fn write_rigged_glb_with(
    skeleton: &[Bone],
    pieces: &[RigPiece<'_>],
    options: &GlbOptions,
    textures: &dyn TextureLoader,
    out: &mut impl Write,
) -> Result<GlbSummary, GltfError> {
    write_rigged_glb_animated_with(skeleton, pieces, &[], options, textures, out)
}

/// Writes `pieces` worn on `skeleton` with `animations` as one GLB file to `out`, in plain
/// colours; see [`write_rigged_glb`].
///
/// # Errors
///
/// As [`write_rigged_glb`].
pub fn write_rigged_glb_animated<'m>(
    skeleton: &'m [Bone],
    pieces: &'m [RigPiece<'m>],
    animations: &[RigAnimation<'m>],
    options: &GlbOptions,
    out: &mut impl Write,
) -> Result<GlbSummary, GltfError> {
    let plain = GlbOptions {
        materials: MaterialMode::Colours,
        ..*options
    };
    write_rigged_glb_animated_with(skeleton, pieces, animations, &plain, &NoTextures, out)
}

/// Plans the blocks of `animations` in `layout`, once the meshes are planned and the nodes of the
/// document are known: the nodes of the pieces first, then the bones.
fn plan_animations<'m>(
    skeleton: &[Bone],
    pieces: &[RigPiece<'_>],
    animations: &[RigAnimation<'m>],
    layout: &mut Layout<'m>,
) -> Vec<AnimationPlan> {
    let drawn_nodes: usize = pieces.iter().map(|piece| piece.model.nodes.len()).sum();
    let piece_mesh_nodes = mesh_nodes(pieces, layout);
    let piece_targets: Vec<usize> = (0..pieces.len())
        .map(|part| {
            layout
                .meshes
                .iter()
                .find(|mesh| mesh.part == part)
                .map_or(0, |mesh| mesh.morphs.len())
        })
        .collect();
    let bones_written = layout.inverse_binds.is_some() && !skeleton.is_empty();
    let nodes = RigNodes {
        bones: if bones_written { skeleton } else { &[] },
        first_bone_node: bones_written.then_some(drawn_nodes),
        total: drawn_nodes + skeleton.len(),
        piece_mesh_nodes: &piece_mesh_nodes,
        piece_targets: &piece_targets,
    };
    plan_all(layout, animations, &nodes)
}

/// Returns the node of the first mesh of each piece, if it has one.
fn mesh_nodes(pieces: &[RigPiece<'_>], layout: &Layout<'_>) -> Vec<Option<usize>> {
    let mut offset = 0;
    pieces
        .iter()
        .enumerate()
        .map(|(part, piece)| {
            let start = offset;
            offset += piece.model.nodes.len();
            layout
                .meshes
                .iter()
                .find(|mesh| mesh.part == part)
                .map(|mesh| start + mesh.node)
        })
        .collect()
}

/// Returns an instance per piece at the level of detail `options` asks for or the nearest lower
/// one, and the number of pieces that lack it.
fn instances_of<'m>(pieces: &[RigPiece<'m>], options: &GlbOptions) -> (Vec<Instance<'m>>, usize) {
    let mut fallbacks = 0;
    let instances = pieces
        .iter()
        .map(|piece| {
            let lod = piece.model.nearest_lod(options.lod);
            if lod.is_some_and(|lod| lod.level != options.lod) {
                fallbacks += 1;
            }
            Instance {
                model: piece.model,
                lod,
                wrapper: None,
                plan: lod.map_or_else(MaterialPlan::empty, |lod| {
                    MaterialPlan::with_fallback(
                        piece.materials.library(),
                        lod,
                        piece.fallback,
                        None,
                    )
                }),
                twin: None,
            }
        })
        .collect();
    (instances, fallbacks)
}

/// Builds the glTF document: materials, meshes, and the nodes of the pieces and the skeleton.
fn document(
    skeleton: &[Bone],
    pieces: &[RigPiece<'_>],
    instances: &[Instance<'_>],
    layout: &Layout<'_>,
    images: &TextureSet,
) -> (json::Root, Vec<MaterialIds>) {
    let mut root = json::Root {
        asset: json::Asset {
            generator: Some(GENERATOR.to_owned()),
            ..json::Asset::default()
        },
        ..json::Root::default()
    };
    let buffer = (layout.len > 0).then(|| {
        root.push(json::Buffer {
            byte_length: USize64(layout.len),
            name: None,
            uri: None,
            extensions: None,
            extras: json::extras::Extras::default(),
        })
    });
    let image_textures =
        buffer.map_or_default(|buffer| push_images(&mut root, buffer, layout, images));
    let (ids, _) = materials(&mut root, layout, instances, images, &image_textures);
    let (node_meshes, skinned): (NodeMeshes, Vec<Vec<bool>>) = buffer.map_or_else(
        || {
            let meshes = instances
                .iter()
                .map(|instance| vec![None; instance.model.nodes.len()])
                .collect();
            let flags = instances
                .iter()
                .map(|instance| vec![false; instance.model.nodes.len()])
                .collect();
            (meshes, flags)
        },
        |buffer| push_meshes(&mut root, buffer, layout, instances, &ids),
    );
    let bind_accessor = buffer
        .zip(
            layout
                .inverse_binds
                .and_then(|block| layout.blocks.get(block)),
        )
        .map(|(buffer, block)| push_accessor(&mut root, buffer, block, None));
    let any_skinned = skinned.iter().flatten().any(|&skinned| skinned);
    let models = rig_models(pieces, &node_meshes, &skinned);
    let bones: &[Bone] = if any_skinned && bind_accessor.is_some() {
        skeleton
    } else {
        &[]
    };
    push_rig_nodes(&mut root, &models, bones, bind_accessor);
    (root, ids)
}

/// Returns the models to write the nodes of: each piece with its meshes and skinned nodes.
fn rig_models<'a>(
    pieces: &'a [RigPiece<'_>],
    node_meshes: &'a NodeMeshes,
    skinned: &'a [Vec<bool>],
) -> Vec<RigModel<'a>> {
    pieces
        .iter()
        .zip(node_meshes)
        .zip(skinned)
        .map(|((piece, meshes), skinned)| RigModel {
            name: piece.name,
            model: piece.model,
            meshes,
            skinned,
            mount: piece.mount,
        })
        .collect()
}

/// Returns the influences of each mesh of the instance's level with the bones of `skeleton`.
pub(crate) fn remap(skeleton: &[Bone], instance: &Instance<'_>) -> Vec<Vec<Influences>> {
    let Some(lod) = instance.lod else {
        return Vec::new();
    };
    let matched = BoneMatch::new(skeleton, instance.model.bones_of(lod));
    lod.meshes
        .iter()
        .map(|mesh| {
            mesh.influences
                .as_deref()
                .unwrap_or_default()
                .iter()
                .map(|influences| influences.remapped(|joint| matched.target(joint)))
                .collect()
        })
        .collect()
}
