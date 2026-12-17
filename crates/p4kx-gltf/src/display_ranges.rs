// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Triangle ranges shared by the viewer and the glTF material layout.

use p4kx_model::{Lod, MaterialLibrary, Mesh, Submesh};

use crate::indexed_surface;

const EXPEDITION: &str = "objects/spaceships/ships/anvl/pisces/anvl_pisces_ext_xl";
const PAINT: u16 = 40;
const TILE: u16 = 47;
const PAINT_TRIANGLES: usize = 1352;

// Indexed positions and primary UVs of the LOD1 secondary paint range.
const SIDE_PAINT: [u8; 32] = [
    0x29, 0xc9, 0xd8, 0xc2, 0x8a, 0x48, 0xf0, 0x40, 0xe2, 0xbc, 0x31, 0x30, 0x0f, 0x98, 0xfc, 0x7f,
    0x4c, 0xeb, 0x2c, 0x74, 0x61, 0x79, 0x99, 0xe0, 0xc0, 0x3b, 0xbe, 0x43, 0x5a, 0x5e, 0x3e, 0x04,
];

// The two tile islands match LOD0 and LOD2. Each has a separate closing triangle.
const TILE_RUNS: [std::ops::Range<usize>; 4] = [632..663, 1308..1339, 1348..1349, 1350..1351];

fn expedition(library: &MaterialLibrary) -> bool {
    let opaque = |id, name: &str| {
        !library.is_empty_slot(id)
            && library.material(id).is_some_and(|material| {
                material.name.eq_ignore_ascii_case(name)
                    && material.shader.eq_ignore_ascii_case("HardSurface")
                    && !material.hidden()
                    && material.palette.is_none()
                    && material.opacity.to_bits() == 1.0_f32.to_bits()
                    && material.alpha_test == 0.0
            })
    };
    !library.single
        && opaque(PAINT, "HS_Panel_LF_Paint_Secondary_b")
        && opaque(TILE, "HS_Panel_Tile_Paint_Dark_B")
        && p4kx_model::material_library_path(&library.path)
            .is_some_and(|path| path.eq_ignore_ascii_case(EXPEDITION))
}

fn side_paint(level: &Lod) -> Option<&Submesh> {
    let mut candidates = level
        .meshes
        .iter()
        .filter(|mesh| {
            mesh.submeshes
                .iter()
                .any(|range| range.material_id == TILE && mesh.submesh_indices(range).is_some())
        })
        .flat_map(|mesh| {
            mesh.submeshes
                .iter()
                .filter(|range| {
                    range.material_id == PAINT && range.index_count == PAINT_TRIANGLES * 3
                })
                .map(move |range| (mesh, range))
        });
    let (Some((mesh, range)), None) = (candidates.next(), candidates.next()) else {
        return None;
    };
    let indices = mesh.submesh_indices(range)?;
    (indexed_surface::fingerprint(mesh, indices)? == SIDE_PAINT).then_some(range)
}

/// A material partition of one detail level that preserves source submesh ordinals.
#[derive(Clone, Copy, Debug, Default)]
pub struct DisplayRanges<'level> {
    paint: Option<&'level Submesh>,
}

impl<'level> DisplayRanges<'level> {
    /// Selects the triangle ranges for this particular library and level.
    #[must_use]
    pub fn new(library: Option<&MaterialLibrary>, level: &'level Lod) -> Self {
        if level.level == 1 && library.is_some_and(expedition) {
            Self {
                paint: side_paint(level),
            }
        } else {
            Self::default()
        }
    }

    /// Returns the raw material ID and the additional display ID used by part of its range.
    #[must_use]
    pub fn shared_material(self) -> Option<(u16, u16)> {
        self.paint.map(|_| (PAINT, TILE))
    }

    /// Yields each source ordinal and its contiguous draw ranges for a mesh of this level.
    pub fn for_mesh(self, mesh: &Mesh) -> impl Iterator<Item = (usize, Submesh)> {
        mesh.submeshes
            .iter()
            .enumerate()
            .flat_map(move |(ordinal, range)| {
                let split = self.paint.is_some_and(|paint| std::ptr::eq(paint, range));
                let cuts = if split { &TILE_RUNS[..] } else { &[] };
                cuts.iter()
                    .flat_map(|run| [(run.start * 3, PAINT), (run.end * 3, TILE)])
                    .chain(std::iter::once((range.index_count, range.material_id)))
                    .scan(0, move |start, (end, material)| {
                        let mut draw = *range;
                        draw.first_index += *start;
                        draw.index_count = end - *start;
                        draw.material_id = material;
                        *start = end;
                        Some((ordinal, draw))
                    })
            })
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error;

    use p4kx_chunks::ChunkFile;
    use p4kx_model::{CompanionError, CompanionPath, Model};
    use p4kx_testkit::TestModel;

    use super::{DisplayRanges, PAINT, PAINT_TRIANGLES, TILE};

    #[test]
    fn only_the_bound_range_is_split_in_source_order() -> Result<(), Box<dyn Error>> {
        let file = ChunkFile::parse(TestModel::cube().single_file().cgf())?;
        let mut absent =
            |_: CompanionPath<'_>| -> Result<Option<Vec<u8>>, CompanionError> { Ok(None) };
        let mut model = Model::read("panels", &file, &mut absent)?;
        let mesh = model
            .lods
            .first_mut()
            .and_then(|lod| lod.meshes.first_mut())
            .ok_or("mesh")?;
        let [caps, sides] = mesh.submeshes.as_mut_slice() else {
            return Err("cube ranges".into());
        };
        caps.material_id = TILE;
        sides.material_id = PAINT;
        sides.index_count = PAINT_TRIANGLES * 3;
        let end = sides.first_index + sides.index_count;
        mesh.indices.resize(end, 0);
        let plan = DisplayRanges {
            paint: mesh.submeshes.last(),
        };
        let mut cursor = 0;
        let mut tile_faces = 0;
        for (ordinal, range) in plan.for_mesh(mesh) {
            assert_eq!(range.first_index, cursor, "no gaps or repeated triangles");
            assert_eq!(ordinal, usize::from(cursor > 0), "original submesh ordinal");
            if ordinal == 1 && range.material_id == TILE {
                tile_faces += range.index_count / 3;
            }
            cursor += range.index_count;
        }
        assert_eq!(
            tile_faces, 64,
            "both islands including the closing triangles"
        );
        assert_eq!(cursor, end, "all indices emitted");
        let other = mesh.clone();
        assert!(
            plan.for_mesh(&other)
                .eq(other.submeshes.iter().copied().enumerate()),
            "an unrelated mesh can share the node and material IDs"
        );
        Ok(())
    }
}
