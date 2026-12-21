// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::io::Write;
use std::num::NonZeroU64;

use gltf_json as json;
use p4kx_model::Material;
use p4kx_model::{Animation, Lod, Model};

use crate::GltfError;
use crate::animations::AnimationSummary;
use crate::document::document;
use crate::glb_json;
pub use crate::glb_options::{GlbOptions, MaterialMode, VertexColours};
use crate::glb_plan::{Skeletal, animation_plans, own_binds, plan_layout, summarise, texture_set};
use crate::instance::{Content, Instance};
use crate::layout::Layout;
use crate::materials::MaterialPlan;
use crate::mesh_vertex_map::{MeshVertexMap, ObserveMesh};
use crate::scene_glb_observer::OutputVisitor;
use crate::scene_rig::SceneRig;
use crate::texture_loader::{NoTextures, TextureLoader};
use crate::texture_plan::TextureSet;
use crate::texture_report::TextureFallback;

const MAGIC: &[u8; 4] = b"glTF";
const VERSION: u32 = 2;
const JSON_CHUNK: u32 = 0x4E4F_534A;
const BIN_CHUNK: u32 = 0x004E_4942;
const HEADER_LEN: u64 = 12;
const CHUNK_HEADER_LEN: u64 = 8;

/// What a GLB export wrote.
#[derive(Debug, Clone, Default, PartialEq)]
#[non_exhaustive]
pub struct GlbSummary {
    /// Face-area samples of package materials, indexed by emitted material ordinal.
    pub viewport_samples: Vec<crate::SlotSamples>,
    /// The number of glTF nodes.
    pub nodes: usize,
    /// The number of glTF meshes.
    pub meshes: usize,
    /// The number of primitives, one per submesh.
    pub primitives: usize,
    /// The number of materials: one per sub-material the drawn submeshes use, and one for the
    /// engine's default material when any material ID falls back to it.
    pub materials: usize,
    /// The number of materials that have at least one texture.
    pub textured_materials: usize,
    /// The number of PNG images embedded; an image several materials use is embedded once.
    pub textures: usize,
    /// The number of pixels of all embedded images.
    pub texture_pixels: u64,
    /// The textures that were left out, with the reason: the material keeps its plain colour.
    pub texture_fallbacks: Vec<TextureFallback>,
    /// The number of material IDs drawn with the engine's default material, because the model
    /// has no readable material library or the library has no sub-material for them.
    pub default_material_ids: usize,
    /// The number of submeshes left out because their material draws nothing: collision,
    /// shield and helper geometry.
    pub hidden_primitives: usize,
    /// The number of bones written as nodes: those of a skinned model, and those of a skeleton
    /// file without meshes.
    pub bones: usize,
    /// The number of meshes that carry bone weights.
    pub skinned_meshes: usize,
    /// The number of vertices of all meshes.
    pub vertices: usize,
    /// The number of triangles of all meshes.
    pub triangles: usize,
    /// The number of morph targets written, over all meshes.
    pub morph_targets: usize,
    /// The animations that were asked for, in order, with what became of each; one without
    /// channels is not written.
    pub animations: Vec<AnimationSummary>,
    /// The length of the file in bytes.
    pub bytes: u64,
    /// The number of models written: 1 for a single model, one per scene node with a model.
    pub parts: usize,
    /// The number of scene models drawn at another level of detail than the one asked for,
    /// because they lack it.
    pub lod_fallbacks: usize,
    /// The number of scene meshes that are not written again because an earlier scene node holds
    /// the same model at the same level with the same material library; their nodes reference
    /// the first one's glTF mesh.
    pub shared_meshes: usize,
    /// The number of material requests of the written models that reuse an equal glTF material.
    pub shared_materials: usize,
    /// The number of texture references of materials that reuse an image another reference
    /// already uses, so the image is embedded once.
    pub shared_textures: usize,
    /// The number of lights written with `KHR_lights_punctual`.
    pub lights: usize,
}

/// Writes `model` as a GLB file to `out`: the JSON chunk first, then the binary data, streamed
/// block by block; `out` should be buffered.
///
/// # Errors
///
/// Returns [`GltfError::NoSuchLod`] when the model lacks the level of detail in `options`,
/// [`GltfError::TooLarge`] when it does not fit in a GLB file, and [`GltfError::Write`] when
/// `out` fails.
pub fn write_glb(
    model: &Model,
    options: &GlbOptions,
    out: &mut impl Write,
) -> Result<GlbSummary, GltfError> {
    write_glb_animated_with(model, &[], options, &NoTextures, out)
}

