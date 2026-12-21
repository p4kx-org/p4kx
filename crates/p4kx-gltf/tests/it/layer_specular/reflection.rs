// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_gltf::{PreviewLighting, diffuse_texture_path, preview_base, preview_lighting};
use p4kx_testkit::{TestMtl, TestMtlMaterial};

use super::{DIFFUSE, FLAG, NAME, SPECULAR, cube_materials, parent};
use crate::layer_textures::{base_of, export, status, uniform};
use crate::scene_support::TestResult;
use crate::textures::support::{Stub, material, near};

#[test]
fn untinted_metal_with_black_diffuse_tint_uses_the_reflection_tile() -> TestResult {
    let child = TestMtlMaterial::new("metal")
        .shader("Layer")
        .diffuse([1.0; 3])
        .specular([1.0; 3])
        .texture("TexSlot1", DIFFUSE)
        .texture("TexSlot6", SPECULAR);
    let files = || vec![("layers/primary", TestMtl::single(&child).cryxml())];
    let reflection = [210, 208, 206, 255];
    let loader = Stub::default()
        .sized()
        .with(SPECULAR, &uniform(reflection)?)
        .with(DIFFUSE, &uniform([255; 4])?);
    let hull = TestMtlMaterial::new(NAME)
        .shader("HardSurface")
        .string_gen_mask("%VERTCOLORS%WEAR_LAYER%USE_DETAIL_MAPS%STENCIL_MAP")
        .layer_with(&[
            ("Name", "Primary"),
            ("Path", "layers/primary.mtl"),
            ("TintColor", "0,0,0"),
            ("PaletteTint", "0"),
        ]);
    let resolved = status(std::slice::from_ref(&hull), files());
    let surface = resolved
        .library()
        .and_then(|lib| lib.materials.first())
        .ok_or("metal")?;
    let image = p4kx_gltf::layered_base_texture(surface, &loader, 0).ok_or("reflection")?;
    assert_eq!(image.image.pixels().first_chunk::<4>(), Some(&reflection));
    let (glb, _) = export(&cube_materials(hull), files(), &loader)?;
    assert_eq!(base_of(&glb, NAME)?.pixel(0, 0), Some(reflection));
    Ok(())
}

#[test]
fn a_white_reflectance_scale_is_not_the_colour_of_a_mapped_metal() -> TestResult {
    let path = "Objects/Test/trim_spec_colored.tif";
    let panel = |flags| {
        TestMtlMaterial::new(NAME)
            .shader("HardSurface")
            .string_gen_mask(flags)
            .layer_with(&[
                ("Name", "Primary"),
                ("Path", "layers/primary.mtl"),
                ("TintColor", "0.5,0.5,0.5"),
            ])
    };
    let tint = [0.015_625; 3];
    for (flags, slot, map, specular, expected) in [
        (FLAG, "TexSlot6", path, [1.0; 3], tint),
        (FLAG, "TexSlot6", SPECULAR, [1.0; 3], tint),
        ("", "TexSlot6", path, [1.0; 3], [1.0; 3]),
        (FLAG, "TexSlot6", "trim_colored.tif", [1.0; 3], [1.0; 3]),
        (FLAG, "TexSlot7", path, [1.0; 3], [1.0; 3]),
        (FLAG, "TexSlot6", path, [0.75; 3], [0.75; 3]),
    ] {
        let surface = TestMtlMaterial::new("metal")
            .shader("Layer")
            .diffuse([0.03125; 3])
            .specular(specular)
            .texture("TexSlot1", DIFFUSE)
            .texture(slot, map);
        let resolved = status(
            &[panel(flags)],
            vec![("layers/primary", TestMtl::single(&surface).cryxml())],
        );
        let mat = resolved
            .library()
            .and_then(|lib| lib.materials.first())
            .ok_or("metal surface")?;
        assert!(p4kx_gltf::shading(mat).metal);
        assert_eq!(
            p4kx_gltf::base_colour_factor(mat),
            expected,
            "{flags} {slot} {map}"
        );
        assert_eq!(
            preview_base(mat, false),
            (expected, None),
            "untextured preview of {flags} {slot} {map}"
        );
    }
    Ok(())
}

