// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_model::Material;

use crate::layer_plan::Layered;
use crate::shading::preview;
use crate::texture_cache::{Decoded, SourceStore};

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

    /// Requires two failed source reads, including failures at the texture header.
    pub(crate) fn colour(&self, store: &SourceStore<'_>, decoded: &Decoded) -> Option<[f32; 3]> {
        (store.load_failed(decoded, self.diffuse) && store.load_failed(decoded, self.specular))
            .then_some(self.colour)
    }
}
