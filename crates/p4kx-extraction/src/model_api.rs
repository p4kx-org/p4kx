// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

pub use p4kx_gltf::{
    ATLAS_MIP, AnimationSummary, COLOUR_SAMPLE_MIP, CUTOUT_MIP, DisplayRanges, GlbOptions,
    GlbSummary, GltfError, LayerSample, LoadedTexture, MAX_TEXTURE_IMAGES, MAX_TEXTURE_PIXELS,
    MaterialMode, MissingSlotPreview, PreviewLighting, TextureFallback, TextureLoadError,
    TextureLoader, TextureRole, VertexWear, atlas_colour, base_colour_factor, diffuse_texture_path,
    display_material_id, display_needs_geometry, draws_layer_diffuse, empty_decal_slot,
    is_colour_atlas, layered_base_key, layered_base_samples, layered_base_texture,
    layered_base_textures, layered_sample_key, preview_base, preview_lighting,
    preview_needs_sample, primary_colour_atlas, texture_path, uses_layer_cutout,
    uses_layered_colour_atlas,
};
pub use p4kx_model as model;

pub use crate::model_chunk_source_info::{
    MODEL_CHUNK_SOURCE_INFO_VERSION, ModelChunkLayoutInfo, ModelChunkSourceInfo, ModelChunkSpanInfo,
};
pub use crate::model_info::{
    BoneInfo, ChunkInfo, ChunkJson, LodInfo, MeshInfo, ModelInfo, NodeInfo,
};
pub use crate::model_info_animations::{AnimationInfo, UnreadInfo};
pub use crate::model_info_materials::*;
pub use crate::model_source::{
    ArchiveDefaultMaterial, ArchiveDefaultMaterialState, GlbGeometryPublication, ModelSource,
};
pub use crate::model_textures::{ArchiveTextures, MAX_MODEL_TEXTURE_PIXELS};
