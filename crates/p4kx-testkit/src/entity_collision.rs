// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use crate::{
    TestEntry, TestModel, bone_thruster_definition, bone_thruster_entries, bone_thruster_housing,
};

/// Returns a thruster with a node-bound collision mesh and an ineligible whole-object slot.
///
/// # Errors
/// Returns an error for an invalid triangle count or a missing fixture model.
pub fn collision_thruster_entries(
    physics_chunk: u32,
    triangles: u16,
) -> Result<Vec<TestEntry>, Box<dyn std::error::Error>> {
    let good = bone_thruster_housing("tip", r"Objects\Test\housing.cgf");
    let bad = bone_thruster_housing("unknown", r"Objects\Test\housing.cgf")
        .replace("Housing", "Missing bone");
    let cdf = bone_thruster_definition(&format!("{good}{bad}")).replace(
        "<AttachmentList>",
        r#"<Model File="Objects\Test\declared.chr"/><AttachmentList>"#,
    );
    let mut entries = bone_thruster_entries(&cdf);
    let name = r"Data\Objects\Test\housing.cgf";
    let housing = entries
        .iter_mut()
        .find(|entry| entry.path() == name)
        .ok_or("housing fixture")?;
    let cube = TestModel::cube()
        .with_material_library("Objects/Test/paint")
        .with_chunk(physics_chunk, collision(triangles)?);
    *housing = TestEntry::stored(name, cube.cgf());
    Ok(entries)
}

fn collision(triangles: u16) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let mut geometry = vec![0; 68];
    geometry
        .get_mut(..4)
        .ok_or("geometry marker")?
        .copy_from_slice(&2_u32.to_le_bytes());
    let vertices = triangles
        .checked_mul(3)
        .filter(|v| *v > 0)
        .ok_or("triangle count")?;
    for word in [1_u32, u32::from(vertices), u32::from(triangles), 3, 0, 1] {
        geometry.extend(word.to_le_bytes());
    }
    geometry.extend([1, 0, 0, 0]);
    geometry.extend(std::iter::repeat_n(0, usize::from(triangles) * 2));
    geometry.extend(std::iter::repeat_n(7, usize::from(triangles)));
    for index in 0..triangles {
        let z = f32::from(index) / f32::from(triangles);
        for value in [0.0, 0.0, z, 1.0, 0.0, z, 0.0, 1.0, z] {
            geometry.extend(value.to_le_bytes());
        }
    }
    for index in 0..vertices {
        geometry.extend(index.to_le_bytes());
    }
    let mut chunk = vec![0; 80];
    chunk
        .get_mut(40..44)
        .ok_or("table count")?
        .copy_from_slice(&2_u32.to_le_bytes());
    let node = u32::from(triangles > 1);
    for key in [node, 0xFFFF] {
        chunk.extend(u32::try_from(geometry.len())?.to_le_bytes());
        chunk.extend(key.to_le_bytes());
    }
    chunk.extend(&geometry);
    chunk.extend(geometry);
    Ok(chunk)
}
