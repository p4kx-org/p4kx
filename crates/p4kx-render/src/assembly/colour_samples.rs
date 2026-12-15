// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;
use std::sync::atomic::{AtomicBool, Ordering};

use p4kx_assembly::{ArchiveModels, Assembly, AssemblyOptions, LoadoutResolver};
use p4kx_extraction::{
    Archive, DataForgeEntry, LoadedTexture, RgbaImage, TextureLoadError, TextureLoader,
};
use p4kx_settings::ModelMaterials;
use p4kx_testkit::{ArchiveBuilder, TestEntry, TestModel, TestMtl, TestMtlMaterial};

use super::{AssemblyScene, BuildOptions, Hooks, SurfacePass};

mod atlas_tests;
mod default_material_tests;
mod wear_tests;

type TestResult = Result<(), Box<dyn Error>>;

#[derive(Default)]
struct Samples {
    missing_requested: AtomicBool,
}

impl TextureLoader for Samples {
    fn load(&self, path: &str, mip: u32) -> Result<LoadedTexture, TextureLoadError> {
        if path == "objects/test/missing_diff.dds" {
            self.missing_requested.store(true, Ordering::Relaxed);
            return Err(TextureLoadError::NotFound);
        }
        assert_eq!(path, "objects/test/rubber_diff.dds");
        assert!(mip >= super::VIEW_TEXTURE_MIP);
        let image = RgbaImage::new(2, 1, vec![0, 0, 128, 255, 255, 0, 128, 255])
            .map_err(|error| TextureLoadError::Unreadable(error.to_string()))?;
        Ok(LoadedTexture::new(image, false))
    }
}

fn scene(mode: ModelMaterials, samples: &Samples) -> Result<AssemblyScene, Box<dyn Error>> {
    let library = TestMtl::multi(&[
        TestMtlMaterial::new("unused"),
        TestMtlMaterial::new("rubber")
            .shader("Illum")
            .diffuse([1.0; 3])
            .texture("TexSlot1", "objects/test/rubber_diff.tif"),
        TestMtlMaterial::new("hull")
            .shader("HardSurface")
            .layer_with(&[
                ("Name", "Primary"),
                ("Path", "layers/paint.mtl"),
                ("TintColor", "0.5,0.25,0.125"),
            ]),
    ]);
    let layer = TestMtl::single(
        &TestMtlMaterial::new("paint")
            .shader("Layer")
            .diffuse([1.0; 3])
            .specular([0.04; 3])
            .texture("TexSlot1", "objects/test/missing_diff.tif"),
    );
    build(&with_layer(&library, &layer), mode, samples)
}

fn with_model(model: &TestModel, library: &TestMtl) -> ArchiveBuilder {
    let entries = p4kx_testkit::assembly_entries()
        .into_iter()
        .filter(|entry| {
            !entry.path().ends_with("ship.cgf")
                && !entry.path().ends_with("ship.cgfm")
                && !entry.path().ends_with("ship.mtl")
        });
    entries
        .fold(ArchiveBuilder::new(), ArchiveBuilder::entry)
        .entry(TestEntry::stored(
            r"Data\Objects\Test\ship.cgf",
            model.cgf(),
        ))
        .entry(TestEntry::stored(
            r"Data\Objects\Test\ship.cgfm",
            model.cgfm(),
        ))
        .entry(TestEntry::stored(
            r"Data\Objects\Test\ship.mtl",
            library.cryxml(),
        ))
}

fn without_ship_library() -> ArchiveBuilder {
    p4kx_testkit::assembly_entries()
        .into_iter()
        .filter(|entry| !entry.path().ends_with("ship.mtl"))
        .fold(ArchiveBuilder::new(), ArchiveBuilder::entry)
}

fn with_layer(library: &TestMtl, layer: &TestMtl) -> ArchiveBuilder {
    without_ship_library()
        .entry(TestEntry::stored(
            r"Data\objects\test\ship.mtl",
            library.cryxml(),
        ))
        .entry(TestEntry::stored(r"Data\layers\paint.mtl", layer.cryxml()))
}

