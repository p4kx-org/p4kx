// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Identity of a triangle range independent of vertex numbering.

use p4kx_model::Mesh;
use sha2::{Digest, Sha256};

use crate::axes;

/// Hashes indexed positions in glTF axes and primary UVs as little-endian floats.
pub(crate) fn fingerprint(mesh: &Mesh, indices: &[u32]) -> Option<[u8; 32]> {
    if mesh.non_finite_primary_uvs != 0 || mesh.positions.len() != mesh.uvs.len() {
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
