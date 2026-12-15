// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::model::Lod;

/// Matches the merge order of successful meshes, including those with no vertex colours.
pub(super) fn stream<'a>(levels: impl Iterator<Item = &'a Lod>, count: usize) -> Vec<[u8; 4]> {
    let mut stream = Vec::with_capacity(count);
    for mesh in levels.flat_map(|level| &level.meshes) {
        append(&mut stream, mesh.positions.len(), mesh.colours.as_deref());
    }
    debug_assert_eq!(stream.len(), count, "one tint per flattened vertex");
    stream
}

fn append(stream: &mut Vec<[u8; 4]>, count: usize, colours: Option<&[[u8; 4]]>) {
    if let Some(colours) = colours.filter(|colours| colours.len() == count) {
        stream.extend_from_slice(colours);
    } else {
        stream.resize(stream.len() + count, [u8::MAX; 4]);
    }
}

#[cfg(test)]
mod tests {
    use p4kx_extraction::model::MaterialLibrary;
    use p4kx_testkit::{TestMtl, TestMtlMaterial};

    use super::append;

    #[test]
    fn only_a_neutral_wear_material_uses_illum_vertex_rgb() {
        let paint = TestMtlMaterial::new("paint")
            .shader("Illum")
            .string_gen_mask("%NORMAL_MAP%VERTCOLORS")
            .diffuse([1.0; 3]);
        let wear = paint
            .clone()
            .texture("TexSlot1", r"textures\layers\Grunge\wear_diff.tif");
        let file = TestMtl::multi(&[
            wear.clone(),
            wear.clone().string_gen_mask("%VERTCOLORS%BLENDLAYER"),
            wear.clone().string_gen_mask("%NORMAL_MAP"),
            wear.clone().diffuse([0.3; 3]),
            wear.shader("Glass"),
            paint.texture("TexSlot1", "other/paint_diff.tif"),
        ]);
        let library = MaterialLibrary::parse("test", &file.cryxml()).expect("materials");
        for (index, material) in library.materials.iter().enumerate() {
            assert_eq!(
                material.uses_wear_vertex_colours(),
                index == 0,
                "slot {index}"
            );
            assert_eq!(
                material.reads_vertex_colours(),
                index == 0,
                "package slot {index}"
            );
        }
    }

    #[test]
    fn missing_streams_keep_the_other_mesh_indices_aligned() {
        let blue = [13, 18, 106, 255];
        let mut stream = Vec::new();
        append(&mut stream, 1, None);
        append(&mut stream, 2, Some(&[blue]));
        append(&mut stream, 1, Some(&[blue]));
        assert_eq!(stream, [[255; 4], [255; 4], [255; 4], blue]);
    }
}