fn build(
    builder: &ArchiveBuilder,
    mode: ModelMaterials,
    samples: &dyn TextureLoader,
) -> Result<AssemblyScene, Box<dyn Error>> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Data.p4k");
    builder.write_to(&path)?;
    let archive = Archive::open(&path)?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let mut resolver = LoadoutResolver::new(&forge);
    let entity = resolver.entities().find("TEST_Ship")?;
    let tree = resolver.resolve(&entity)?;
    let assembly = Assembly::build(
        &tree,
        &ArchiveModels::new(&archive),
        &AssemblyOptions::default(),
    )?;
    let options = BuildOptions {
        materials: mode,
        textures: Some(samples),
    };
    Ok(AssemblyScene::build(
        &assembly,
        &options,
        &Hooks {
            cancelled: &|| false,
            progress: &|_| {},
        },
    )?)
}

#[test]
fn flat_colours_use_linear_light_samples_without_uploading_textures() -> TestResult {
    let scene = scene(ModelMaterials::Colours, &Samples::default())?;
    assert_eq!(scene.texture_count(), 0);
    assert_eq!(scene.left().textures, 0);
    let item = scene.items.first().ok_or("missing hull")?;
    assert_eq!(item.library_slot, Some(1));
    let [red, green, blue, alpha] = item.colour;
    assert!(
        (red - 0.5).abs() < 0.001,
        "linear mean, got {:?}",
        item.colour
    );
    assert!((blue - 0.216).abs() < 0.001, "sRGB sample");
    assert_eq!([green, alpha], [0.0, 1.0]);
    Ok(())
}

#[test]
fn missing_layer_image_preserves_the_tint_in_both_modes() -> TestResult {
    for mode in [ModelMaterials::Colours, ModelMaterials::Textures] {
        let samples = Samples::default();
        let scene = scene(mode, &samples)?;
        assert!(
            samples.missing_requested.load(Ordering::Relaxed),
            "{mode:?}"
        );
        let item = scene
            .items
            .iter()
            .find(|item| item.library_slot == Some(2))
            .ok_or("missing hull layer")?;
        assert_eq!(item.colour, [0.5, 0.25, 0.125, 1.0], "{mode:?}");
    }
    Ok(())
}

struct Coverage {
    opacity: Option<([u8; 2], bool)>,
    expected_mip: u32,
}

impl TextureLoader for Coverage {
    fn load(&self, path: &str, mip: u32) -> Result<LoadedTexture, TextureLoadError> {
        assert_eq!(path, "objects/test/trim_diffuse.dds");
        assert_eq!(mip, self.expected_mip, "primary diffuse map");
        let ([blue, red], has_alpha) = self.opacity.ok_or(TextureLoadError::NotFound)?;
        let image = RgbaImage::new(2, 1, vec![0, 0, 255, blue, 255, 0, 0, red])
            .map_err(|error| TextureLoadError::Unreadable(error.to_string()))?;
        Ok(LoadedTexture::new(image, has_alpha))
    }
}

const TRIM: &str = "objects/test/trim_diffuse.tif";

fn panel(name: &str, cutoff: f32) -> TestMtlMaterial {
    TestMtlMaterial::new(name)
        .shader("HardSurface")
        .alpha_test(cutoff)
        .layer_with(&[("Name", "Primary"), ("Path", "layers/paint.mtl")])
}

fn trim_ship(cutoff: f32, second: TestMtlMaterial) -> ArchiveBuilder {
    let library = TestMtl::multi(&[
        TestMtlMaterial::new("unused"),
        panel("panel", cutoff),
        second,
    ]);
    let layer = TestMtl::single(
        &TestMtlMaterial::new("trim")
            .shader("Layer")
            .diffuse([1.0; 3])
            .specular([0.04; 3])
            .texture("TexSlot1", TRIM),
    );
    with_layer(&library, &layer)
}

