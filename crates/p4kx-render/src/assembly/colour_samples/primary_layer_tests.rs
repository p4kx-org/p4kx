// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_settings::ModelMaterials;
use p4kx_testkit::{ArchiveBuilder, TestEntry, TestModel, TestMtl, TestMtlMaterial};

use super::{Coverage, TRIM, TestResult};
use crate::assembly::{SurfacePass, VIEW_TEXTURE_MIP};

fn panel(name: &str, cutoff: f32) -> TestMtlMaterial {
    TestMtlMaterial::new(name)
        .shader("HardSurface")
        .alpha_test(cutoff)
        .layer_with(&[("Name", "Primary"), ("Path", "layers/paint.mtl")])
}

fn trim_layer() -> TestMtl {
    TestMtl::single(
        &TestMtlMaterial::new("trim")
            .shader("Layer")
            .diffuse([1.0; 3])
            .specular([0.04; 3])
            .texture("TexSlot1", TRIM),
    )
}

fn trim_ship(cutoff: f32, second: TestMtlMaterial) -> ArchiveBuilder {
    let library = TestMtl::multi(&[
        TestMtlMaterial::new("unused"),
        panel("panel", cutoff),
        second,
    ]);
    super::with_layer(&library, &trim_layer())
}

#[test]
fn missing_colour_and_reflection_keep_a_dark_metal_tint() -> TestResult {
    let panel = TestMtlMaterial::new("panel")
        .shader("HardSurface")
        .string_gen_mask("%USE_SPECULAR_MAPS")
        .layer_with(&[
            ("Name", "Primary"),
            ("Path", "layers/paint.mtl"),
            ("TintColor", "0.5,0.5,0.5"),
        ]);
    let library = TestMtl::multi(&[
        TestMtlMaterial::new("unused"),
        panel,
        TestMtlMaterial::new("other"),
    ]);
    let layer = TestMtl::single(
        &TestMtlMaterial::new("paint")
            .shader("Layer")
            .diffuse([0.03125; 3])
            .specular([1.0; 3])
            .texture("TexSlot1", "objects/test/missing_diff.tif")
            .texture("TexSlot6", "objects/test/missing_spec.tif"),
    );
    let archive = super::with_layer(&library, &layer);
    for mode in [ModelMaterials::Colours, ModelMaterials::Textures] {
        let samples = super::Samples::default();
        let scene = super::build(&archive, mode, &samples)?;
        let panel = scene
            .items
            .iter()
            .find(|item| item.library_slot == Some(1))
            .ok_or("missing paint")?;
        assert_eq!(
            panel.colour,
            [0.015_625, 0.015_625, 0.015_625, 1.0],
            "{mode:?}"
        );
    }
    Ok(())
}

fn masked_ship(cutoff: f32) -> ArchiveBuilder {
    let label = TestMtlMaterial::new("label")
        .shader("Illum")
        .alpha_test(cutoff)
        .string_gen_mask("%DECAL%DECAL_OPACITY_MAP")
        .texture("TexSlot1", TRIM);
    trim_ship(cutoff, label)
}

#[test]
fn primary_layer_only_clips_with_usable_opacity_and_keeps_the_body_otherwise() -> TestResult {
    for (cutoff, coverage, expected) in [
        (0.9, Some((229, true)), SurfacePass::Cutout),
        (0.9, Some((230, true)), SurfacePass::Opaque),
        (1.0, Some((254, true)), SurfacePass::Cutout),
        (1.0, Some((255, true)), SurfacePass::Opaque),
        (0.9, Some((0, false)), SurfacePass::Opaque),
        (0.9, None, SurfacePass::Opaque),
    ] {
        let scene = super::build(
            &masked_ship(cutoff),
            ModelMaterials::Textures,
            &Coverage {
                opacity: coverage.map(|(alpha, present)| ([alpha, 255], present)),
                expected_mip: VIEW_TEXTURE_MIP,
            },
        )?;
        let hull = scene.draws.first().ok_or("missing hull")?;
        let items = &scene.items[hull.items.start as usize..hull.items.end as usize];
        let panel = items.first().ok_or("missing panel")?;
        assert_eq!(panel.library_slot, Some(1));
        assert_eq!(
            scene.groups[panel.group as usize].pass, expected,
            "{coverage:?}"
        );
        if expected == SurfacePass::Cutout {
            assert_eq!(panel.colour, [1.0, 1.0, 1.0, cutoff]);
            let label = items.get(1).ok_or("missing masked decal")?;
            assert_eq!(label.library_slot, Some(2));
            assert_eq!(scene.groups[label.group as usize].pass, SurfacePass::Cutout);
        } else {
            assert_eq!(panel.colour[3], 1.0);
            assert_eq!(items.len(), 1, "an unmasked decal must stay hidden");
        }
    }
    Ok(())
}

fn masked_cube(repaired: &[usize]) -> ArchiveBuilder {
    let paint = TestMtlMaterial::new("paint")
        .shader("HardSurface")
        .alpha_test(0.5)
        .layer_with(&[
            ("Name", "Primary"),
            ("Path", "layers/paint.mtl"),
            ("TintColor", "0.5,0.25,0.125"),
        ]);
    let label = super::effect("Illum", 1.0)
        .alpha_test(0.5)
        .string_gen_mask("%DECAL%DECAL_OPACITY_MAP");
    let library = TestMtl::multi(&[TestMtlMaterial::new("unused"), paint, label]);
    let mut model = TestModel::cube().with_material_library("objects/test/ship");
    for &vertex in repaired {
        model = model.with_uv(vertex, [f32::NAN, 0.0]);
    }
    super::with_model(&model, &library).entry(TestEntry::stored(
        r"Data\layers\paint.mtl",
        trim_layer().cryxml(),
    ))
}

