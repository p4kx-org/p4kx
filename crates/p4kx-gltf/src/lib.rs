// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Writes a [`p4kx_model::Model`] as one glTF 2.0 binary file (GLB).
//!
//! [`write_glb`] converts the model from `CryEngine` coordinates (Z up) to glTF's (Y up), keeps
//! metres, turns every node into a glTF node with its transform and every mesh into a glTF mesh
//! with one primitive per submesh. The model's material library becomes glTF materials: with
//! [`MaterialMode::Colours`] plain colours, opacity, roughness, metalness and emissive colour
//! without textures; submeshes whose material draws nothing are left out, and a material ID the
//! library lacks, or a model without a readable library, gets the engine's default material. With
//! [`MaterialMode::Textures`] and [`write_glb_with`] the diffuse, normal and specular maps of the
//! materials, which a [`TextureLoader`] supplies, are embedded as PNG images; one that cannot be
//! loaded leaves the plain colour and is reported. A skinned model is written with its skeleton:
//! the bones as nodes, one glTF skin over all of them with inverse bind matrices, and `JOINTS_n`
//! and `WEIGHTS_n` on the skinned meshes; a model with bones and no meshes is written as its bone
//! nodes. [`write_glb_animated`] adds glTF animations that move those bone nodes, or the nodes a
//! static model's helper bones drive, with rotation and translation channels. The binary data is
//! streamed to the writer after the JSON.
//!
//! [`write_scene_glb`] writes a [`Scene`]: a tree of named, placed nodes that hold models, each
//! drawn with the material library the scene gives it and, if the part has one, a
//! [`p4kx_model::TintPalette`], in plain colours and without skeletons unless
//! [`Scene::with_skeleton`] binds its skinned meshes to one. Equal materials are written once.
//! [`write_scene_glb_with`] adds the textures of [`MaterialMode::Textures`], shared between parts
//! like the materials. A scene node may also hold a [`SceneLight`], written with
//! the `KHR_lights_punctual` extension.
//!
//! [`write_rigged_glb`] writes [`RigPiece`]s worn on one shared skeleton, such as the pieces of
//! armour on a body: the bones once, one skin, and the bones of each piece matched to the
//! skeleton by name. [`write_rigged_glb_with`] adds the textures of the materials.

mod airlock_trim;
mod animations;
mod atlas_colour;
mod axes;
mod block_data;
mod colour_samples;
mod display_material;
mod display_ranges;
mod document;
mod empty_decal;
mod error;
mod factory_bow_reflectance;
mod glb;
mod glb_json;
mod glb_options;
mod glb_plan;
mod indexed_surface;
mod instance;
mod layer_bake;
mod layer_fallback;
mod layer_finish;
mod layer_jobs;
mod layer_make;
mod layer_plan;
mod layer_sample;
mod layer_sampling;
mod layer_smoothness;
mod layer_view;
mod layout;
mod mapped_emission;
mod material_alpha;
mod material_index;
mod material_textures;
mod materials;
mod mesh_primitive_map;
mod mesh_vertex_map;
mod missing_slot_preview;
mod morphs;
mod nodes;
mod package_support;
mod rig;
mod rig_addresses;
mod rig_animation;
mod rig_emission;
mod rig_mount;
mod rig_shaders;
mod runtime_effects;
mod scene;
mod scene_glb_observer;
mod scene_light;
mod scene_nodes;
mod scene_rig;
mod shading;
mod skin;
mod surface_finish;
mod texture_assemble;
mod texture_budget;
mod texture_cache;
mod texture_finish_plan;
mod texture_loader;
mod texture_make;
mod texture_origins;
mod texture_pixels;
mod texture_plan;
mod texture_report;
mod texture_roles;
mod viewport_colours;
pub use colour_samples::viewport_faces::{FaceSample, SlotSamples, plan_viewport_uvs};
mod viewport_tiles;

pub use animations::AnimationSummary;
pub use atlas_colour::{ATLAS_MIP, atlas_colour};
pub use colour_samples::{
    COLOUR_SAMPLE_MIP, CUTOUT_MIP, is_colour_atlas, primary_colour_atlas, uses_layered_colour_atlas,
};
pub use display_material::{display_material_id, display_needs_geometry};
pub use display_ranges::DisplayRanges;
pub use empty_decal::empty_decal_slot;
pub use error::GltfError;
pub use glb::{
    GlbOptions, GlbSummary, MaterialMode, VertexColours, write_glb, write_glb_animated,
    write_glb_animated_with, write_glb_animated_with_fallback, write_glb_observed, write_glb_with,
};
pub use layer_fallback::VertexWear;
pub use layer_plan::{draws_layer_diffuse, uses_layer_cutout};
pub use layer_sample::LayerSample;
pub use layer_view::{
    layered_base_key, layered_base_samples, layered_base_texture, layered_base_textures,
    layered_sample_key,
};
pub use materials::base_colour_factor;
pub use mesh_primitive_map::{MeshPrimitiveMap, PrimitiveMaterialSource};
pub use mesh_vertex_map::{MeshVertexMap, write_scene_glb_observed};
pub use missing_slot_preview::MissingSlotPreview;
pub use morphs::MorphTarget;
pub use package_support::{
    DrawnMaterial, NodeTransform, TextureFile, drawn_materials, drawn_materials_with_fallback,
    light_node_transform, node_transform, texture_path,
};
pub use rig::{
    RigPiece, write_rigged_glb, write_rigged_glb_animated, write_rigged_glb_animated_observed,
    write_rigged_glb_animated_observed_with_vertex_maps, write_rigged_glb_animated_with,
    write_rigged_glb_with, write_rigged_glb_with_vertex_maps,
};
pub use rig_addresses::{RiggedBufferSource, RiggedBufferView, RiggedJsonAddress};
pub use rig_animation::{RigAnimation, SampledAnimation, SampledBone, SampledWeights};
pub use rig_emission::{
    RiggedGlbEmission, RiggedMaterialEmission, RiggedMaterialTexture, RiggedPartEmission,
};
pub use rig_mount::RigMount;
pub use scene::{Scene, SceneNode, ScenePart, write_scene_glb, write_scene_glb_with};
pub use scene_glb_observer::{
    EmittedSceneWrapper, SceneGlbObservation, write_scene_glb_observing_wrappers,
};
pub use scene_light::{SceneLight, SceneLightKind};
pub use shading::preview::{PreviewLighting, preview_base, preview_lighting, preview_needs_sample};
pub use shading::{Shading, shading};
pub use texture_loader::{LoadedTexture, TextureLoadError, TextureLoader};
pub use texture_origins::{
    TextureComponents, TextureMaterialSource, TextureReadId, TextureReadUse,
};
pub use texture_plan::{MAX_TEXTURE_IMAGES, MAX_TEXTURE_PIXELS};
pub use texture_report::{TextureFallback, TextureRole};
pub use texture_roles::diffuse_texture_path;
pub use viewport_tiles::{ViewportTile, ViewportTiles};