fn masked_ship(cutoff: f32) -> ArchiveBuilder {
    let label = TestMtlMaterial::new("label")
        .shader("Illum")
        .alpha_test(cutoff)
        .string_gen_mask("%DECAL%DECAL_OPACITY_MAP")
        .texture("TexSlot1", TRIM);
    trim_ship(cutoff, label)
}

const DECAL_FLAGS: &str = "%DIFFUSE_MAP%VERTDATA%USE_DAMAGE_MAP";

fn overlay_scene(
    overlay: TestMtlMaterial,
    mode: ModelMaterials,
    opacity: Option<([u8; 2], bool)>,
) -> Result<AssemblyScene, Box<dyn Error>> {
    let library = TestMtl::multi(&[
        TestMtlMaterial::new("unused"),
        TestMtlMaterial::new("body"),
        overlay,
    ]);
    let archive = without_ship_library().entry(TestEntry::stored(
        r"Data\objects\test\ship.mtl",
        library.cryxml(),
    ));
    let samples = Coverage {
        opacity,
        expected_mip: super::VIEW_TEXTURE_MIP,
    };
    build(&archive, mode, &samples)
}

pub(crate) fn effect_scene(
    shader: &str,
    opacity: f32,
    alpha: u8,
) -> Result<AssemblyScene, Box<dyn Error>> {
    overlay_scene(
        effect(shader, opacity),
        ModelMaterials::Textures,
        Some(([alpha; 2], true)),
    )
}

fn effect(shader: &str, opacity: f32) -> TestMtlMaterial {
    TestMtlMaterial::new("overlay")
        .shader(shader)
        .diffuse([1.0; 3])
        .opacity(opacity)
        .texture("TexSlot1", TRIM)
}

fn overlay_pass(
    overlay: TestMtlMaterial,
    mode: ModelMaterials,
    opacity: Option<([u8; 2], bool)>,
) -> Result<Option<(SurfacePass, f32)>, Box<dyn Error>> {
    let scene = overlay_scene(overlay, mode, opacity)?;
    let hull = scene.draws.first().ok_or("missing hull")?;
    let items = &scene.items[hull.items.start as usize..hull.items.end as usize];
    assert_eq!(items.first().ok_or("missing body")?.library_slot, Some(1));
    Ok(items
        .iter()
        .find(|item| item.library_slot == Some(2))
        .map(|item| (scene.groups[item.group as usize].pass, item.colour[3])))
}

#[test]
fn masked_illum_lettering_preserves_partial_coverage() -> TestResult {
    let base = effect("Illum", 0.8)
        .alpha_test(0.25)
        .string_gen_mask("%USE_DAMAGE_MAP%VERTCOLORS%DECAL%DECAL_OPACITY_MAP");
    let label = base.clone().public_param("DecalDiffuseOpacity", "0.5");
    let mask = Some(([63, 128], true));
    let mode = ModelMaterials::Textures;
    assert_eq!(
        overlay_pass(label.clone(), mode, mask)?,
        Some((SurfacePass::BlendedTexture, 0.4)),
        "authored opacity multiplies the coverage of the lettering"
    );
    let full = base.public_param("DecalDiffuseOpacity", "1").opacity(1.0);
    assert_eq!(
        overlay_pass(full, mode, mask)?,
        Some((SurfacePass::BlendedTexture, 1.0)),
        "full intensity does not erase the partial coverage of a letter"
    );
    let scene = overlay_scene(label.clone(), mode, mask)?;
    let image = scene.textures.first().ok_or("missing decal image")?;
    let (pixels, _) = image.take_pixels();
    assert_eq!(pixels[3], 0);
    assert_eq!(pixels[7], 128);
    for unavailable in [None, Some(([0, 255], false)), Some(([64, 255], true))] {
        assert_eq!(overlay_pass(label.clone(), mode, unavailable)?, None);
    }
    assert_eq!(
        overlay_pass(label.clone(), ModelMaterials::Colours, mask)?,
        None
    );
    let relief = label.string_gen_mask("%DECAL%DECAL_OPACITY_MAP%NORMAL_MAP");
    assert_eq!(
        overlay_pass(relief, mode, mask)?,
        Some((SurfacePass::Cutout, 0.25))
    );
    Ok(())
}

