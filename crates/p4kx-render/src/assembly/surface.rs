// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{HashMap, HashSet};

use p4kx_assembly::Assembly;
use p4kx_extraction::ArchiveDefaultMaterial;
use p4kx_extraction::model::{Material, PaletteSlot};
use p4kx_extraction::{
    MissingSlotPreview, PreviewLighting, VertexWear, layered_base_key, preview_base,
    preview_lighting, preview_needs_sample,
};
use p4kx_settings::ModelMaterials;

use super::build::{BuildOptions, SharedMesh};
use super::flatten::Range;
use super::pieces::Piece;
use super::{MaterialSuppressionReason, SurfacePass};

/// The start of the key a layered material's blended image has in place of a texture path.
pub(super) const LAYERED_PREFIX: &str = "layered:";

const DECAL_SHADERS: [&str; 2] = ["MeshDecal", "Decal"];

/// Geometry distinguishes unresolved slots, empty decals and displays sharing a library.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct SurfaceKey {
    materials: usize,
    palette: Option<usize>,
    id: u16,
    geometry: Option<usize>,
    wear: VertexWear,
}

/// One baked image and its sampling policy for the selected preview mode.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct LayerImage {
    pub(super) material: Material,
    pub(super) atlas: bool,
}

/// A diffuse image whose surviving texels retain partial coverage.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct DecalImage {
    pub(super) path: String,
    pub(super) cutoff: f32,
}

/// How one material ID of a part is drawn.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Surface {
    pub(super) colour: [f32; 4],
    pub(super) pass: SurfacePass,
    pub(super) library_slot: Option<usize>,
    pub(super) texture: Option<String>,
    pub(super) decal: Option<DecalImage>,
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
        if p4kx_extraction::display_needs_geometry(library, id) {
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
        wear: VertexWear::default(),
    }
}

pub(super) fn range_key(part: &Piece<'_>, range: &Range) -> SurfaceKey {
    SurfaceKey {
        wear: range.wear,
        ..surface_key(part, range.material)
    }
}

fn resolve_at(
    part: &Piece<'_>,
    key: SurfaceKey,
    options: &BuildOptions<'_>,
    fallback: Option<&Material>,
    lod: u32,
) -> ResolvedSurface {
    let resolve_slot = |id| resolve(part, id, options.materials, fallback, key.wear);
    let Some((library, level)) = key
        .geometry
        .and_then(|_| Some((part.materials.library()?, part.model?.nearest_lod(lod)?)))
    else {
        return resolve_slot(key.id);
    };
    if library.material(key.id).is_some() {
        if p4kx_extraction::empty_decal_slot(library, level) == Some(key.id) {
            return ResolvedSurface::suppressed(
                usize::from(key.id),
                MaterialSuppressionReason::Decal,
            );
        }
        let display = p4kx_extraction::display_material_id(library, level, key.id);
        return resolve_slot(display);
    }
    if let Some(preview) = MissingSlotPreview::for_lod(
        library,
        level,
        options
            .textures
            .map(|loader| (loader, super::VIEW_TEXTURE_MIP)),
    ) {
        let surface = match preview {
            MissingSlotPreview::Projection => None,
            MissingSlotPreview::Colour([r, g, b]) => Some(Surface {
                colour: [r, g, b, 1.0],
                pass: SurfacePass::Opaque,
                library_slot: None,
                texture: None,
                decal: None,
                layered: None,
            }),
            _ => return resolve_slot(key.id),
        };
        return ResolvedSurface {
            surface,
            suppression: None,
        };
    }
    resolve_slot(key.id)
}

