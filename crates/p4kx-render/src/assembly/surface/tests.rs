// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::model::{Material, MaterialLibrary, MaterialStatus};
use p4kx_settings::ModelMaterials;
use p4kx_testkit::{TestMtl, TestMtlMaterial};

use super::{MaterialSuppressionReason, Piece, Surface, SurfacePass};
use crate::assembly::AssemblyPieceSource;

fn resolve(part: &Piece<'_>, id: u16, mode: ModelMaterials) -> super::ResolvedSurface {
    super::resolve(part, super::surface_key(part, id), mode, None)
}

fn surface_of(material: &Material, mode: ModelMaterials) -> Option<Surface> {
    super::surface_of(material, mode, true)
}

fn plain(diffuse: [f32; 3], specular: [f32; 3], surface: &str) -> Material {
    let mut material = Material::engine_default();
    material.diffuse = diffuse;
    material.specular = specular;
    material.surface_type = surface.to_owned();
    material
}

#[test]
fn a_metal_with_a_dark_diffuse_and_a_bright_specular_is_drawn_in_its_specular_colour() {
    let metal = plain([0.02; 3], [0.8, 0.7, 0.6], "metal_dense");

    let surface = surface_of(&metal, ModelMaterials::Colours);

    assert_eq!(
        surface.map(|surface| surface.colour),
        Some([0.8, 0.7, 0.6, 1.0]),
        "the colour the GLB writer takes"
    );
}

#[test]
fn only_a_shared_illum_blend_with_reflective_metal_uses_the_specular_pair() {
    let metal = [0.093, 0.070, 0.065];
    let blend = |second: &str, tint: [f32; 3]| {
        TestMtlMaterial::new("plate")
            .shader("Illum")
            .string_gen_mask("%BLENDLAYER%SPECULAR_MAP")
            .diffuse(tint)
            .specular(metal)
            .texture("TexSlot1", "plate_diff.tif")
            .texture("TexSlot4", "plate_spec.tif")
            .texture("TexSlot9", "plate_diff.tif")
            .texture("TexSlot10", second)
    };
    let library = materials(&TestMtl::multi(&[
        blend("plate_spec.tif", [0.01; 3]),
        blend("other_spec.tif", [0.01; 3]),
        blend("plate_spec.tif", [0.02, 0.01, 0.01]),
    ]));
    for mode in [ModelMaterials::Colours, ModelMaterials::Textures] {
        let surface = |id| resolve(&piece(&library), id, mode).surface.expect("plate");
        let plate = surface(0);
        assert_eq!(plate.texture.as_deref(), Some("plate_spec.dds"));
        assert_eq!(plate.colour[..3], metal);
        for id in [1, 2] {
            assert_eq!(surface(id).texture.as_deref(), Some("plate_diff.dds"));
        }
    }
    let piece = piece(&library);
    let mut key = super::surface_key(&piece, 0);
    key.has_primary_uvs = false;
    let sample = super::resolve(&piece, key, ModelMaterials::Colours, None)
        .surface
        .expect("unmapped colour sample");
    assert_eq!(sample.texture.as_deref(), Some("plate_spec.dds"));
    let plate = super::resolve(&piece, key, ModelMaterials::Textures, None)
        .surface
        .expect("unmapped plate");
    assert_eq!(plate.texture, None);
    assert_eq!(plate.colour, [0.01, 0.01, 0.01, 1.0], "plain diffuse");
}

