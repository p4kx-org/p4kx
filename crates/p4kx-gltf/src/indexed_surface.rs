// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Identity of a triangle range independent of vertex numbering.

use p4kx_model::Mesh;
use sha2::{Digest, Sha256};

use crate::axes;

/// Hashes indexed positions in glTF axes and primary UVs as little-endian floats.
pub(crate) fn fingerprint(mesh: &Mesh, indices: &[u32]) -> Option<[u8; 32]> {
    if !mesh.has_intact_primary_uvs(indices) {
        return None;
    }
    let mut hash = Sha256::new();
    for &index in indices {
        let vertex = usize::try_from(index).ok()?;
        let position = axes::to_y_up(*mesh.positions.get(vertex)?);
        let uv = *mesh.uvs.get(vertex)?;
        for component in position.into_iter().chain(uv) {
            hash.update(component.to_le_bytes());
        }
    }
    Some(hash.finalize().into())
}

#[cfg(test)]
mod tests {
    use std::error::Error;

    use p4kx_chunks::ChunkFile;
    use p4kx_model::{CompanionError, CompanionPath, Model};
    use p4kx_testkit::TestModel;

    #[test]
    fn only_a_range_using_the_repaired_vertex_loses_its_fingerprint() -> Result<(), Box<dyn Error>>
    {
        let cube = TestModel::cube().with_uv(0, [f32::NAN, 0.0]).single_file();
        let file = ChunkFile::parse(cube.cgf())?;
        let mut absent =
            |_: CompanionPath<'_>| -> Result<Option<Vec<u8>>, CompanionError> { Ok(None) };
        let model = Model::read("cube.cgf", &file, &mut absent)?;
        let mesh = model
            .lods
            .first()
            .and_then(|lod| lod.meshes.first())
            .ok_or("missing cube mesh")?;
        let [caps, sides] = mesh.submeshes.as_slice() else {
            return Err("missing cube ranges".into());
        };
        let caps = mesh.submesh_indices(caps).ok_or("missing caps")?;
        let sides = mesh.submesh_indices(sides).ok_or("missing sides")?;
        assert!(super::fingerprint(mesh, caps).is_none());
        assert!(super::fingerprint(mesh, sides).is_some());
        Ok(())
    }
}
