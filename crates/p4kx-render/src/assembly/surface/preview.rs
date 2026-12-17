// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::MissingSlotPreview;
use p4kx_extraction::model::MaterialLibrary;
use p4kx_settings::ModelMaterials;

use super::{ResolvedSurface, Surface, SurfacePass};

pub(super) fn resolve(
    preview: MissingSlotPreview,
    library: &MaterialLibrary,
    mode: ModelMaterials,
    has_uvs: bool,
) -> Option<ResolvedSurface> {
    let surface = match preview {
        MissingSlotPreview::Projection => None,
        MissingSlotPreview::Colour([r, g, b]) => {
            let mut surface = Surface {
                colour: [r, g, b, 1.0],
                pass: SurfacePass::Opaque,
                library_slot: None,
                texture: None,
                decal: None,
                layered: None,
            };
            if mode == ModelMaterials::Textures
                && has_uvs
                && let Some((material, key)) = preview.shared_base_layer(library)
            {
                surface.set_layer_image(material, mode, &key);
            }
            Some(surface)
        }
        _ => return None,
    };
    Some(ResolvedSurface {
        surface,
        suppression: None,
    })
}