/// Writes `model` as a GLB file to `out` like [`write_glb`], taking the textures of
/// [`MaterialMode::Textures`] from `textures`.
///
/// The images are decoded, combined and PNG-encoded before the first byte is written, a few at a
/// time; one image is embedded once however many materials use it. At most
/// [`crate::MAX_TEXTURE_IMAGES`] images and [`crate::MAX_TEXTURE_PIXELS`] pixels are embedded; the textures
/// beyond are left out and listed like any texture that cannot be loaded.
///
/// # Errors
///
/// As [`write_glb`].
pub fn write_glb_with(
    model: &Model,
    options: &GlbOptions,
    textures: &dyn TextureLoader,
    out: &mut impl Write,
) -> Result<GlbSummary, GltfError> {
    write_glb_animated_with(model, &[], options, textures, out)
}

/// Writes `model` with `animations` as a GLB file to `out`; see [`write_glb`].
///
/// Each track of an animation moves the node of the bone with its controller ID: a bone node
/// when the skeleton is written (a skinned model or a skeleton file), otherwise the node a
/// static model's helper bone drives. Rotation and translation keys become one channel each,
/// linear between keys and constant for a single key; times are in seconds from the frame rate of
/// the animation. Tracks without such a bone are left out and listed in
/// [`GlbSummary::animations`].
///
/// # Errors
///
/// As [`write_glb`].
pub fn write_glb_animated(
    model: &Model,
    animations: &[Animation],
    options: &GlbOptions,
    out: &mut impl Write,
) -> Result<GlbSummary, GltfError> {
    write_glb_animated_with(model, animations, options, &NoTextures, out)
}

/// Writes `model` with `animations` as a GLB file to `out`, taking the textures from `textures`;
/// see [`write_glb_with`] and [`write_glb_animated`].
///
/// # Errors
///
/// As [`write_glb`].
pub fn write_glb_animated_with(
    model: &Model,
    animations: &[Animation],
    options: &GlbOptions,
    textures: &dyn TextureLoader,
    out: &mut impl Write,
) -> Result<GlbSummary, GltfError> {
    write_glb_animated_with_fallback(model, animations, options, Some(textures), None, out)
}

/// Writes the model using a resolved source fallback for missing material assignments.
///
/// # Errors
///
/// As [`write_glb`].
pub fn write_glb_animated_with_fallback(
    model: &Model,
    animations: &[Animation],
    options: &GlbOptions,
    textures: Option<&dyn TextureLoader>,
    fallback: Option<&Material>,
    out: &mut impl Write,
) -> Result<GlbSummary, GltfError> {
    write_model(model, animations, options, textures, fallback, out, None)
}

