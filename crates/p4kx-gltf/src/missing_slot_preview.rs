// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Static appearance for verified geometry whose library has no matching slot.

use p4kx_model::{Lod, Material, MaterialLibrary, Mesh};

use crate::texture_plan::{BaseColour, SlotImages};

use crate::{TextureLoader, indexed_surface, materials};

mod camera;

#[cfg(test)]
mod tests;

const LIFT_LIBRARY: &str =
    "objects/spaceships/ships/aegs/hammerhead_gs/exterior/aegs_hammerhead_exterior";
const GEAR_LIBRARY: &str = "objects/spaceships/ships/xnaa/santokyai/xnaa_santokyai_a";
const LIFT_SCREEN: u16 = 39;
const GEAR_RING: u16 = 96;
const PANEL_FINISHES: [u16; 4] = [70, 71, 80, 81];

// Indexed corners in glTF axes, each encoded as five little-endian floats (XYZ, UV).
const LIFT_PROJECTIONS: [[u8; 32]; 2] = [
    [
        0xf1, 0x6c, 0x92, 0xa3, 0x3d, 0xa1, 0xa7, 0x11, 0x13, 0x96, 0x01, 0x48, 0x54, 0xe8, 0x77,
        0x69, 0x0e, 0xcc, 0x80, 0x7f, 0x4b, 0x14, 0x68, 0x8d, 0x5e, 0x57, 0x50, 0x25, 0x7f, 0x0a,
        0x87, 0x2c,
    ],
    [
        0xbb, 0x19, 0x13, 0x1a, 0x92, 0x10, 0xc8, 0x8a, 0xd4, 0xb4, 0xc2, 0xc9, 0xa5, 0x5e, 0x05,
        0x10, 0xc5, 0x31, 0x18, 0x25, 0xc1, 0xf2, 0xcd, 0x97, 0xa9, 0x39, 0x88, 0x2c, 0x24, 0x3d,
        0x0f, 0x80,
    ],
];
const LANDING_RINGS: [[u8; 32]; 4] = [
    [
        0xf5, 0xea, 0x20, 0xce, 0x79, 0x70, 0x24, 0xee, 0xa2, 0x33, 0x35, 0xfa, 0xc3, 0xdc, 0xb3,
        0x8a, 0x9c, 0xec, 0x47, 0xa2, 0x19, 0xea, 0x82, 0x0c, 0xee, 0x14, 0xab, 0xc2, 0xe9, 0x07,
        0xb2, 0x85,
    ],
    [
        0xea, 0xa0, 0x46, 0xe0, 0xde, 0x1e, 0x1c, 0x28, 0xe5, 0x07, 0x6f, 0x93, 0x65, 0xa7, 0xa3,
        0x10, 0x12, 0x12, 0x33, 0x95, 0x03, 0x94, 0x2d, 0x1b, 0x3d, 0x75, 0x25, 0xce, 0x73, 0xc3,
        0x21, 0x21,
    ],
    [
        0x6a, 0x34, 0x91, 0xc1, 0x3b, 0xfc, 0xa3, 0x8f, 0x1a, 0xdd, 0xb8, 0x57, 0x45, 0x69, 0x5e,
        0x88, 0xdd, 0xad, 0x17, 0xc8, 0x87, 0x4b, 0x97, 0x1a, 0x6c, 0x59, 0xe4, 0xe0, 0xdf, 0xe7,
        0xdd, 0xf8,
    ],
    [
        0x35, 0xcd, 0xc8, 0xc5, 0x32, 0x43, 0xee, 0x2a, 0xe0, 0xc7, 0x30, 0xda, 0x4c, 0xce, 0xc9,
        0x6e, 0x04, 0xfd, 0x35, 0xc3, 0xea, 0x53, 0x45, 0xd7, 0x0c, 0x5f, 0x38, 0x3f, 0xc6, 0x14,
        0x9d, 0xb6,
    ],
];

/// Display-only interpretation of the sole unresolved range in a model detail level.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum MissingSlotPreview {
    /// A runtime projection with no static image.
    Projection,
    /// Linear base colour shared by the matching finishes.
    Colour([f32; 3]),
}

