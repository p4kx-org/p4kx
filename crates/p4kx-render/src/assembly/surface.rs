// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{HashMap, HashSet};

use p4kx_assembly::Assembly;
use p4kx_extraction::ArchiveDefaultMaterial;
use p4kx_extraction::model::Material;
use p4kx_extraction::{
    MissingSlotPreview, PreviewLighting, layered_base_key, preview_base, preview_lighting,
    preview_needs_sample,
};
use p4kx_settings::ModelMaterials;

use super::build::{BuildOptions, SharedMesh};
use super::pieces::Piece;
use super::{MaterialSuppressionReason, SurfacePass};

/// The start of the key a layered material's blended image has in place of a texture path.
pub(super) const LAYERED_PREFIX: &str = "layered:";

const DECAL_SHADERS: [&str; 2] = ["MeshDecal", "Decal"];

/// Unresolved slots can depend on geometry as well as the library and palette.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct SurfaceKey {
    materials: usize,
    palette: Option<usize>,
    id: u16,
    geometry: Option<usize>,
}

/// One baked image and its sampling policy for the selected preview mode.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct LayerImage {
    pub(super) material: Material,
    pub(super) atlas: bool,
}

/// How one material ID of a part is drawn.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Surface {
    pub(super) colour: [f32; 4],
    pub(super) pass: SurfacePass,
    pub(super) library_slot: Option<usize>,
    pub(super) texture: Option<String>,
    /// The layered material whose blended image is the texture, which a path does not name.
    pub(super) layered: Option<LayerImage>,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct SuppressedSurface {
    pub(super) slot: usize,
    pub(super) reason: MaterialSuppressionReason,
}

pub(super) struct ResolvedSurface {
    pub(super) surface: Option<Surface>,
    pub(super) suppression: Option<SuppressedSurface>,
}

impl ResolvedSurface {
    const fn suppressed(slot: usize, reason: MaterialSuppressionReason) -> Self {
        Self {
            surface: None,
            suppression: Some(SuppressedSurface { slot, reason }),
        }
    }
}

fn is_one_of(shader: &str, names: &[&str]) -> bool {
    names.iter().any(|name| shader.eq_ignore_ascii_case(name))
}

fn address<T>(value: &T) -> usize {
    std::ptr::from_ref(value) as usize
}

pub(super) fn surface_key(part: &Piece<'_>, id: u16) -> SurfaceKey {
    let geometry = part.materials.library().and_then(|library| {
        if library.material(id).is_none() {
            part.model.map(address)
        } else {
            None
        }
    });
    SurfaceKey {
        materials: address(part.materials),
        palette: part.palette.map(address),
        id,
        geometry,
    }
}

fn resolve_at(
    part: &Piece<'_>,
    key: SurfaceKey,
    options: &BuildOptions<'_>,
    fallback: Option<&Material>,
    lod: u32,
) -> ResolvedSurface {
    let mode = options.materials;
    if key.geometry.is_some()
        && let Some(library) = part.materials.library()
        && let Some(level) = part.model.and_then(|m| m.nearest_lod(lod))
        && let Some(preview) = MissingSlotPreview::for_lod(
            library,
            level,
            options
                .textures
                .map(|loader| (loader, super::VIEW_TEXTURE_MIP)),
        )
    {
        let surface = match preview {
            MissingSlotPreview::Projection => None,
            MissingSlotPreview::Colour([r, g, b]) => Some(Surface {
                colour: [r, g, b, 1.0],
                pass: SurfacePass::Opaque,
                library_slot: None,
                texture: None,
                layered: None,
            }),
            _ => return resolve(part, key.id, mode, fallback),
        };
        return ResolvedSurface {
            surface,
            suppression: None,
        };
    }
    resolve(part, key.id, mode, fallback)
}

fn resolve(
    part: &Piece<'_>,
    id: u16,
    mode: ModelMaterials,
    fallback: Option<&Material>,
) -> ResolvedSurface {
    let selected = part.materials.library().and_then(|library| {
        if fallback.is_some() && library.is_empty_slot(id) {
            return None;
        }
        let slot = if library.single { 0 } else { usize::from(id) };
        Some((slot, library.materials.get(slot)?, library.path.as_str()))
    });
    let Some((slot, found, path)) = selected else {
        return ResolvedSurface {
            surface: fallback.map_or_else(
                || surface_of(&Material::engine_default(), mode),
                |material| surface_of(material, mode),
            ),
            suppression: None,
        };
    };
    if found.hidden() {
        return ResolvedSurface::suppressed(slot, MaterialSuppressionReason::Hidden);
    }
    if found.is_static_overlay(path) {
        let reason = if found.is_illum_relief_decal() || found.is_empty_livery() {
            MaterialSuppressionReason::Decal
        } else {
            MaterialSuppressionReason::Hidden
        };
        return ResolvedSurface::suppressed(slot, reason);
    }
    if is_one_of(&found.shader, &DECAL_SHADERS) {
        return ResolvedSurface::suppressed(slot, MaterialSuppressionReason::Decal);
    }
    let tinted = part.palette.and_then(|palette| palette.apply(found));
    let Some(mut surface) = surface_of(tinted.as_ref().unwrap_or(found), mode) else {
        return ResolvedSurface::suppressed(slot, MaterialSuppressionReason::Decal);
    };
    surface.library_slot = Some(slot);
    ResolvedSurface {
        surface: Some(surface),
        suppression: None,
    }
}

