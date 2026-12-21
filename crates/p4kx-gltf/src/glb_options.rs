// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::num::NonZeroU64;

use p4kx_model::{MAX_INFLUENCES, Material};

use crate::TextureLoader;
use crate::missing_slot_preview::PreviewImages;

/// How an export writes the materials.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum MaterialMode {
    /// Plain colours: base colour, opacity, roughness, metalness and emissive colour, no
    /// textures.
    #[default]
    Colours,
    /// The plain colours with the textures of the materials as embedded PNG images: the diffuse
    /// map as base colour, the normal map, and a metallic-roughness image made of the smoothness
    /// in the normal map's alpha channel and the metalness of the specular map. A texture that
    /// cannot be loaded leaves the material's plain colour, and is listed in the summary.
    Textures,
}

/// Which materials get the vertex colours of their mesh as `COLOR_0`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum VertexColours {
    /// None.
    Off,
    /// [Glass and wear maps](Material::tints_by_vertex_colours) that multiply vertex RGB into the base colour.
    #[default]
    Tints,
    /// Those and the layered surfaces whose layer shares they are, for consumers that read them as
    /// shares, such as the Blender package.
    TintsAndShares,
}

impl VertexColours {
    /// Returns whether the primitives of `material` carry the vertex colours.
    #[must_use]
    pub fn admits(self, material: &Material) -> bool {
        match self {
            Self::Off => false,
            Self::Tints => material.tints_by_vertex_colours(),
            Self::TintsAndShares => material.reads_vertex_colours(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ColourSampling {
    None,
    MissingSlots,
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum RigMaterials {
    Embedded,
    Families,
    Sources,
}

/// The choices of a GLB export.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct GlbOptions {
    /// The level of detail to export, 0 for the most detailed.
    pub lod: u32,
    /// How to write the materials.
    pub materials: MaterialMode,
    /// The mip level of the textures, 0 for the largest; a texture with fewer mips gives its
    /// smallest.
    pub texture_mip: u32,
    /// Which vertex colours to write as `COLOR_0`.
    pub vertex_colours: VertexColours,
    /// The most bones a vertex is weighted to in the skins of the file, 1 to 8: the strongest ones
    /// are kept and their weights scaled to add up to 1. At most 4 writes `JOINTS_0` and
    /// `WEIGHTS_0` only, for viewers that ignore the second set.
    pub max_influences: usize,
    /// Writes each material's `p4kx_index` and marks static overlays with `p4kx_static_overlay`.
    /// The rigged writers ignore this flag.
    pub material_indices: bool,
    pub(crate) rig_materials: RigMaterials,
    pub(crate) sampling: ColourSampling,
    pub(crate) stencil_uvs: bool,
    pub(crate) json_byte_budget: Option<NonZeroU64>,
}

impl Default for GlbOptions {
    fn default() -> Self {
        Self {
            lod: 0,
            materials: MaterialMode::Colours,
            texture_mip: 0,
            vertex_colours: VertexColours::Tints,
            max_influences: MAX_INFLUENCES,
            material_indices: false,
            rig_materials: RigMaterials::Embedded,
            sampling: ColourSampling::None,
            stencil_uvs: false,
            json_byte_budget: None,
        }
    }
}

impl GlbOptions {
    pub(crate) fn preview_images<'a>(&self, loader: &'a dyn TextureLoader) -> PreviewImages<'a> {
        if self.materials == MaterialMode::Textures || self.sampling != ColourSampling::None {
            PreviewImages::Pixels(loader, self.texture_mip)
        } else {
            PreviewImages::Directory(loader)
        }
    }

    pub(crate) fn package_previews(&self) -> bool {
        self.sampling == ColourSampling::MissingSlots
            && self.materials == MaterialMode::Colours
            && self.material_indices
    }

    /// Uses plain indexed materials with image reads limited to verified missing-slot previews.
    #[must_use]
    pub const fn with_package_previews(mut self) -> Self {
        self.materials = MaterialMode::Colours;
        self.material_indices = true;
        self.sampling = ColourSampling::MissingSlots;
        self
    }

    /// Returns the options with the level of detail `lod`.
    #[must_use]
    pub const fn with_lod(mut self, lod: u32) -> Self {
        self.lod = lod;
        self
    }

    /// Returns the options with the material mode `materials`.
    #[must_use]
    pub const fn with_materials(mut self, materials: MaterialMode) -> Self {
        self.materials = materials;
        self
    }

    /// Samples opaque metal layers and diffuse tiles for plain colours without embedding images.
    #[must_use]
    pub const fn with_colour_samples(mut self) -> Self {
        self.sampling = ColourSampling::All;
        self
    }

    /// Returns the options with the texture mip level `mip`, 0 for the largest.
    #[must_use]
    pub const fn with_texture_mip(mut self, mip: u32) -> Self {
        self.texture_mip = mip;
        self
    }

    /// Returns the options with at most `count` bones per vertex, clamped to 1 to 8.
    #[must_use]
    pub fn with_max_influences(mut self, count: usize) -> Self {
        self.max_influences = count.clamp(1, MAX_INFLUENCES);
        self
    }

    /// Returns the options with the `extras` `p4kx_index` on every material.
    #[must_use]
    pub const fn with_material_indices(mut self) -> Self {
        self.material_indices = true;
        self
    }

    /// Marks character surfaces and selects scalp density for the Blender importer.
    #[must_use]
    pub const fn with_rig_shaders(mut self) -> Self {
        if matches!(self.rig_materials, RigMaterials::Embedded) {
            self.rig_materials = RigMaterials::Families;
        }
        self
    }

    /// Marks unambiguous rig materials with their piece and library slot.
    #[must_use]
    pub const fn with_rig_sources(mut self) -> Self {
        self.rig_materials = RigMaterials::Sources;
        self
    }

    /// Returns the options that also write the vertex colours of layered surfaces, the shares of
    /// their layers, unless vertex colours are off.
    #[must_use]
    pub const fn with_layer_vertex_colours(mut self) -> Self {
        if matches!(self.vertex_colours, VertexColours::Tints) {
            self.vertex_colours = VertexColours::TintsAndShares;
        }
        self
    }

    /// Includes usable `TEXCOORD_1` data on primitives whose `HardSurface` stencil requests it.
    #[must_use]
    pub const fn with_stencil_uvs(mut self) -> Self {
        self.stencil_uvs = true;
        self
    }

    /// Returns the options with a byte budget for the padded GLB JSON chunk.
    #[must_use]
    pub const fn with_json_byte_budget(mut self, budget: NonZeroU64) -> Self {
        self.json_byte_budget = Some(budget);
        self
    }

    /// Returns the options without vertex colours.
    #[must_use]
    pub const fn without_vertex_colours(mut self) -> Self {
        self.vertex_colours = VertexColours::Off;
        self
    }

    /// Returns whether any vertex colours are written.
    #[must_use]
    pub const fn writes_vertex_colours(&self) -> bool {
        !matches!(self.vertex_colours, VertexColours::Off)
    }
}