#[test]
fn bare_illum_metal_uses_its_base_colour_map_in_both_previews() {
    let metal = TestMtlMaterial::new("metal")
        .shader("Illum")
        .string_gen_mask("%SPECULAR_MAP")
        .diffuse([0.0; 3])
        .specular([1.0; 3])
        .texture("TexSlot4", "plate_spec.tif");
    let blend = metal
        .clone()
        .string_gen_mask("%SPECULAR_MAP%BLENDLAYER%VERTCOLORS")
        .texture("TexSlot9", "overlay_diff.tif")
        .texture("TexSlot10", "overlay_spec.tif")
        .texture("TexSlot12", "overlay_blend.tif");
    let library = materials(&TestMtl::multi(&[
        metal.clone(),
        metal.clone().texture("TexSlot1", "plate_diff.tif"),
        metal.clone().string_gen_mask("%NO_SPECULAR_MAP"),
        blend.clone(),
        blend.texture("TexSlot1", "plate_diff.tif"),
        metal.clone().diffuse([0.016_807; 3]),
        metal.diffuse([0.5; 3]),
    ]));
    for mode in [ModelMaterials::Colours, ModelMaterials::Textures] {
        let map = |id| {
            resolve(&piece(&library), id, mode)
                .surface
                .expect("surface")
                .texture
        };
        assert_eq!(map(0).as_deref(), Some("plate_spec.dds"));
        assert_eq!(map(1).as_deref(), Some("plate_diff.dds"));
        assert_eq!(map(2), None);
        assert_eq!(map(3).as_deref(), Some("plate_spec.dds"));
        assert_eq!(map(4).as_deref(), Some("plate_diff.dds"));
        assert_eq!(map(5).as_deref(), Some("plate_spec.dds"));
        assert_eq!(map(6), None);
    }
}

#[test]
fn a_masked_normal_overlay_requires_a_confirmed_neutral_map() {
    let mask = TestMtlMaterial::new("relief")
        .shader("Illum")
        .string_gen_mask("%NORMAL_MAP%DECAL%DECAL_OPACITY_MAP")
        .diffuse([1.0; 3])
        .alpha_test(0.02)
        .texture("TexSlot1", "relief_diff.tif")
        .texture("TexSlot2", "relief_ddna.tif");
    let library = materials(&TestMtl::multi(&[
        mask.clone().public_param("DecalDiffuseOpacity", "0.8"),
        mask.public_param("DecalDiffuseOpacity", "1.0"),
    ]));
    for (index, overlay) in library
        .library()
        .expect("library")
        .materials
        .iter()
        .enumerate()
    {
        let mut overlay = overlay.clone();
        for grey in [None, Some(false), Some(true)] {
            overlay.diffuse_map_is_grey = grey;
            assert_eq!(
                overlay.is_illum_relief_decal(),
                index == 0 && grey == Some(true)
            );
        }
    }
}

#[test]
fn decal_rectangles_require_a_texture_and_use_the_authored_cutoff() {
    let overlay = TestMtlMaterial::new("branding")
        .shader("Illum")
        .alpha_test(0.22)
        .string_gen_mask("%DECAL%DECAL_OPACITY_MAP")
        .texture("TexSlot1", "branding_diff.tif");
    let file = materials(&TestMtl::multi(&[
        overlay.clone(),
        overlay
            .clone()
            .string_gen_mask("%DECAL%DISPLACEMENT_MAPPING"),
        overlay
            .clone()
            .diffuse([0.0; 3])
            .specular([1.0; 3])
            .string_gen_mask("%NORMAL_MAP%DECAL%PARALLAX_OCCLUSION_MAPPING")
            .texture("TexSlot8", "branding_displ.tif"),
        overlay.string_gen_mask("%DECAL_OPACITY_MAP"),
    ]));
    let part = piece(&file);
    for id in 0..3 {
        assert!(
            resolve(&part, id, ModelMaterials::Colours)
                .surface
                .is_none()
        );
        let cutout = resolve(&part, id, ModelMaterials::Textures)
            .surface
            .expect("logo");
        assert_eq!(cutout.pass, SurfacePass::Cutout);
        assert_eq!(cutout.colour[3], 0.22);
    }
    assert_eq!(
        resolve(&part, 3, ModelMaterials::Colours)
            .surface
            .expect("body")
            .pass,
        SurfacePass::Opaque
    );
}