/// Writes a model and visits each emitted mesh in GLB order with its source vertex map.
///
/// The visitor borrows the map without copying vertex ordinals. It runs after the GLB
/// writer flushes successfully.
///
/// # Errors
/// Returns the same errors as the ordinary writer, or a write error from the visitor.
pub fn write_glb_observed(
    model: &Model,
    animations: &[Animation],
    options: &GlbOptions,
    textures: Option<&dyn TextureLoader>,
    fallback: Option<&Material>,
    out: &mut impl Write,
    visitor: &mut impl FnMut(MeshVertexMap<'_>) -> std::io::Result<()>,
) -> Result<GlbSummary, GltfError> {
    write_model(
        model,
        animations,
        options,
        textures,
        fallback,
        out,
        Some(visitor),
    )
}

fn write_model(
    model: &Model,
    animations: &[Animation],
    options: &GlbOptions,
    textures: Option<&dyn TextureLoader>,
    fallback: Option<&Material>,
    out: &mut impl Write,
    visitor: Option<&mut ObserveMesh<'_>>,
) -> Result<GlbSummary, GltfError> {
    let lod = find_lod(model, options.lod)?;
    let instance = Instance {
        model,
        lod: Some(lod),
        wrapper: None,
        plan: MaterialPlan::with_fallback(
            model.materials.library(),
            lod,
            fallback,
            textures.map(|loader| options.preview_images(loader)),
        ),
        twin: None,
    };
    let animations: Vec<&Animation> = animations.iter().collect();
    let content = Content {
        wrappers: &[],
        instances: &[instance],
        rig: None,
        animations: &animations,
        asset_extras: None,
        viewport_tiles: None,
    };
    write_instances(
        &content,
        options,
        textures.unwrap_or(&NoTextures),
        0,
        out,
        visitor.map(OutputVisitor::Mesh),
    )
}

/// Returns how many meshes the twin instances reuse instead of writing them again.
fn shared_meshes(instances: &[Instance<'_>], layout: &Layout<'_>) -> usize {
    instances
        .iter()
        .filter_map(|instance| instance.twin)
        .map(|twin| {
            layout
                .meshes
                .iter()
                .filter(|mesh| mesh.part == twin)
                .count()
        })
        .sum()
}

pub(crate) fn write_instances(
    content: &Content<'_, '_>,
    options: &GlbOptions,
    textures: &dyn TextureLoader,
    lod_fallbacks: usize,
    out: &mut impl Write,
    visitor: Option<OutputVisitor<'_, '_>>,
) -> Result<GlbSummary, GltfError> {
    let Content {
        wrappers,
        instances,
        rig,
        ..
    } = *content;
    let single = match (wrappers, instances) {
        ([], [instance]) => Some(instance),
        _ => None,
    };
    let binds = single.and_then(own_binds);
    let skeletal = rig
        .map(SceneRig::skeletal)
        .or_else(|| binds.as_deref().map(Skeletal::own));
    let mut layout = plan_layout(instances, options, skeletal);
    let images = texture_set(&mut layout, instances, options, textures);
    let animation_plans = animation_plans(&mut layout, content, single);
    layout.push_images(images.images.iter().map(|image| image.png.len() as u64));
    let (mut root, material_index) = document(content, &layout, &images, &animation_plans);
    root.asset.extras = content
        .asset_extras
        .map(serde_json::value::to_raw_value)
        .transpose()?;
    if options.material_indices {
        material_index.write(&mut root)?;
    }
    let total = write_file(&root, &layout, &images, options.json_byte_budget, out)?;
    if let Some(visitor) = visitor {
        visitor.observe(&root, &layout, instances, options.lod)?;
    }
    let defaulted = instances
        .iter()
        .map(|instance| instance.plan.defaulted())
        .sum();
    let drawn_nodes = wrappers.len()
        + instances
            .iter()
            .map(|instance| instance.model.nodes.len())
            .sum::<usize>();
    let mut summary = summarise(
        &root,
        &layout,
        defaulted,
        drawn_nodes,
        images,
        &animation_plans,
        total.len,
    );
    summary.parts = instances.len();
    summary.lod_fallbacks = lod_fallbacks;
    summary.shared_meshes = shared_meshes(instances, &layout);
    summary.shared_materials = material_index.shared;
    if options.material_indices {
        summary.viewport_samples =
            crate::viewport_colours::samples(content, &root, &layout, &material_index);
    }
    Ok(summary)
}

pub(crate) struct WrittenGlb {
    pub(crate) len: u64,
    pub(crate) binary_start: Option<u64>,
}

pub(crate) fn write_file(
    root: &json::Root,
    layout: &Layout<'_>,
    images: &TextureSet,
    json_byte_budget: Option<NonZeroU64>,
    out: &mut impl Write,
) -> Result<WrittenGlb, GltfError> {
    let json = glb_json::encode(root, json_byte_budget)?;
    let json_len = json.len() as u64;
    let bin_len = layout.len;
    let json_end = HEADER_LEN + CHUNK_HEADER_LEN + json_len;
    let binary_start = (bin_len > 0).then_some(json_end + CHUNK_HEADER_LEN);
    let total = binary_start.map_or(json_end, |start| start + bin_len);
    let too_large = || GltfError::TooLarge { len: total };
    let total_word = u32::try_from(total).map_err(|_| too_large())?;
    let json_word = u32::try_from(json_len).map_err(|_| too_large())?;
    let bin_word = u32::try_from(bin_len).map_err(|_| too_large())?;

    out.write_all(MAGIC)?;
    out.write_all(&VERSION.to_le_bytes())?;
    out.write_all(&total_word.to_le_bytes())?;
    out.write_all(&json_word.to_le_bytes())?;
    out.write_all(&JSON_CHUNK.to_le_bytes())?;
    out.write_all(&json)?;
    if bin_len > 0 {
        out.write_all(&bin_word.to_le_bytes())?;
        out.write_all(&BIN_CHUNK.to_le_bytes())?;
        layout.write(out, &images.images)?;
    }
    out.flush()?;
    Ok(WrittenGlb {
        len: total,
        binary_start,
    })
}

fn find_lod(model: &Model, level: u32) -> Result<&Lod, GltfError> {
    model
        .lods
        .iter()
        .find(|lod| lod.level == level)
        .ok_or_else(|| GltfError::NoSuchLod {
            lod: level,
            available: model
                .lods
                .iter()
                .map(|lod| format!("LOD{}", lod.level))
                .collect::<Vec<_>>()
                .join(", "),
        })
}