#[test]
fn only_mapped_transparent_effects_use_texture_opacity() -> TestResult {
    let mask = Some(([0, 255], true));
    let packed = Some(([0, 255], false));
    for shader in ["UIMesh", "VFX_Transparent", "Illum"] {
        for coverage in [None, packed, mask] {
            let pass = overlay_pass(effect(shader, 0.5), ModelMaterials::Textures, coverage)?;
            let expected = if coverage == mask && shader != "Illum" {
                SurfacePass::BlendedTexture
            } else {
                SurfacePass::Translucent
            };
            assert_eq!(
                pass.map(|pair| pair.0),
                Some(expected),
                "{shader} {coverage:?}"
            );
        }
    }
    Ok(())
}

#[test]
fn mesh_decals_need_a_loaded_diffuse_mask_in_textures_mode() -> TestResult {
    let decal = |cutoff, opacity| {
        TestMtlMaterial::new("label")
            .shader("MeshDecal")
            .alpha_test(cutoff)
            .opacity(opacity)
            .string_gen_mask(DECAL_FLAGS)
            .texture("TexSlot1", TRIM)
    };
    let masked = Some(([0, 255], true));
    for (cutoff, opacity) in [(0.05, 0.75), (0.09, 1.0)] {
        assert_eq!(
            overlay_pass(decal(cutoff, opacity), ModelMaterials::Textures, masked)?,
            Some((SurfacePass::Cutout, cutoff)),
            "cutoff {cutoff}, opacity {opacity}"
        );
    }
    let opaque = Some(([255; 2], true));
    let no_alpha = Some(([0, 255], false));
    let above_cutoff = Some(([13, 255], true));
    for coverage in [None, opaque, no_alpha, above_cutoff] {
        assert_eq!(
            overlay_pass(decal(0.05, 0.75), ModelMaterials::Textures, coverage)?,
            None,
            "no clipped texel at cutoff 0.05 with {coverage:?}"
        );
    }
    let label = || decal(0.05, 0.75);
    let flat = overlay_pass(label(), ModelMaterials::Colours, masked)?;
    assert_eq!(flat, None, "colours cannot clip the decal rectangle");
    for other in [
        label().alpha_test(0.0),
        label().glow(1.0),
        label().public_param("DecalDiffuseOpacity", "0"),
        label().string_gen_mask("%DIFFUSE_MAP"),
        label().string_gen_mask("%DIFFUSE_MAP%VERTDATA%USE_DAMAGE_MAP%STENCIL_MAP"),
        label().string_gen_mask("%DIFFUSE_MAP%VERTDATA%USE_DAMAGE_MAP%PARALLAX_OCCLUSION_MAPPING"),
    ] {
        let pass = overlay_pass(other, ModelMaterials::Textures, masked)?;
        assert_eq!(pass, None, "unsupported overlay must stay hidden");
    }
    Ok(())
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
        let scene = build(
            &masked_ship(cutoff),
            ModelMaterials::Textures,
            &Coverage {
                opacity: coverage.map(|(alpha, present)| ([alpha, 255], present)),
                expected_mip: super::VIEW_TEXTURE_MIP,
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

#[test]
fn flat_colours_keep_a_masked_primary_layer_without_uploading_the_mask() -> TestResult {
    let scene = build(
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
        let scene = build(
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
        let scene = build(&masked_ship(cutoff), ModelMaterials::Colours, &samples)?;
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
    let scene = build(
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