#[test]
fn shared_reflectance_separates_metal_from_diffuse_paint_in_either_slot_order() -> TestResult {
    let panel = |name, tint| {
        TestMtlMaterial::new(name)
            .shader("HardSurface")
            .string_gen_mask(FLAG)
            .layer_with(&[
                ("Name", "Primary"),
                ("Path", "layers/primary.mtl"),
                ("TintColor", tint),
            ])
    };
    let sheet = TestMtlMaterial::new("sheet")
        .shader("Layer")
        .diffuse([1.0; 3])
        .specular([0.1; 3])
        .texture("TexSlot6", SPECULAR);
    let loader = Stub::default().sized().with(SPECULAR, &uniform([255; 4])?);
    for reverse in [false, true] {
        let mut slots = [
            crate::layer_textures::unused(),
            panel("bare", "0,0,0"),
            panel("paint", "0.5,0.5,0.5"),
        ];
        if reverse {
            slots.swap(1, 2);
        }
        let files = vec![("layers/primary", TestMtl::single(&sheet).cryxml())];
        let (glb, _) = export(&slots, files, &loader)?;
        for (name, metallic) in [("bare", 255), ("paint", 0)] {
            let packed = crate::textures::support::packed_image(&glb, &material(&glb, name)?)?;
            assert_eq!(
                packed.pixel(0, 0),
                Some([255, 255, metallic, 255]),
                "{name}"
            );
        }
    }
    Ok(())
}

#[test]
fn metal_blends_can_share_reflectance_across_different_diffuse_maps() -> TestResult {
    let reflection = [0.28, 0.25, 0.23];
    let panel = TestMtlMaterial::new(NAME)
        .shader("Illum")
        .surface_type("metal_dense")
        .string_gen_mask("%NORMAL_MAP%SPECULAR_MAP%BLENDLAYER%USE_DAMAGE_MAP%VERTCOLORS")
        .diffuse([0.016; 3])
        .specular(reflection)
        .texture("TexSlot1", DIFFUSE)
        .texture("TexSlot4", SPECULAR)
        .texture("TexSlot9", "panel_red_diff.tif");
    let distinct = panel
        .clone()
        .texture("TexSlot10", "paint_spec.tif")
        .texture("TexSlot12", "panel_mix.tif");
    let panel = panel.texture("TexSlot10", SPECULAR);
    let mixed = panel.clone().texture("TexSlot12", "panel_mix.tif");
    for (source, shared) in [
        (mixed.clone(), true),
        (panel, false),
        (distinct.clone(), false),
        (distinct.texture("TexSlot10", SPECULAR), false),
        (mixed.clone().texture("TexSlot10", "paint_spec.tif"), false),
        (mixed.clone().texture("TexSlot10", SPECULAR), false),
        (mixed.clone().texture("TexSlot1", DIFFUSE), false),
        (mixed.clone().texture("TexSlot4", SPECULAR), false),
        (mixed.clone().texture("TexSlot9", DIFFUSE), false),
        (mixed.clone().texture("TexSlot12", "panel_mix.tif"), false),
        (mixed.clone().surface_type("cloth"), false),
        (mixed.clone().diffuse([0.21; 3]), false),
        (mixed.specular([0.04, 0.03, 0.02]), false),
    ] {
        let resolved = status(&[source], Vec::new());
        let material = resolved
            .library()
            .and_then(|lib| lib.materials.first())
            .ok_or("panel")?;
        let (factor, path) = preview_base(material, true);
        assert_eq!(
            path.as_deref(),
            Some(if shared { SPECULAR } else { DIFFUSE }),
            "blend map for {material:?}"
        );
        if shared {
            assert_eq!(
                factor, reflection,
                "the specular map uses its authored multiplier"
            );
        }
        assert_eq!(
            diffuse_texture_path(material).as_deref(),
            Some(DIFFUSE),
            "export base"
        );
    }
    Ok(())
}