#[test]
fn repaired_primary_uvs_affect_only_the_paint_or_decal_using_them() -> TestResult {
    const CAP: usize = 0;
    const SIDE: usize = 8;
    let coverage = Coverage {
        opacity: Some(([0, 255], true)),
        expected_mip: VIEW_TEXTURE_MIP,
    };
    for repaired in [&[CAP][..], &[SIDE], &[CAP, SIDE]] {
        let scene = super::build(&masked_cube(repaired), ModelMaterials::Textures, &coverage)?;
        let draw = scene.draws.first().ok_or("missing cube")?;
        let items = &scene.items[draw.items.start as usize..draw.items.end as usize];
        let panel = items.first().ok_or("missing panel")?;
        let group = &scene.groups[panel.group as usize];
        if repaired.contains(&CAP) {
            assert_eq!(group.texture, None, "no sample at a repaired coordinate");
            assert_eq!(panel.colour, [0.5, 0.25, 0.125, 1.0]);
            assert_eq!(group.pass, SurfacePass::Opaque);
        } else {
            assert!(group.texture.is_some(), "the caps keep their paint");
            assert_eq!(group.pass, SurfacePass::Cutout);
        }
        if repaired.contains(&SIDE) {
            assert_eq!(items.len(), 1, "an unmapped decal has no coverage");
        } else {
            let label = items.get(1).ok_or("missing decal on intact sides")?;
            assert_eq!(scene.groups[label.group as usize].pass, SurfacePass::Cutout);
        }
        let other = scene.draws.get(1).ok_or("missing mapped cube")?;
        let [mapped, label] = &scene.items[other.items.start as usize..other.items.end as usize]
        else {
            return Err("missing mapped panel and decal".into());
        };
        assert_eq!(mapped.library_slot, panel.library_slot, "shared paint");
        for item in [mapped, label] {
            let group = &scene.groups[item.group as usize];
            assert_eq!(group.pass, SurfacePass::Cutout);
            assert!(group.texture.is_some(), "usable primary coordinates");
        }
    }
    Ok(())
}

#[test]
fn flat_colours_keep_a_masked_primary_layer_without_uploading_the_mask() -> TestResult {
    let scene = super::build(
        &masked_ship(0.9),
        ModelMaterials::Colours,
        &Coverage {
            opacity: Some(([0, 255], true)),
            expected_mip: p4kx_extraction::CUTOUT_MIP,
        },
    )?;
    let panel = scene.items.first().ok_or("missing panel")?;
    assert_eq!(panel.library_slot, Some(1));
    assert_eq!(scene.groups[panel.group as usize].pass, SurfacePass::Opaque);
    assert_eq!(panel.colour, [1.0, 0.0, 0.0, 1.0]);
    assert_eq!(scene.texture_count(), 0);
    Ok(())
}

#[test]
fn shared_layer_image_respects_distinct_cutoffs_in_either_order() -> TestResult {
    let samples = Coverage {
        opacity: Some(([128, 255], true)),
        expected_mip: p4kx_extraction::CUTOUT_MIP,
    };
    for (first, second) in [(0.5, 1.0), (1.0, 0.5)] {
        let scene = super::build(
            &trim_ship(first, panel("side", second)),
            ModelMaterials::Colours,
            &samples,
        )?;
        let [caps, sides, ..] = scene.items.as_slice() else {
            return Err("missing primary layer pair".into());
        };
        for (item, cutoff) in [(caps, first), (sides, second)] {
            let colour = if cutoff < 1.0 {
                [0.5, 0.0, 0.5, 1.0]
            } else {
                [1.0, 0.0, 0.0, 1.0]
            };
            assert_eq!(item.colour, colour, "threshold {cutoff}");
        }
        assert_eq!(scene.texture_count(), 0, "colour samples stay on the CPU");
    }
    Ok(())
}

#[test]
fn rgb_without_coverage_keeps_both_colours_on_the_primary_layer() -> TestResult {
    for (cutoff, expected_mip) in [
        (0.9, p4kx_extraction::CUTOUT_MIP),
        (0.0, p4kx_extraction::COLOUR_SAMPLE_MIP),
    ] {
        let samples = Coverage {
            opacity: Some(([0, 255], false)),
            expected_mip,
        };
        let scene = super::build(&masked_ship(cutoff), ModelMaterials::Colours, &samples)?;
        let item = scene.items.first().ok_or("missing colour sample")?;
        assert_eq!(item.colour, [0.5, 0.0, 0.5, 1.0], "cutoff {cutoff}");
    }
    Ok(())
}

#[test]
fn an_empty_cutout_preserves_its_base_colour_without_reusing_a_lower_threshold() -> TestResult {
    let samples = Coverage {
        opacity: Some(([0, 254], true)),
        expected_mip: p4kx_extraction::CUTOUT_MIP,
    };
    let scene = super::build(
        &trim_ship(0.5, panel("side", 1.0)),
        ModelMaterials::Colours,
        &samples,
    )?;
    let [caps, sides, ..] = scene.items.as_slice() else {
        return Err("missing primary layer pair".into());
    };
    assert_eq!(caps.colour, [1.0, 0.0, 0.0, 1.0], "only red passes");
    assert_eq!(sides.colour, [1.0; 4], "no texel passes");
    Ok(())
}
