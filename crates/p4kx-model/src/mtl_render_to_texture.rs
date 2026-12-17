// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use crate::mtl_texture::DIFFUSE_SLOT;
use crate::{Material, TextureSlot};

const DISPLAY_SLOT: &str = "TexSlot9";
const RENDER_TO_TEXTURE: &str = "$RenderToTexture";

impl Material {
    /// Returns whether the material is a render-to-texture decal: a `MeshDecal` whose diffuse map
    /// (`TexSlot1`) is the engine placeholder `$RenderToTexture`.
    ///
    /// The game fills that map at runtime (registration marks, name plates, serial numbers), so
    /// the Archive holds nothing to draw and the decal would show as a white strip. Screens and
    /// HUD planes name the placeholder in another slot of another shader and are not affected.
    #[must_use]
    pub fn is_render_to_texture_decal(&self) -> bool {
        self.shader.eq_ignore_ascii_case("MeshDecal") && self.uses_render_target(DIFFUSE_SLOT)
    }

    /// Returns whether this plane projects a runtime UI render target.
    #[must_use]
    pub fn is_projected_ui(&self) -> bool {
        self.shader.eq_ignore_ascii_case("UIPlane") && self.uses_render_target(DISPLAY_SLOT)
    }

    /// Returns the authored display background independently of a mapped emission layer.
    #[must_use]
    pub fn display_background(&self) -> Option<[f32; 3]> {
        self.display_inputs().map(|(colour, _)| colour)
    }

    /// Returns the static display motif even if its light is switched off.
    #[must_use]
    pub fn display_emission_map(&self) -> Option<&TextureSlot> {
        self.display_inputs().and_then(|(_, file)| file)
    }

    fn display_inputs(&self) -> Option<([f32; 3], Option<&TextureSlot>)> {
        if !self.shader.eq_ignore_ascii_case("DisplayScreen") || self.has_diffuse_map() {
            return None;
        }
        let background = self.public_colour("BackColour")?;
        let mut slots = self
            .textures
            .iter()
            .filter(|slot| slot.map.eq_ignore_ascii_case(DISPLAY_SLOT));
        let Some(slot) = slots.next() else {
            return Some((background, None));
        };
        let path = slot.file.trim();
        if slots.next().is_some() {
            return None;
        }
        if path.is_empty() || path.eq_ignore_ascii_case(RENDER_TO_TEXTURE) {
            return Some((background, None));
        }
        let static_map = !path.starts_with('$')
            && !self.tinted
            && self.layers.is_empty()
            && self.diffuse.iter().all(|&value| value >= 1.0)
            && self
                .string_gen_mask
                .split('%')
                .any(|flag| flag == "EMISSIVE_MAP");
        static_map.then_some((background, Some(slot)))
    }

    fn uses_render_target(&self, slot: &str) -> bool {
        self.textures.iter().any(|texture| {
            texture.map.eq_ignore_ascii_case(slot)
                && texture.file.eq_ignore_ascii_case(RENDER_TO_TEXTURE)
        })
    }
}
