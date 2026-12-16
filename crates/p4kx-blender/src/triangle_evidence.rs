// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::io;
use std::ops::Range;

use p4kx_extraction::{FieldOrigins, FieldPath, SourceUse, SourceUses};
use p4kx_gltf::MeshVertexMap;
use p4kx_model::MeshOrigin;

use crate::PackageWriteContext;

pub(crate) struct IndexCountOperand {
    pub(crate) mesh_origin: MeshOrigin,
    pub(crate) word: Range<u64>,
}

// The writer emits each source row contiguously, with one new index accessor per fragment.
struct RowCoverage {
    submesh: usize,
    last_accessor: Option<usize>,
    remaining: Option<u64>,
}

impl RowCoverage {
    fn new(submesh: usize, count: u32) -> Self {
        Self {
            submesh,
            last_accessor: None,
            remaining: Some(u64::from(count)),
        }
    }

    fn include(&mut self, submesh: usize, accessor: Option<usize>, count: u64) {
        self.remaining = match (self.remaining, accessor) {
            (Some(left), Some(index))
                if self.submesh == submesh
                    && self.last_accessor.is_none_or(|last| last < index)
                    && count != 0
                    && count.is_multiple_of(3) =>
            {
                left.checked_sub(count)
            }
            _ => None,
        };
        self.last_accessor = accessor;
    }

    const fn complete(&self) -> bool {
        matches!(self.remaining, Some(0))
    }
}

pub(crate) struct TriangleEvidence {
    triangles: u64,
}

impl TriangleEvidence {
    pub(crate) const fn new() -> Self {
        Self { triangles: 0 }
    }

    /// Counts emitted triangles and visits each fully represented source count once.
    pub(crate) fn observe(
        &mut self,
        mesh: &MeshVertexMap<'_>,
        context: &PackageWriteContext<'_>,
        mut record: impl FnMut(IndexCountOperand) -> io::Result<()>,
    ) -> io::Result<()> {
        let mut primitives = mesh.primitives().peekable();
        let mut pending = None;
        while let Some(primitive) = primitives.next() {
            context.check().map_err(io::Error::other)?;
            let count = primitive
                .index_count
                .ok_or_else(|| io::Error::other("emitted primitive has no index count"))?;
            self.triangles = self.triangles.checked_add(count / 3).ok_or_else(|| {
                io::Error::other("emitted triangle count exceeds its representation")
            })?;
            let (Some(mesh_origin), Some(source)) = (mesh.origin, primitive.original) else {
                continue;
            };
            let row = pending.get_or_insert_with(|| {
                RowCoverage::new(primitive.model_submesh, source.index_count())
            });
            row.include(primitive.model_submesh, primitive.index_accessor, count);
            if primitives
                .peek()
                .is_some_and(|next| next.original == Some(source))
            {
                continue;
            }
            if row.complete() {
                record(IndexCountOperand {
                    mesh_origin,
                    word: source.index_count_range(),
                })?;
            }
            pending = None;
        }
        Ok(())
    }

    pub(crate) fn verify(&self, written: usize) -> io::Result<()> {
        if usize::try_from(self.triangles).ok() != Some(written) {
            return Err(io::Error::other(
                "observed primitive counts disagree with the written triangle summary",
            ));
        }
        Ok(())
    }
}

/// Addresses the count at the package mesh slot using its known original operands.
pub(crate) fn append_field(
    slot: usize,
    fields: &mut FieldOrigins,
    sources: &SourceUses,
    contributions: &[SourceUse],
) -> io::Result<()> {
    let mut address = FieldPath::parse("/meshes").map_err(io::Error::other)?;
    address.push_index(slot).map_err(io::Error::other)?;
    address.push_field("triangles").map_err(io::Error::other)?;
    // Original model, level and visibility selection are outside this observation.
    let origin = sources.origin(contributions, false);
    fields.insert(address, origin).map_err(io::Error::other)
}

#[cfg(test)]
mod tests {
    use super::RowCoverage;

    #[test]
    fn one_source_count_survives_a_partition_into_unequal_draws() {
        let mut row = RowCoverage::new(4, 18);
        row.include(4, Some(7), 6);
        row.include(4, Some(8), 3);
        assert!(
            !row.complete(),
            "a partial row cannot supply the source count"
        );
        row.include(4, Some(9), 9);
        assert!(row.complete(), "all source indices are represented");
    }

    #[test]
    fn a_repeated_or_excess_draw_invalidates_the_entire_row() {
        let mut row = RowCoverage::new(2, 6);
        row.include(2, Some(5), 6);
        assert!(row.complete(), "an unsplit source row is complete");
        row.include(2, Some(6), 3);
        assert!(!row.complete(), "another draw exceeds the declared count");

        let mut repeated = RowCoverage::new(2, 6);
        repeated.include(2, Some(5), 3);
        repeated.include(2, Some(5), 3);
        assert!(
            !repeated.complete(),
            "one accessor cannot supply both halves"
        );
    }

    #[test]
    fn different_submeshes_cannot_pool_their_views_of_one_source() {
        let mut row = RowCoverage::new(1, 6);
        row.include(1, Some(3), 3);
        row.include(2, Some(4), 3);
        assert!(
            !row.complete(),
            "only a split of the same submesh qualifies"
        );
    }
}
