// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::atomic::{AtomicBool, Ordering};

use p4kx_extraction::{LoadedTexture, TextureLoadError, TextureLoader};
use p4kx_settings::ModelMaterials;
use p4kx_testkit::{ArchiveBuilder, TestEntry, TestModel, TestMtl, TestMtlMaterial, TestSubmesh};

use super::TestResult;

mod mapped;

const PANEL_SLOT: u16 = 3;
const PAINT: [f32; 4] = [0.25, 0.5, 0.75, 1.0];
const PRISTINE: [u8; 4] = [255, 0, 0, 255];

#[derive(Default)]
struct MissingWear(AtomicBool);

impl TextureLoader for MissingWear {
    fn dimensions(&self, _: &str, _: u32) -> Result<Option<(u32, u32)>, TextureLoadError> {
        self.0.store(true, Ordering::Relaxed);
        Err(TextureLoadError::NotFound)
    }

    fn load(&self, _: &str, _: u32) -> Result<LoadedTexture, TextureLoadError> {
        self.0.store(true, Ordering::Relaxed);
        Err(TextureLoadError::NotFound)
    }
}

fn panel() -> TestMtlMaterial {
    TestMtlMaterial::new("panel")
        .shader("HardSurface")
        .string_gen_mask("%SECONDARY_LAYER%USE_SPECULAR_MAPS")
        .public_param("WearBlendBase", "0.62")
        .layer_with(&[
            ("Name", "Primary"),
            ("Path", "layers/base.mtl"),
            ("TintColor", "0.25,0.5,0.75"),
        ])
        .layer_with(&[("Name", "Secondary"), ("Path", "layers/trim.mtl")])
}

fn panels(hull: TestMtlMaterial, worn: Option<usize>) -> ArchiveBuilder {
    panels_on(TestModel::cube(), hull, worn.map(|vertex| (vertex, 0)))
}

fn panels_on(model: TestModel, hull: TestMtlMaterial, worn: Option<(usize, u8)>) -> ArchiveBuilder {
    let mut colours = vec![PRISTINE; model.vertices().len()];
    if let Some((vertex, red)) = worn {
        colours[vertex][0] = red;
    }
    let base = TestMtlMaterial::new("base")
        .shader("Layer")
        .diffuse([1.0; 3])
        .specular([0.038; 3]);
    let trim = TestMtlMaterial::new("trim")
        .shader("Layer")
        .diffuse([1.0; 3])
        .specular([1.0; 3])
        .texture("TexSlot1", "objects/test/wear_diff.dds")
        .texture("TexSlot6", "objects/test/wear_spec.dds");
    panel_archive(model.with_colours(colours), hull, &base, &trim)
}

fn panel_archive(
    model: TestModel,
    hull: TestMtlMaterial,
    base: &TestMtlMaterial,
    trim: &TestMtlMaterial,
) -> ArchiveBuilder {
    let panel = |first_index, index_count, first_vertex, vertex_count| TestSubmesh {
        material_id: PANEL_SLOT,
        node: 1,
        first_index,
        index_count,
        first_vertex,
        vertex_count,
    };
    let model = model
        .with_material_library("objects/test/ship")
        .with_submeshes(vec![panel(0, 12, 0, 8), panel(12, 24, 8, 16)]);
    let library = TestMtl::multi(&[
        TestMtlMaterial::new("unused"),
        TestMtlMaterial::new("caps"),
        TestMtlMaterial::new("sides"),
        hull,
    ]);
    super::with_model(&model, &library)
        .entry(TestEntry::stored(
            r"Data\layers\base.mtl",
            TestMtl::single(base).cryxml(),
        ))
        .entry(TestEntry::stored(
            r"Data\layers\trim.mtl",
            TestMtl::single(trim).cryxml(),
        ))
}

#[test]
fn unworn_ranges_do_not_request_the_wear_images() -> TestResult {
    for mode in [ModelMaterials::Colours, ModelMaterials::Textures] {
        let loader = MissingWear::default();
        let scene = super::build(&panels(panel(), None), mode, &loader)?;
        assert!(!loader.0.load(Ordering::Relaxed), "{mode:?}");
        let [caps, sides, ..] = scene.items.as_slice() else {
            return Err("missing panels".into());
        };
        for item in [caps, sides] {
            assert_eq!(item.library_slot, Some(usize::from(PANEL_SLOT)));
            assert_eq!(item.colour, PAINT);
            assert!(scene.groups[item.group as usize].texture.is_none());
        }
    }
    Ok(())
}

#[test]
fn repaired_wear_ranges_use_the_same_flat_mix_in_both_modes() -> TestResult {
    const SIDE: usize = 8;
    let model = TestModel::cube().with_uv(SIDE, [f32::NAN, 0.0]);
    let archive = panels_on(model, panel(), Some((SIDE, u8::MAX - 1)));
    // WearBlendBase mixes 62% white trim into the primary paint.
    let expected = [0.715, 0.81, 0.905, 1.0];
    for mode in [ModelMaterials::Colours, ModelMaterials::Textures] {
        let loader = MissingWear::default();
        let scene = super::build(&archive, mode, &loader)?;
        let [caps, sides, ..] = scene.items.as_slice() else {
            return Err("missing panels".into());
        };
        assert_eq!(caps.colour, PAINT);
        assert_eq!(caps.library_slot, sides.library_slot);
        assert!(scene.groups[sides.group as usize].texture.is_none());
        for (actual, target) in sides.colour.into_iter().zip(expected) {
            assert!(
                (actual - target).abs() < 1e-6,
                "{mode:?}: {actual} vs {target}"
            );
        }
        assert!(!loader.0.load(Ordering::Relaxed), "{mode:?}");
    }
    Ok(())
}

#[test]
fn a_parent_macro_map_keeps_layer_sampling_active() -> TestResult {
    let material = panel()
        .string_gen_mask("%SECONDARY_LAYER%USE_SPECULAR_MAPS%MACRO_AO_MAP")
        .texture("TexSlot1", "objects/test/panel_macro.dds");
    let loader = MissingWear::default();
    let scene = super::build(&panels(material, None), ModelMaterials::Textures, &loader)?;
    assert!(loader.0.load(Ordering::Relaxed));
    assert_ne!(scene.items.first().ok_or("missing caps")?.colour, PAINT);
    Ok(())
}

#[test]
fn shared_slot_keeps_the_worn_range_in_either_order() -> TestResult {
    for (vertex, intact) in [(0, 1), (8, 0)] {
        let loader = MissingWear::default();
        let scene = super::build(
            &panels(panel(), Some(vertex)),
            ModelMaterials::Textures,
            &loader,
        )?;
        assert!(loader.0.load(Ordering::Relaxed));
        let panel = scene.items.get(intact).ok_or("missing intact panel")?;
        assert_eq!(panel.colour, PAINT);
        assert!(scene.groups[panel.group as usize].texture.is_none());
        let worn = scene.items.get(1 - intact).ok_or("missing worn panel")?;
        assert_ne!(worn.colour, PAINT);
        assert_eq!(worn.library_slot, panel.library_slot);
    }
    Ok(())
}
