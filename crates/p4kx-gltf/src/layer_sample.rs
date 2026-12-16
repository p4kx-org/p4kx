// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_model::{Material, Mesh};

use crate::atlas_colour;
use crate::colour_samples;
use crate::glb_options::VertexColours;
use crate::layer_make;
use crate::layer_plan::{Layered, primary};
use crate::texture_cache::{self, Decoded};
use crate::texture_loader::LoadedTexture;
use crate::texture_plan::Job;

/// Linear colour of a layered surface with an optional unworn endpoint.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayerSample {
    /// Mean colour at the material's authored blend.
    pub colour: [f32; 3],
    primary: Option<[f32; 3]>,
}

impl LayerSample {
    pub(crate) const fn new(colour: [f32; 3], primary: Option<[f32; 3]>) -> Self {
        Self { colour, primary }
    }

    /// Returns whether vertex red can change the flat colour.
    #[must_use]
    pub const fn uses_vertex_wear(self) -> bool {
        self.primary.is_some()
    }

    /// Returns the flat paint for an indexed range if its vertex shares change the blend.
    ///
    /// Callers keep the material colour for absent streams and unusable ranges.
    #[must_use]
    pub fn for_range(self, mesh: &Mesh, indices: &[u32]) -> Option<[f32; 3]> {
        let primary = self.primary?;
        let red = mean_red(mesh, indices)?;
        if red == 0.0 {
            return None;
        }
        // The mixed endpoint already includes WearBlendBase.
        let mut colour = self.colour;
        for (value, base) in colour.iter_mut().zip(primary) {
            *value = (base - *value).mul_add(red, *value);
        }
        Some(colour)
    }
}

fn mean_red(mesh: &Mesh, indices: &[u32]) -> Option<f32> {
    let colours = mesh.colours.as_ref()?;
    if colours.len() != mesh.positions.len() || !indices.len().is_multiple_of(3) {
        return None;
    }
    let mut total = 0.0;
    let mut sum = 0.0;
    for &[a, b, c] in indices.as_chunks::<3>().0 {
        let [i, j, k] = [a, b, c].map(|index| index as usize);
        let area = atlas_colour::double_area(
            *mesh.positions.get(i)?,
            *mesh.positions.get(j)?,
            *mesh.positions.get(k)?,
        );
        if !area.is_finite() {
            return None;
        }
        // A linear vertex attribute integrates to the mean of the three corner values.
        let red = |v: usize| colours.get(v).map(|[r, ..]| f64::from(*r));
        total += f64::from(area);
        sum = f64::from(area).mul_add(red(i)? + red(j)? + red(k)?, sum);
    }
    if total == 0.0 {
        return None;
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a normalized byte mean fits f32"
    )]
    let mean = (sum / (total * 3.0 * f64::from(u8::MAX))) as f32;
    Some(mean)
}

fn eligible(material: &Material, plan: &Layered) -> bool {
    let [base, wear] = plan.layers.as_slice() else {
        return false;
    };
    primary::vertex_wear(material)
        && base.at == 0
        && wear.at == 1
        && (base.share + wear.share - 1.0).abs() <= f32::EPSILON
        && !plan.cutout()
        && colour_samples::accepts_layers(material, plan)
}

/// Keeps colour sampling policy distinct even when two bakes use the same maps.
pub(crate) fn key(material: &Material, plan: &Layered, mode: VertexColours) -> String {
    let mut key = plan.fingerprint(false);
    if mode == VertexColours::Tints && eligible(material, plan) {
        key.push_str("|vertex-wear");
    }
    key
}

pub(crate) fn primary(material: &Material, job: &Job, decoded: &Decoded) -> Option<[f32; 3]> {
    if !eligible(material, job.layered.as_ref()?)
        || !texture_cache::paths(job).all(|path| {
            !colour_samples::is_colour_atlas(path) && decoded.get(path).is_some_and(Result::is_ok)
        })
    {
        return None;
    }
    // Keep both maps so both endpoints use the same grid, even for solid primary paint.
    let mut endpoint = job.clone();
    let [base, wear] = endpoint.layered.as_mut()?.layers.as_mut_slice() else {
        return None;
    };
    base.share = 1.0;
    wear.share = 0.0;
    let mut failures = Vec::new();
    let baked = layer_make::bake_base(&endpoint, decoded, &mut failures)?.ok()?;
    if !failures.is_empty() {
        return None;
    }
    LoadedTexture::new(baked.image, baked.has_alpha).mean_colour()
}