#[test]
fn empty_livery_slots_do_not_cover_the_underlying_paint() {
    let placeholder = |name| {
        TestMtlMaterial::new(name)
            .shader("Illum")
            .diffuse([1.0; 3])
            .specular([0.0; 3])
            .emissive([0.0; 3])
    };
    let flags = "%DECAL%DECAL_OPACITY_MAP";
    let library = materials(&TestMtl::multi(&[
        placeholder("custom").string_gen_mask(flags),
        placeholder("decal_shell"),
        placeholder("blank")
            .specular([1.0; 3])
            .string_gen_mask("%USE_DAMAGE_MAP%VERTCOLORS%DECAL"),
        placeholder("custom")
            .string_gen_mask(flags)
            .texture("TexSlot1", "logo_diff.tif"),
        placeholder("paint"),
        placeholder("decal")
            .string_gen_mask(flags)
            .diffuse([0.3; 3]),
    ]));
    for mode in [ModelMaterials::Colours, ModelMaterials::Textures] {
        for id in 0..6 {
            let surface = resolve(&piece(&library), id, mode);
            assert_eq!(surface.surface.is_some(), id >= 3, "{id} {mode:?}");
        }
    }
}

#[test]
fn unused_ship_slots_leave_the_hull_visible_in_both_modes() {
    let slot = |name| {
        TestMtlMaterial::new(name)
            .flags(0x0300_0080)
            .shader("Illum")
            .diffuse([1.0; 3])
            .specular([0.0; 3])
            .emissive([0.0; 3])
            .public_param("AlphaGlowCutoff", "0")
    };
    let library = materials(&TestMtl::multi(&[
        slot("free_slot04"),
        slot("free_slot04").texture("TexSlot1", "marking_diff.tif"),
        slot("free_slot04").glow(1.0),
        slot("free_slot04").diffuse([0.5; 3]),
        slot("free_slot04").surface_type("metal"),
        slot("white_paint"),
    ]));
    for mode in [ModelMaterials::Colours, ModelMaterials::Textures] {
        for id in 0..6 {
            let surface = resolve(&piece(&library), id, mode);
            assert_eq!(surface.surface.is_some(), id != 0, "slot {id} in {mode:?}");
        }
    }
}

#[test]
fn a_painted_surface_keeps_its_diffuse_colour() {
    let paint = plain([0.3, 0.4, 0.5], [0.04; 3], "");

    let surface = surface_of(&paint, ModelMaterials::Colours);

    assert_eq!(
        surface.map(|surface| surface.colour),
        Some([0.3, 0.4, 0.5, 1.0]),
        "diffuse"
    );
}

#[test]
fn only_transparent_effects_below_their_alpha_cutoff_are_clipped() {
    let file = TestMtl::multi(&[
        TestMtlMaterial::new("effect")
            .shader("VFX_Transparent")
            .opacity(0.02)
            .alpha_test(1.0),
        TestMtlMaterial::new("cutout")
            .shader("Illum")
            .opacity(0.02)
            .alpha_test(1.0),
        TestMtlMaterial::new("visible")
            .shader("vfx_transparent")
            .opacity(0.5)
            .alpha_test(0.5),
    ]);
    let materials = materials(&file);
    let piece = piece(&materials);
    for mode in [ModelMaterials::Colours, ModelMaterials::Textures] {
        let clipped = resolve(&piece, 0, mode);
        assert!(
            clipped.surface.is_none(),
            "effect blocks the hull in {mode:?}"
        );
        let suppression = clipped.suppression.expect("the suppressed range");
        assert_eq!(suppression.reason, MaterialSuppressionReason::Hidden);
        assert_eq!(suppression.slot, 0);

        let cutout = resolve(&piece, 1, mode).surface.expect("cutout");
        assert_eq!(cutout.pass, SurfacePass::Opaque);
        let visible = resolve(&piece, 2, mode).surface.expect("effect");
        assert_eq!(visible.pass, SurfacePass::Translucent);
    }
}

