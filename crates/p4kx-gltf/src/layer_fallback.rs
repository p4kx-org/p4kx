// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_model::{Material, Mesh};

use crate::layer_plan::{self, Layered};
use crate::shading::preview;
use crate::texture_cache::{Decoded, SourceStore};

/// Evidence for the red vertex channel used by unmasked wear layers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct VertexWear {
    unworn: bool,
}

impl VertexWear {
    /// Only referenced vertices with a complete colour stream can prove zero wear.
    #[must_use]
    pub fn from_indices(mesh: &Mesh, indices: &[u32]) -> Self {
        // The wear weight is 1 - red.
        let unworn = !indices.is_empty()
            && mesh.colours.as_ref().is_some_and(|colours| {
                colours.len() == mesh.positions.len()
                    && indices
                        .iter()
                        .all(|&index| matches!(colours.get(index as usize), Some([u8::MAX, ..])))
            });
        Self { unworn }
    }

    /// Returns the linear base paint when it completely determines the preview colour.
    #[must_use]
    pub fn intact_colour(self, material: &Material) -> Option<[f32; 3]> {
        self.paint(material).map(|paint| paint.colour)
    }

    /// Returns the flat finish for solid paint whose wear maps cannot contribute.
    #[must_use]
    pub fn flat_colour(self, material: &Material, has_primary_uvs: bool) -> Option<[f32; 3]> {
        if self.unworn || has_primary_uvs {
            return self.intact_colour(material);
        }
        // Without coordinates the viewer and GLB use the authored layer blend.
        paint_if(material, |_| true)?;
        Some(preview::preview_base(material, false).0)
    }

    pub(crate) fn paint(self, material: &Material) -> Option<PrimaryPaint> {
        if self.unworn {
            paint_if(material, |_| true)
        } else {
            None
        }
    }
}

pub(crate) struct PrimaryPaint {
    pub(crate) colour: [f32; 3],
    pub(crate) roughness: f32,
}

/// Selects solid paint only when the wear layer cannot contribute to this draw.
pub(crate) fn paint_if(
    material: &Material,
    unworn: impl FnOnce(&IntactBase<'_>) -> bool,
) -> Option<PrimaryPaint> {
    if !material.shader.eq_ignore_ascii_case("HardSurface")
        || !material.shares_layers_by_vertex_colours()
        || !IntactBase::unpainted_trim(material)
        || material.has_diffuse_map()
        || material.is_transparent_effect()
        || material.opacity < 1.0
        || material.alpha_test != 0.0
    {
        return None;
    }
    let plan = layer_plan::preview_layers(material)?;
    if plan.macro_ao.is_some() || plan.layers.iter().any(|layer| layer.cutout) {
        return None;
    }
    let base = IntactBase::of(&plan)?;
    unworn(&base).then_some(PrimaryPaint {
        colour: base.colour,
        roughness: plan.layers.first()?.roughness,
    })
}

/// A solid primary finish under an unmasked layer of wear.
pub(crate) struct IntactBase<'a> {
    colour: [f32; 3],
    diffuse: &'a str,
    specular: &'a str,
}

impl<'a> IntactBase<'a> {
    pub(crate) fn of(plan: &'a Layered) -> Option<Self> {
        let [base, trim] = plan.layers.as_slice() else {
            return None;
        };
        if plan.mask.is_some()
            || !plan.refused.is_empty()
            || base.diffuse.is_some()
            || base.specular_map.is_some()
            || base.metal > 0.0
        {
            return None;
        }
        Some(Self {
            colour: base.colour,
            diffuse: &trim.diffuse.as_ref()?.0.path,
            specular: &trim.specular_map.as_ref()?.0.path,
        })
    }

    /// The authored paint must be checked per material because several materials can share a job.
    pub(crate) fn unpainted_trim(material: &Material) -> bool {
        let [_, secondary] = material.layers.as_slice() else {
            return false;
        };
        !preview::has_paint(secondary)
            && secondary.surface.as_ref().is_some_and(|surface| {
                preview::white(surface.diffuse) && preview::white(surface.specular)
            })
    }

    pub(crate) fn failed_maps(&self, mut failed: impl FnMut(&str) -> bool) -> bool {
        failed(self.diffuse) && failed(self.specular)
    }

    /// Requires two failed source reads, including failures at the texture header.
    pub(crate) fn colour(&self, store: &SourceStore<'_>, decoded: &Decoded) -> Option<[f32; 3]> {
        self.failed_maps(|path| store.load_failed(decoded, path))
            .then_some(self.colour)
    }
}