impl Surface {
    fn set_layer_image(&mut self, material: &Material, mode: ModelMaterials, key: &str) {
        let atlas =
            mode == ModelMaterials::Colours && p4kx_extraction::uses_layered_colour_atlas(material);
        // The same maps can serve an opaque atlas and a translucent whole-image sample.
        let prefix = if atlas {
            "layered:atlas:"
        } else {
            LAYERED_PREFIX
        };
        self.texture = Some(format!("{prefix}{key}"));
        self.layered = Some(LayerImage {
            material: material.clone(),
            atlas,
        });
    }

    pub(super) const fn draw_colour(&self, texture: Option<u32>) -> [f32; 4] {
        if self.layered.is_some() && texture.is_some() {
            [1.0, 1.0, 1.0, self.colour[3]]
        } else {
            self.colour
        }
    }

    pub(super) fn sampled_colour(&self, sample: [f32; 3]) -> [f32; 4] {
        // Layer images already include the tint. Plain maps multiply the material colour.
        let [red, green, blue, parameter] = self.colour;
        let [r, g, b] = sample;
        if self.layered.is_some() {
            [r, g, b, parameter]
        } else {
            [red * r, green * g, blue * b, parameter]
        }
    }
}

/// Resolves the plain colour and the image that can supply colour or texture detail.
pub(super) fn surface_of(material: &Material, mode: ModelMaterials) -> Option<Surface> {
    if is_one_of(&material.shader, &DECAL_SHADERS) {
        return None;
    }
    if material.is_masked_illum_decal() {
        if mode == ModelMaterials::Colours {
            return None;
        }
        let ([red, green, blue], texture) = preview_base(material, true);
        return Some(Surface {
            colour: [red, green, blue, material.alpha_test.clamp(0.0, 1.0)],
            pass: SurfacePass::Cutout,
            library_slot: None,
            texture: Some(texture?),
            layered: None,
        });
    }
    let opacity = material.opacity.clamp(0.0, 1.0);
    let masked = material.alpha_test > 0.0 && !material.is_transparent_effect();
    let alpha = if material.is_glass() {
        material.glass_opacity(opacity)
    } else if masked {
        1.0
    } else {
        opacity
    };
    let (pass, parameter) = if alpha < 1.0 {
        (SurfacePass::Translucent, alpha)
    } else if material.uses_wear_vertex_colours() {
        (SurfacePass::Tinted, alpha)
    } else {
        match preview_lighting(material) {
            PreviewLighting::Diffuse => (SurfacePass::Opaque, alpha),
            PreviewLighting::Metal => (SurfacePass::Metal, alpha),
            PreviewLighting::Coated(reflectance) => (SurfacePass::Coated, reflectance),
        }
    };
    let use_image = mode == ModelMaterials::Textures || preview_needs_sample(material);
    let atlas = (use_image && mode == ModelMaterials::Colours)
        .then(|| p4kx_extraction::primary_colour_atlas(material))
        .flatten();
    let blend = (use_image && atlas.is_none())
        .then(|| layered_base_key(material))
        .flatten();
    let ([red, green, blue], plain) = preview_base(material, use_image && blend.is_none());
    let mut surface = Surface {
        colour: [red, green, blue, parameter],
        pass,
        library_slot: None,
        layered: None,
        texture: atlas.or(plain),
    };
    if let Some(key) = blend {
        surface.set_layer_image(material, mode, &key);
    }
    Some(surface)
}

/// The surfaces of the material ranges of a scene, the distinct texture keys they want in order,
/// and the layered materials whose blended images some keys stand for.
pub(super) struct SceneSurfaces {
    pub(super) surfaces: HashMap<SurfaceKey, ResolvedSurface>,
    pub(super) wanted: Vec<String>,
    layered: HashMap<String, SurfaceKey>,
}

impl SceneSurfaces {
    pub(super) fn layer_image(&self, path: &str) -> Option<&LayerImage> {
        let key = self.layered.get(path)?;
        self.surfaces.get(key)?.surface.as_ref()?.layered.as_ref()
    }
}

/// Resolves the surface of every material range the parts use, once per library, palette and
/// material ID, and lists the distinct texture keys they want.
pub(super) fn surfaces_of(
    pieces: &[Piece<'_>],
    model_of: &[Option<usize>],
    meshes: &[Option<SharedMesh>],
    options: &BuildOptions<'_>,
    assembly: &Assembly,
) -> SceneSurfaces {
    let lod = assembly.lod();
    let fallback = assembly
        .default_material(lod)
        .and_then(ArchiveDefaultMaterial::material);
    let mut surfaces = HashMap::new();
    let mut layered = HashMap::new();
    let mut wanted: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for (at, part) in pieces.iter().enumerate() {
        let mesh = model_of
            .get(at)
            .copied()
            .flatten()
            .and_then(|id| meshes.get(id))
            .and_then(Option::as_ref);
        let Some(mesh) = mesh else {
            continue;
        };
        for range in &mesh.ranges {
            let key = surface_key(part, range.material);
            surfaces.entry(key).or_insert_with(|| {
                let resolved = resolve_at(part, key, options, fallback, lod);
                let surface = resolved.surface.as_ref();
                if let Some(path) = surface.and_then(|s| s.texture.as_ref())
                    && seen.insert(path.clone())
                {
                    wanted.push(path.clone());
                    if surface.is_some_and(|s| s.layered.is_some()) {
                        layered.insert(path.clone(), key);
                    }
                }
                resolved
            });
        }
    }
    SceneSurfaces {
        surfaces,
        wanted,
        layered,
    }
}

#[cfg(test)]
mod tests;