#[derive(Clone, Copy)]
pub(crate) enum PreviewImages<'a> {
    Pixels(&'a dyn TextureLoader, u32),
    Directory(&'a dyn TextureLoader),
}

impl MissingSlotPreview {
    /// Returns a preview only when the entire fallback is one verified surface.
    #[must_use]
    pub fn for_lod(
        library: &MaterialLibrary,
        lod: &Lod,
        maps: Option<(&dyn TextureLoader, u32)>,
    ) -> Option<Self> {
        Self::resolve(
            library,
            lod,
            maps.map(|(loader, mip)| PreviewImages::Pixels(loader, mip)),
        )
    }

    pub(crate) fn panel_finishes(
        self,
        library: &MaterialLibrary,
    ) -> Option<[u16; PANEL_FINISHES.len()]> {
        let Self::Colour(colour) = self else {
            return None;
        };
        let path = p4kx_model::material_library_path(&library.path)?;
        (path.eq_ignore_ascii_case(GEAR_LIBRARY)
            && !library.single
            && library.material(GEAR_RING).is_none()
            && shared_colour(library)?.map(f32::to_bits) == colour.map(f32::to_bits))
        .then_some(PANEL_FINISHES)
    }

    /// Returns a representative for the shared base image and its viewer cache key.
    #[must_use]
    pub fn shared_base_layer(self, library: &MaterialLibrary) -> Option<(&Material, String)> {
        let [first, rest @ ..] = self.panel_finishes(library)?;
        let material = library.material(first)?;
        let key = crate::layered_base_key(material)?;
        for id in rest {
            if crate::layered_base_key(library.material(id)?)? != key {
                return None;
            }
        }
        Some((material, key))
    }

    pub(crate) fn images(
        self,
        library: &MaterialLibrary,
        lookup: impl Fn(u16) -> SlotImages,
    ) -> Option<SlotImages> {
        shared_maps(&self.panel_finishes(library)?.map(lookup))
    }

    pub(crate) fn resolve(
        library: &MaterialLibrary,
        lod: &Lod,
        maps: Option<PreviewImages<'_>>,
    ) -> Option<Self> {
        if library.single {
            return None;
        }
        let (mesh, indices, id) = unresolved(library, lod)?;
        let path = p4kx_model::material_library_path(&library.path)?;
        match id {
            camera::SENSOR if path.eq_ignore_ascii_case(camera::LIBRARY) => {
                camera::colour(library, mesh, indices, maps?).map(Self::Colour)
            }
            LIFT_SCREEN if path.eq_ignore_ascii_case(LIFT_LIBRARY) => {
                let key = indexed_surface::fingerprint(mesh, indices)?;
                LIFT_PROJECTIONS.contains(&key).then_some(Self::Projection)
            }
            GEAR_RING if path.eq_ignore_ascii_case(GEAR_LIBRARY) => {
                let key = indexed_surface::fingerprint(mesh, indices)?;
                if !LANDING_RINGS.contains(&key) {
                    return None;
                }
                shared_colour(library).map(Self::Colour)
            }
            _ => None,
        }
    }
}

// Image indices identify the complete bake, including its inputs and UV transforms.
fn shared_maps(group: &[SlotImages; PANEL_FINISHES.len()]) -> Option<SlotImages> {
    let [first, rest @ ..] = group;
    let base = first.base?;
    if base.colour != BaseColour::Layered
        || base.minimum_alpha.is_some_and(|alpha| alpha < u8::MAX)
        || rest.iter().any(|slot| slot.base != Some(base))
    {
        return None;
    }
    let normal = first
        .normal
        .filter(|&image| rest.iter().all(|slot| slot.normal == Some(image)));
    Some(SlotImages {
        base: Some(base),
        normal,
        ..SlotImages::default()
    })
}

fn unresolved<'a>(library: &MaterialLibrary, lod: &'a Lod) -> Option<(&'a Mesh, &'a [u32], u16)> {
    let mut found = None;
    for mesh in &lod.meshes {
        for range in &mesh.submeshes {
            let Some(indices) = mesh.submesh_indices(range) else {
                continue;
            };
            let id = range.material_id;
            if library.is_empty_slot(id) {
                return None;
            }
            if library.material(id).is_none() {
                if found.is_some() {
                    return None;
                }
                found = Some((mesh, indices, id));
            }
        }
    }
    found
}

fn shared_colour(library: &MaterialLibrary) -> Option<[f32; 3]> {
    let mut colour: Option<[f32; 3]> = None;
    for id in PANEL_FINISHES {
        let material = library.material(id)?;
        if library.is_empty_slot(id)
            || material.hidden()
            || !material.shader.eq_ignore_ascii_case("HardSurface")
            || material.opacity.to_bits() != 1.0_f32.to_bits()
            || material.alpha_test != 0.0
            || material.palette.is_some()
            || material.layers.is_empty()
        {
            return None;
        }
        let value = materials::base_colour_factor(material);
        if !value.iter().all(|v| v.is_finite())
            || colour.is_some_and(|c| c.map(f32::to_bits) != value.map(f32::to_bits))
        {
            return None;
        }
        colour = Some(value);
    }
    colour
}