#[test]
fn a_dark_layer_tint_keeps_the_dielectric_coating_without_a_palette() -> TestResult {
    let paint = TestMtlMaterial::new("paint")
        .shader("Layer")
        .diffuse([1.0; 3])
        .specular([0.011; 3])
        .texture("TexSlot1", DIFFUSE);
    let dark = "0.016,0.016,0.016";
    for (child, tint, expected) in [
        (paint.clone(), dark, PreviewLighting::Coated(0.011)),
        (paint.clone(), "1,1,1", PreviewLighting::Diffuse),
        (
            paint.clone().specular([0.0; 3]),
            dark,
            PreviewLighting::Diffuse,
        ),
        (
            paint.specular([0.04, 0.02, 0.01]),
            dark,
            PreviewLighting::Diffuse,
        ),
    ] {
        let hull = TestMtlMaterial::new(NAME)
            .shader("HardSurface")
            .string_gen_mask("%VERTCOLORS%USE_DAMAGE_MAP")
            .layer_with(&[
                ("Name", "Primary"),
                ("Path", "layers/primary.mtl"),
                ("TintColor", tint),
                ("PaletteTint", "0"),
            ]);
        let resolved = status(
            &[hull],
            vec![("layers/primary", TestMtl::single(&child).cryxml())],
        );
        let material = resolved
            .library()
            .and_then(|lib| lib.materials.first())
            .ok_or("paint")?;
        assert_eq!(preview_lighting(material), expected, "paint {material:?}");
        assert_eq!(
            preview_base(material, false).0,
            p4kx_gltf::base_colour_factor(material),
            "paint tint"
        );
    }
    Ok(())
}

#[test]
fn a_coated_tint_can_modulate_a_diffuse_map_on_the_parent() -> TestResult {
    let paint = TestMtlMaterial::new("paint")
        .shader("Layer")
        .diffuse([1.0; 3])
        .specular([0.038; 3]);
    let hull = TestMtlMaterial::new(NAME)
        .shader("HardSurface")
        .string_gen_mask("%MACRO_AO_MAP%VERTCOLORS")
        .layer_with(&[
            ("Name", "Primary"),
            ("Path", "layers/primary.mtl"),
            ("TintColor", "0.017,0.017,0.017"),
        ]);
    let resolved = status(
        &[hull.clone().texture("TexSlot1", DIFFUSE), hull],
        vec![("layers/primary", TestMtl::single(&paint).cryxml())],
    );
    let [mapped, plain] = resolved.library().ok_or("paint")?.materials.as_slice() else {
        return Err("expected two tints".into());
    };
    assert_eq!(
        preview_lighting(mapped),
        PreviewLighting::Coated(0.038),
        "parent paint"
    );
    assert_eq!(
        preview_lighting(plain),
        PreviewLighting::Diffuse,
        "solid tint"
    );
    Ok(())
}

#[test]
fn white_layer_multipliers_do_not_turn_a_tinted_panel_into_a_mirror() -> TestResult {
    let panel = TestMtlMaterial::new(NAME)
        .shader("HardSurface")
        .layer_with(&[
            ("Name", "Primary"),
            ("Path", "layers/primary.mtl"),
            ("TintColor", "0.04,0.04,0.04"),
        ]);
    let layer = TestMtlMaterial::new("panel")
        .shader("Layer")
        .diffuse([1.0; 3])
        .specular([1.0; 3])
        .texture("TexSlot1", DIFFUSE)
        .texture("TexSlot6", SPECULAR);
    let files = vec![("layers/primary", TestMtl::single(&layer).cryxml())];
    let loader = Stub::default().with(DIFFUSE, &uniform([255; 4])?);
    let (glb, _) = export(&cube_materials(panel), files, &loader)?;
    let base = base_of(&glb, NAME)?;
    assert!(near(base.pixel(0, 0), [56, 56, 56, 255]), "sRGB paint");
    let paint = material(&glb, NAME)?.pbr_metallic_roughness();
    assert!(
        paint.metallic_factor() < f32::EPSILON,
        "no sampled metalness"
    );
    Ok(())
}

