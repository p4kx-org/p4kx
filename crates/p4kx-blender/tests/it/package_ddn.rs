// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_blender::{AlphaMeaning, Manifest, PackageTextureContainer, TextureRendition};
use p4kx_extraction::{Archive, CancelToken};
use p4kx_testkit::{SplitDds, TestEntry, TestMtl, TestMtlMaterial, TestTextureFormat, test_key};

use super::package_ddna_pair::{manifest_bytes, publish, split_entries};
use crate::support::{TestResult, assemble, fixture};

#[test]
fn ddn_split_alpha_supplies_smoothness_in_both_containers() -> TestResult {
    const DDN: &str = r"Data\Objects\Test\layers\textures\base_ddn.dds";
    const LAYER: &str = r"Data\Objects\Test\layers\base.mtl";
    const WEAR: &str = r"Data\Objects\Test\layers\wear.mtl";
    let mut entries = split_entries(DDN);
    entries.retain(|entry| !matches!(entry.path(), LAYER | WEAR));
    let wear = TestMtlMaterial::new("wear")
        .shader("HardSurface")
        .texture("TexSlot2", "Objects/Test/layers/textures/base_ddn.tif")
        .texture("TexSlot6", "Objects/Test/layers/textures/wear_gloss.tif");
    entries.push(TestEntry::stored(WEAR, TestMtl::single(&wear).cryxml()));
    entries.extend(
        SplitDds::new(TestTextureFormat::LegacyDxt1, 4, 4)
            .entries(r"Data\Objects\Test\layers\textures\wear_gloss.dds"),
    );
    let layer = TestMtlMaterial::new("base")
        .shader("Layer")
        .texture("TexSlot2", "Objects/Test/layers/textures/base_ddn.tif");
    entries.push(TestEntry::stored(LAYER, TestMtl::single(&layer).cryxml()));
    let fixture = fixture(entries)?;
    let source = Archive::open_with_key(&fixture.path, Some(test_key()))?;
    let assembly = assemble(&source, "TEST_Layered")?;
    for container in [
        PackageTextureContainer::Png,
        PackageTextureContainer::BlenderDds,
    ] {
        let folder = tempfile::tempdir()?;
        let out = folder.path().join("package");
        publish(&source, &assembly, &out, container, &CancelToken::new())?;
        let scene: Manifest = serde_json::from_slice(&manifest_bytes(&out)?)?;
        let mut normals = scene
            .textures
            .iter()
            .filter(|row| row.source.ends_with("base_ddn.dds"));
        let plain = normals
            .clone()
            .find(|row| row.source_rendition == Some(TextureRendition::Normal))
            .ok_or("the explicit gloss layer needs a plain normal")?;
        assert_ne!(plain.alpha, AlphaMeaning::Smoothness);
        assert!(plain.ddna_pair.is_none());
        let normal = normals
            .find(|row| row.source_rendition == Some(TextureRendition::NormalSmoothness))
            .ok_or("DDN normal with split smoothness")?;
        if container == PackageTextureContainer::Png {
            assert_eq!(normal.alpha, AlphaMeaning::Smoothness);
        } else {
            assert_eq!(
                normal.ddna_pair.as_ref().ok_or("split pair")?.selected_mip,
                1
            );
        }
    }
    Ok(())
}