fn resolve(
    part: &Piece<'_>,
    id: u16,
    mode: ModelMaterials,
    fallback: Option<&Material>,
    wear: VertexWear,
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
    let tinted = part.palette.and_then(|palette| palette.apply(found));
    let material = tinted.as_ref().unwrap_or(found);
    if let Some([r, g, b]) = wear.intact_colour(material) {
        let (pass, parameter) = surface_pass(material, mode);
        return ResolvedSurface {
            surface: Some(Surface {
                colour: [r, g, b, parameter],
                pass,
                library_slot: Some(slot),
                texture: None,
                decal: None,
                layered: None,
            }),
            suppression: None,
        };
    }
    let Some(mut surface) = surface_of(material, mode) else {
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

fn is_masked_mesh_decal(material: &Material) -> bool {
    const FLAGS: [&str; 3] = ["DIFFUSE_MAP", "VERTDATA", "USE_DAMAGE_MAP"];
    let mut flags = material
        .string_gen_mask
        .split('%')
        .filter(|flag| !flag.is_empty());
    material.shader.eq_ignore_ascii_case("MeshDecal")
        && material.alpha_test > 0.0
        && material.glow == 0.0
        && material.layers.is_empty()
        && FLAGS
            .iter()
            .all(|required| flags.clone().any(|flag| flag == *required))
        && flags.all(|flag| FLAGS.contains(&flag))
        && material.has_diffuse_map()
        && material
            .public_param("DecalDiffuseOpacity")
            .is_none_or(|value| value[0] > 0.0)
}

fn surface_pass(material: &Material, mode: ModelMaterials) -> (SurfacePass, f32) {
    let opacity = material.opacity.clamp(0.0, 1.0);
    let masked = material.alpha_test > 0.0 && !material.is_transparent_effect();
    let alpha = if material.is_glass() {
        material.glass_opacity(opacity)
    } else if masked {
        1.0
    } else {
        opacity
    };
    if is_palette_film(material) {
        (SurfacePass::GlassFilm, alpha)
    } else if material.is_clear_refractive_pane() {
        (SurfacePass::RefractivePane, alpha)
    } else if alpha < 1.0 {
        let mapped = mode == ModelMaterials::Textures
            && (material.is_transparent_effect() || material.shader.eq_ignore_ascii_case("UIMesh"))
            && material.alpha_test == 0.0
            && material.layers.is_empty()
            && material.has_diffuse_map();
        if mapped {
            (SurfacePass::BlendedTexture, alpha)
        } else {
            (SurfacePass::Translucent, alpha)
        }
    } else if material.uses_wear_vertex_colours() {
        (SurfacePass::Tinted, alpha)
    } else {
        match preview_lighting(material) {
            PreviewLighting::Diffuse => (SurfacePass::Opaque, alpha),
            PreviewLighting::Metal => (SurfacePass::Metal, alpha),
            PreviewLighting::Coated(reflectance) => (SurfacePass::Coated, reflectance),
        }
    }
}

fn is_palette_film(material: &Material) -> bool {
    let mut flags = material.string_gen_mask.split('%');
    material.is_glass()
        && material.palette == Some(PaletteSlot::Glass)
        && material.tinted
        && material.diffuse.iter().any(|&value| value < 1.0)
        && material.tints_by_vertex_colours()
        && flags.clone().any(|flag| flag == "THIN_FILM")
        && flags.clone().any(|flag| flag == "USE_TINT_PALETTE")
        && !flags.any(|flag| flag == "REFRACTION")
        && material.alpha_test == 0.0
        && material.opacity >= 1.0
        && !material.has_diffuse_map()
        && material
            .public_param("ThinFilmStrength")
            .is_some_and(|value| value[0] > 0.0)
        && material
            .public_param("GlassTintStrength")
            .is_none_or(|value| value[0] >= 1.0)
}

/// Resolves the plain colour and the image that can supply colour or texture detail.
pub(super) fn surface_of(material: &Material, mode: ModelMaterials) -> Option<Surface> {
    if material.is_masked_illum_decal() || is_masked_mesh_decal(material) {
        if mode == ModelMaterials::Colours {
            return None;
        }
        let ([red, green, blue], texture) = preview_base(material, true);
        let path = texture?;
        if let Some(opacity) = material.masked_decal_opacity() {
            let cutoff = material.alpha_test;
            return Some(Surface {
                colour: [red, green, blue, opacity],
                pass: SurfacePass::BlendedTexture,
                library_slot: None,
                texture: Some(format!("decal:{:08x}:{path}", cutoff.to_bits())),
                decal: Some(DecalImage { path, cutoff }),
                layered: None,
            });
        }
        return Some(Surface {
            colour: [red, green, blue, material.alpha_test.clamp(0.0, 1.0)],
            pass: SurfacePass::Cutout,
            library_slot: None,
            texture: Some(path),
            decal: None,
            layered: None,
        });
    }
    if is_one_of(&material.shader, &DECAL_SHADERS) {
        return None;
    }
    let (pass, parameter) = surface_pass(material, mode);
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
        decal: None,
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
    prepared: HashMap<String, SurfaceKey>,
}

impl SceneSurfaces {
    fn prepared_surface(&self, key: &str) -> Option<&Surface> {
        self.surfaces.get(self.prepared.get(key)?)?.surface.as_ref()
    }

    pub(super) fn layer_image(&self, key: &str) -> Option<&LayerImage> {
        self.prepared_surface(key)?.layered.as_ref()
    }

    pub(super) fn decal_image(&self, key: &str) -> Option<&DecalImage> {
        self.prepared_surface(key)?.decal.as_ref()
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
    let mut prepared = HashMap::new();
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
            let key = range_key(part, range);
            surfaces.entry(key).or_insert_with(|| {
                let resolved = resolve_at(part, key, options, fallback, lod);
                let surface = resolved.surface.as_ref();
                if let Some(path) = surface.and_then(|s| s.texture.as_ref())
                    && seen.insert(path.clone())
                {
                    wanted.push(path.clone());
                    if surface.is_some_and(|s| s.layered.is_some() || s.decal.is_some()) {
                        prepared.insert(path.clone(), key);
                    }
                }
                resolved
            });
        }
    }
    SceneSurfaces {
        surfaces,
        wanted,
        prepared,
    }
}

#[cfg(test)]
mod tests;