#[test]
fn a_specular_colour_tile_requires_an_enabled_bare_metal_layer() -> TestResult {
    let child = TestMtlMaterial::new("sheet")
        .shader("Layer")
        .diffuse([0.0; 3])
        .specular([1.0; 3])
        .texture("TexSlot6", DIFFUSE);
    let pixel = [60, 56, 52, 255];
    let loader = Stub::default().sized().with(DIFFUSE, &uniform(pixel)?);
    let files = || vec![("layers/primary", TestMtl::single(&child).cryxml())];
    let make = |flags| {
        export(
            &cube_materials(parent("HardSurface", flags)),
            files(),
            &loader,
        )
    };
    let (active, _) = make(FLAG)?;
    assert!(
        near(base_of(&active, NAME)?.pixel(0, 0), pixel),
        "explicit reflection tile"
    );
    let (inactive, _) = make("")?;
    assert!(
        material(&inactive, NAME)?
            .pbr_metallic_roughness()
            .base_color_texture()
            .is_none(),
        "the diffuse suffix alone does not identify a reflection tile"
    );
    Ok(())
}

#[test]
fn an_illum_metal_without_diffuse_uses_the_declared_specular_map() -> TestResult {
    let trim = TestMtlMaterial::new(NAME)
        .shader("Illum")
        .diffuse([0.0; 3])
        .specular([1.0; 3])
        .texture("TexSlot4", SPECULAR);
    let pixel = [73, 72, 71, 255];
    let loader = Stub::default().sized().with(SPECULAR, &uniform(pixel)?);
    let active = trim.clone().string_gen_mask("%NORMAL_MAP%SPECULAR_MAP");
    for surface in [active.clone(), active.clone().diffuse([0.017; 3])] {
        let (glb, _) = export(&cube_materials(surface), Vec::new(), &loader)?;
        assert!(
            near(base_of(&glb, NAME)?.pixel(0, 0), pixel),
            "explicit specular map on dark metal"
        );
    }
    let bright = active.clone().surface_type("metal_dense").diffuse([0.3; 3]);
    for surface in [trim, bright, active.specular([0.04; 3])] {
        let (glb, _) = export(&cube_materials(surface), Vec::new(), &loader)?;
        assert!(
            material(&glb, NAME)?
                .pbr_metallic_roughness()
                .base_color_texture()
                .is_none(),
            "requires a dark metal and a specular flag"
        );
    }
    Ok(())
}

#[test]
fn a_bare_surface_without_diffuse_uses_its_reflection_image_in_glb() -> TestResult {
    let hull = parent("HardSurface", "");
    let metal = TestMtlMaterial::new("sheet")
        .shader("Layer")
        .diffuse([0.0; 3])
        .specular([1.0; 3])
        .texture("TexSlot6", SPECULAR);
    let files = vec![("layers/primary", TestMtl::single(&metal).cryxml())];
    let pixel = [47, 53, 61, 255];
    let loader = Stub::default().sized().with(SPECULAR, &uniform(pixel)?);
    let (glb, _) = export(&cube_materials(hull), files, &loader)?;
    let base = base_of(&glb, NAME)?;
    assert!(near(base.pixel(0, 0), pixel), "metal reflectance");
    Ok(())
}

#[test]
fn bare_metal_with_zero_diffuse_reflects_even_dark_texels_in_the_preview() -> TestResult {
    let hull = parent("HardSurface", FLAG);
    let child = TestMtlMaterial::new("metal")
        .shader("Layer")
        .diffuse([0.0; 3])
        .specular([1.0; 3])
        .texture("TexSlot1", DIFFUSE)
        .texture("TexSlot6", SPECULAR);
    let files = || vec![("layers/primary", TestMtl::single(&child).cryxml())];
    let resolved = status(std::slice::from_ref(&hull), files());
    let material = resolved
        .library()
        .and_then(|lib| lib.materials.first())
        .ok_or("metal")?;
    let dark = [55, 53, 50, 255];
    let loader = Stub::default()
        .sized()
        .with(SPECULAR, &uniform(dark)?)
        .with(DIFFUSE, &uniform([255; 4])?);
    let image = p4kx_gltf::layered_base_texture(material, &loader, 0).ok_or("reflection")?;
    assert_eq!(
        image.image.pixels().first_chunk::<4>(),
        Some(&dark),
        "reflectance"
    );
    assert!(
        !loader.calls().iter().any(|(path, _)| path == DIFFUSE),
        "zero diffuse"
    );
    let (glb, _) = export(&cube_materials(hull), files(), &loader)?;
    let base = base_of(&glb, NAME)?;
    assert_eq!(
        base.pixel(0, 0),
        Some([0, 0, 0, 255]),
        "GLB retains its diffuse lobe"
    );
    Ok(())
}
