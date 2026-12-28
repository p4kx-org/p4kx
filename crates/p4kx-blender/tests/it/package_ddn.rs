// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_blender::{AlphaMeaning, Manifest, PackageTextureContainer, TextureRendition};
use p4kx_extraction::{Archive, CancelToken};
use p4kx_testkit::{TestEntry, TestMtl, TestMtlMaterial, test_key};

use super::package_ddna_pair::{manifest_bytes, publish, split_entries};
use crate::support::{TestResult, assemble, fixture};

#[test]
fn ddn_split_alpha_supplies_smoothness_in_both_containers() -> TestResult {
    const DDN: &str = r"Data\Objects\Test\layers\textures\base_ddn.dds";
    const LAYER: &str = r"Data\Objects\Test\layers\base.mtl";
    let mut entries = split_entries(DDN);
    entries.retain(|entry| entry.path() != LAYER);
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
        let normal = scene
            .textures
            .iter()
            .find(|row| row.source.ends_with("base_ddn.dds"))
            .ok_or("DDN normal")?;
        assert_eq!(
            normal.source_rendition,
            Some(TextureRendition::NormalSmoothness)
        );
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
