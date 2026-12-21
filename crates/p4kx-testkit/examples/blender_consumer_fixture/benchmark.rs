// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;
use std::path::Path;

use p4kx_testkit::{
    ArchiveBuilder, SplitDds, TestEntry, TestMtl, TestMtlMaterial, TestTextureFormat,
    collision_thruster_entries, entity_interior_entries, repeated_gimbal_assembly_entries,
};

const STAT_OBJ_PHYSICS: u32 = 0x58DE_1772;

fn ship(side: u32) -> Vec<TestEntry> {
    let paint = |name| {
        TestMtlMaterial::new(name)
            .shader("Illum")
            .diffuse([1.0; 3])
            .specular([0.0; 3])
            .texture("TexSlot1", "Objects/Test/ship_atlas_diff.tif")
    };
    let library = TestMtl::multi(&[
        TestMtlMaterial::new("unused"),
        paint("caps"),
        paint("sides"),
    ]);
    let mut entries = repeated_gimbal_assembly_entries();
    for entry in &mut entries {
        if entry.path().to_ascii_lowercase().ends_with(".mtl") {
            *entry = TestEntry::stored(entry.path(), library.cryxml());
        }
    }
    entries.extend(
        SplitDds::new(TestTextureFormat::LegacyBgra8, side, side)
            .entries("Data\\Objects\\Test\\ship_atlas_diff.dds"),
    );
    entries
}

pub(super) fn write(root: &Path, side: u32) -> Result<(), Box<dyn Error>> {
    if !side.is_power_of_two() || !(16..=4096).contains(&side) {
        return Err("benchmark side must be a power of two from 16 to 4096".into());
    }
    let count = if side >= 1024 { 4096 } else { 1 };
    for (name, entries) in [
        ("ship", ship(side)),
        ("interior", entity_interior_entries()),
        (
            "collision",
            collision_thruster_entries(STAT_OBJ_PHYSICS, count)?,
        ),
    ] {
        entries
            .into_iter()
            .fold(ArchiveBuilder::new(), ArchiveBuilder::entry)
            .write_to(root.join(format!("{name}.p4k")))?;
    }
    Ok(())
}
