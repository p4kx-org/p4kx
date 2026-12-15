// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{
    ATLAS_MIP, COLOUR_SAMPLE_MIP, LoadedTexture, RgbaImage, TextureLoadError, TextureLoader,
};
use p4kx_settings::ModelMaterials;
use p4kx_testkit::{ArchiveBuilder, TestEntry, TestModel, TestMtl, TestMtlMaterial};

use super::TestResult;
use crate::assembly::VIEW_TEXTURE_MIP;

const DIFFUSE: &str = "objects/test/atlas/panels_diff.dds";
const SPECULAR: &str = "objects/test/atlas/panels_spec.dds";
const WIDTH: u32 = 4;
const HEIGHT: u32 = 1;

struct Atlas {
    allowed_mips: &'static [u32],
}

const COLOUR_ATLAS: Atlas = Atlas {
    allowed_mips: &[ATLAS_MIP],
};

impl TextureLoader for Atlas {
    fn dimensions(&self, _: &str, _: u32) -> Result<Option<(u32, u32)>, TextureLoadError> {
        Ok(Some((WIDTH, HEIGHT)))
    }

    fn load(&self, path: &str, mip: u32) -> Result<LoadedTexture, TextureLoadError> {
        assert!(
            self.allowed_mips.contains(&mip),
            "unexpected mip {mip} for {path}"
        );
        let black = [0, 0, 0, 255];
        let unused = [255, 0, 255, 255];
        let pixels = match path {
            DIFFUSE => [[128, 128, 128, 255], unused, unused, [0, 0, 255, 255]],
            SPECULAR => [[0, 255, 255, 255], black, black, black],
            _ => return Err(TextureLoadError::NotFound),
        };
        let image = RgbaImage::new(WIDTH, HEIGHT, pixels.concat())
            .map_err(|error| TextureLoadError::Unreadable(error.to_string()))?;
        Ok(LoadedTexture::new(image, false))
    }
}

fn ship(library: &TestMtl) -> ArchiveBuilder {
    const CAP_VERTICES: usize = 8;
    let mut model = TestModel::cube().with_material_library("objects/test/ship");
    for vertex in 0..model.vertices().len() {
        let u = if vertex < CAP_VERTICES { 1.125 } else { -0.125 };
        model = model.with_uv(vertex, [u, 0.5]);
    }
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

#[test]
fn atlas_colours_follow_wrapped_uvs_per_draw_range() -> TestResult {
    let panel = |name| {
        TestMtlMaterial::new(name)
            .shader("Illum")
            .diffuse([0.5, 1.0, 1.0])
            .texture("TexSlot1", "objects/test/atlas/panels_diff.tif")
    };
    let library = TestMtl::multi(&[
        TestMtlMaterial::new("unused"),
        panel("caps"),
        panel("sides"),
    ]);
    let builder = ship(&library);
    let scene = super::build(&builder, ModelMaterials::Colours, &COLOUR_ATLAS)?;
    let [caps, sides, ..] = scene.items.as_slice() else {
        return Err("missing cube ranges".into());
    };
    let [red, green, blue, alpha] = caps.colour;
    assert!(
        (red - 0.108).abs() < 0.001,
        "tinted grey cap {:?}",
        caps.colour
    );
    assert!(
        (green - 0.216).abs() < 0.001,
        "linear cap {:?}",
        caps.colour
    );
    assert_eq!([green, alpha], [blue, 1.0], "no unused magenta on the cap");
    assert_eq!(sides.colour, [0.0, 0.0, 1.0, 1.0], "blue side of the atlas");
    assert_eq!(scene.texture_count(), 0, "colour samples stay on the CPU");
    Ok(())
}

fn plate() -> TestMtlMaterial {
    TestMtlMaterial::new("plate")
        .shader("HardSurface")
        .string_gen_mask("%USE_SPECULAR_MAPS")
        .layer_with(&[
            ("Name", "Primary"),
            ("Path", "layers/primary.mtl"),
            ("UVTiling", "1"),
            ("TintColor", "1,1,1"),
        ])
}

fn layered_ship(library: &TestMtl) -> ArchiveBuilder {
    let layer = TestMtlMaterial::new("tile")
        .shader("Layer")
        .diffuse([1.0; 3])
        .specular([1.0; 3])
        .texture("TexSlot1", DIFFUSE)
        .texture("TexSlot6", SPECULAR);
    ship(library).entry(TestEntry::stored(
        r"Data\layers\primary.mtl",
        TestMtl::single(&layer).cryxml(),
    ))
}

#[test]
fn layered_atlas_samples_reflection_and_diffuse_at_the_same_wrapped_uvs() -> TestResult {
    let builder = layered_ship(&TestMtl::single(&plate()));
    let scene = super::build(&builder, ModelMaterials::Colours, &COLOUR_ATLAS)?;
    let [caps, sides, ..] = scene.items.as_slice() else {
        return Err("missing cube ranges".into());
    };
    assert_eq!(caps.library_slot, sides.library_slot, "one material");
    assert_eq!(caps.colour, [0.0, 1.0, 1.0, 1.0], "cyan reflection");
    assert_eq!(sides.colour, [0.0, 0.0, 1.0, 1.0], "blue diffuse map");
    assert_eq!(scene.texture_count(), 0, "colour samples stay on the CPU");
    let loader = Atlas {
        allowed_mips: &[VIEW_TEXTURE_MIP],
    };
    let textured = super::build(&builder, ModelMaterials::Textures, &loader)?;
    assert_eq!(
        textured.texture_count(),
        1,
        "one full image for both islands"
    );
    Ok(())
}

#[test]
fn opaque_and_translucent_surfaces_keep_distinct_sampling_for_the_same_maps() -> TestResult {
    let library = TestMtl::multi(&[
        TestMtlMaterial::new("unused"),
        plate(),
        plate().opacity(0.5),
    ]);
    let loader = Atlas {
        allowed_mips: &[ATLAS_MIP, COLOUR_SAMPLE_MIP],
    };
    let scene = super::build(&layered_ship(&library), ModelMaterials::Colours, &loader)?;
    let [caps, sides, ..] = scene.items.as_slice() else {
        return Err("missing cube ranges".into());
    };
    assert_eq!(caps.colour, [0.0, 1.0, 1.0, 1.0], "opaque island");
    assert_eq!(
        sides.colour,
        [0.5, 0.25, 1.0, 0.5],
        "translucent image mean"
    );
    Ok(())
}