#[test]
fn particle_meshes_are_hidden_without_suppressing_black_hull_paint() {
    let file = TestMtl::single(&TestMtlMaterial::new("").shader("Illum").diffuse([0.0; 3]));
    let hull = materials(&file);
    let particle = MaterialStatus::Loaded(
        MaterialLibrary::parse(
            "objects/vfx/mesheffects/particle_transparent_meshes/fx_transparent_material.mtl",
            &file.cryxml(),
        )
        .expect("particle library"),
    );
    for mode in [ModelMaterials::Colours, ModelMaterials::Textures] {
        assert!(resolve(&piece(&hull), 0, mode).surface.is_some());
        assert!(resolve(&piece(&particle), 0, mode).surface.is_none());
    }
}

fn materials(file: &TestMtl) -> MaterialStatus {
    MaterialStatus::Loaded(
        MaterialLibrary::parse("test", &file.cryxml()).expect("material library"),
    )
}

fn piece(materials: &MaterialStatus) -> Piece<'_> {
    Piece {
        source: AssemblyPieceSource::Part(0),
        name: String::new(),
        path: "".into(),
        parent: None,
        model: None,
        gear_pose: None,
        world: crate::scene::IDENTITY,
        materials,
        palette: None,
        interior_anchor: None,
    }
}

#[test]
fn static_preview_omits_projected_ui_and_white_relief_masks_only() {
    let screen = |shader: &str, path: &str| {
        TestMtlMaterial::new("screen")
            .shader(shader)
            .texture("TexSlot9", path)
    };
    let mask = |flags: &str, color: f32| {
        TestMtlMaterial::new("inset")
            .shader("Illum")
            .diffuse([color; 3])
            .string_gen_mask(flags)
            .texture("TexSlot1", "lines_diff.tif")
            .texture("TexSlot8", "lines_displ.tif")
    };
    let flags = "%DECAL%PARALLAX_OCCLUSION_MAPPING";
    let materials = materials(&TestMtl::multi(&[
        screen("UIPlane", "$RenderToTexture"),
        mask(flags, 1.0),
        screen("DisplayScreen", "$RenderToTexture"),
        screen("UIPlane", "static.tif"),
        mask(flags, 0.3),
        mask("%PARALLAX_OCCLUSION_MAPPING", 1.0),
        mask("%DECAL_OPACITY_MAP%PARALLAX_OCCLUSION_MAPPING", 1.0),
        mask("%DECAL%DISPLACEMENT_MAPPING", 1.0),
    ]));
    let piece = piece(&materials);
    for mode in [ModelMaterials::Colours, ModelMaterials::Textures] {
        for (slot, reason) in [
            (0, MaterialSuppressionReason::Hidden),
            (1, MaterialSuppressionReason::Decal),
            (7, MaterialSuppressionReason::Decal),
        ] {
            let omitted = resolve(&piece, slot, mode);
            assert!(omitted.surface.is_none(), "{slot} {mode:?}");
            assert_eq!(omitted.suppression.expect("reason").reason, reason);
        }
        for slot in 2..=6 {
            assert!(
                resolve(&piece, slot, mode).surface.is_some(),
                "{slot} {mode:?}"
            );
        }
    }
}

#[test]
fn glass_is_translucent_and_a_decal_is_not_drawn() {
    let mut glass = plain([0.1; 3], [0.04; 3], "");
    glass.shader = "GlassPBR".to_owned();
    let mut decal = plain([0.1; 3], [0.04; 3], "");
    decal.shader = "MeshDecal".to_owned();

    assert!(
        surface_of(&glass, ModelMaterials::Colours)
            .is_some_and(|s| s.pass == SurfacePass::Translucent),
        "glass blends"
    );
    assert!(
        surface_of(&decal, ModelMaterials::Colours).is_none(),
        "decals are left out"
    );
}

mod airlock;
mod camera;
mod film;
mod hornet;
mod layers;
mod projection;
mod sabre;
