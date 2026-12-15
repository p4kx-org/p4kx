// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::io::Write;

use p4kx_model::{Influences, Lod, MAX_INFLUENCES, Mesh};
use rayon::iter::{IntoParallelRefIterator, ParallelIterator};

use crate::axes::to_y_up;
use crate::block_data::BlockData;
use crate::glb_options::GlbOptions;
use crate::materials::MaterialPlan;
use crate::morphs::{MorphLayout, MorphTarget};
use crate::skin::SET_LEN;
use crate::texture_plan::EncodedImage;

#[path = "layout_primitives.rs"]
mod primitives;

const ALIGNMENT: u64 = 4;
const BATCH: usize = 1 << 14;
const WINDOW: u64 = 32 << 20;

/// One block of the binary chunk at its offset.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Block<'m> {
    pub(crate) offset: u64,
    pub(crate) len: u64,
    pub(crate) data: BlockData<'m>,
}

/// The primitive of one submesh: its index block and material ID.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PrimitiveLayout {
    pub(crate) indices: usize,
    pub(crate) material_id: u16,
    pub(crate) model_submesh: usize,
    pub(crate) atlas_colour: Option<AtlasColour>,
    /// Whether the primitive carries the mesh's vertex colours as `COLOR_0`.
    pub(crate) colours: bool,
    pub(crate) stencil_uvs: bool,
}

/// Exact linear RGB bits distinguish primitives that sample different regions of one atlas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct AtlasColour([u32; 3]);

impl AtlasColour {
    pub(crate) fn new(rgb: [f32; 3]) -> Self {
        Self(rgb.map(f32::to_bits))
    }

    pub(crate) fn rgb(self) -> [f32; 3] {
        self.0.map(f32::from_bits)
    }
}

/// The material of a primitive and the UV binding available to its textures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct MaterialUse {
    pub(crate) id: u16,
    pub(crate) has_uvs: bool,
    pub(crate) atlas_colour: Option<AtlasColour>,
}

/// The blocks of one mesh and the bounds of its converted positions.
#[derive(Debug, Clone)]
pub(crate) struct MeshLayout {
    pub(crate) part: usize,
    pub(crate) node: usize,
    pub(crate) model_mesh: usize,
    pub(crate) positions: usize,
    pub(crate) normals: Option<usize>,
    pub(crate) uvs: Option<usize>,
    pub(crate) stencil_uvs: Option<usize>,
    pub(crate) tangents: Option<usize>,
    pub(crate) colours: Option<usize>,
    pub(crate) joints: Vec<usize>,
    pub(crate) weights: Vec<usize>,
    pub(crate) primitives: Vec<PrimitiveLayout>,
    pub(crate) morphs: Vec<MorphLayout>,
    pub(crate) min: [f32; 3],
    pub(crate) max: [f32; 3],
}

impl MeshLayout {
    pub(crate) const fn material_use(&self, primitive: &PrimitiveLayout) -> MaterialUse {
        MaterialUse {
            id: primitive.material_id,
            has_uvs: self.uvs.is_some(),
            atlas_colour: primitive.atlas_colour,
        }
    }
}

/// The skeleton a part is skinned to: its inverse bind matrices, and per mesh the influences to
/// write instead of the mesh's own.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Rigging<'m> {
    pub(crate) binds: Option<&'m [[f32; 16]]>,
    pub(crate) influences: Option<&'m [Vec<Influences>]>,
    pub(crate) morphs: &'m [MorphTarget],
}

/// The inverse bind matrices of a mesh's skeleton and the influences to write for the mesh.
type SkinSource<'m> = (Option<&'m [[f32; 16]]>, Option<&'m [Influences]>);

/// The place of one embedded image in the binary chunk.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ImageBlock {
    pub(crate) offset: u64,
    pub(crate) len: u64,
}

/// The binary chunk planned before anything is written: every block with its offset.
#[derive(Debug, Clone)]
pub(crate) struct Layout<'m> {
    pub(crate) blocks: Vec<Block<'m>>,
    pub(crate) meshes: Vec<MeshLayout>,
    pub(crate) images: Vec<ImageBlock>,
    pub(crate) inverse_binds: Option<usize>,
    pub(crate) len: u64,
    pub(crate) hidden_primitives: usize,
    pub(crate) max_influences: usize,
}

impl<'m> Layout<'m> {
    /// Creates a layout without blocks.
    pub(crate) const fn new() -> Self {
        Self {
            blocks: Vec::new(),
            meshes: Vec::new(),
            images: Vec::new(),
            inverse_binds: None,
            len: 0,
            hidden_primitives: 0,
            max_influences: MAX_INFLUENCES,
        }
    }

    /// Returns the layout writing at most `count` bones per vertex.
    pub(crate) const fn limited(mut self, count: usize) -> Self {
        self.max_influences = count;
        self
    }

    /// Plans the drawable meshes of `lod` with the vertex attributes selected by `options`.
    /// Skinned meshes use the inverse bind matrices and optional remapped weights of `rigging`.
    pub(crate) fn add_part(
        &mut self,
        part: usize,
        lod: &'m Lod,
        options: &GlbOptions,
        materials: &MaterialPlan<'_>,
        rigging: Rigging<'m>,
    ) {
        for (position, mesh) in lod.meshes.iter().enumerate() {
            let own = rigging
                .influences
                .and_then(|all| all.get(position))
                .map(Vec::as_slice);
            let before = self.meshes.len();
            self.plan_mesh(
                part,
                position,
                mesh,
                options,
                materials,
                (rigging.binds, own),
            );
            if position == 0 && self.meshes.len() > before {
                self.plan_morphs(mesh, rigging.morphs);
            }
        }
    }

    fn plan_skin(
        &mut self,
        mesh: &'m Mesh,
        binds: Option<&'m [[f32; 16]]>,
        remapped: Option<&'m [Influences]>,
    ) -> (Vec<usize>, Vec<usize>) {
        let influences = remapped
            .or(mesh.influences.as_deref())
            .filter(|influences| influences.len() == mesh.positions.len());
        let (Some(influences), Some(binds)) = (influences, binds) else {
            return (Vec::new(), Vec::new());
        };
        if self.inverse_binds.is_none() {
            self.inverse_binds = Some(self.push(BlockData::InverseBinds(binds)));
        }
        let limit = self.max_influences;
        let sets = if influences
            .iter()
            .any(|influences| influences.count().min(limit) > SET_LEN)
        {
            2
        } else {
            1
        };
        let mut joints = Vec::new();
        let mut weights = Vec::new();
        for set in 0..sets {
            joints.push(self.push(BlockData::Joints(influences, (set, limit))));
            weights.push(self.push(BlockData::Weights(influences, (set, limit))));
        }
        (joints, weights)
    }

    fn plan_mesh(
        &mut self,
        part: usize,
        model_mesh: usize,
        mesh: &'m Mesh,
        options: &GlbOptions,
        materials: &MaterialPlan<'_>,
        skin: SkinSource<'m>,
    ) {
        let (binds, remapped) = skin;
        let primitives = self.drawable_submeshes(mesh, materials, options);
        if primitives.is_empty() {
            return;
        }
        let (min, max) = bounds(&mesh.positions);
        let positions = self.push(BlockData::Positions(&mesh.positions));
        let normals = mesh
            .normals
            .as_ref()
            .filter(|normals| normals.len() == mesh.positions.len())
            .map(|normals| self.push(BlockData::Normals(normals)));
        let uvs =
            (mesh.uvs.len() == mesh.positions.len()).then(|| self.push(BlockData::Uvs(&mesh.uvs)));
        let tangents = mesh
            .tangents
            .as_ref()
            .filter(|tangents| tangents.len() == mesh.positions.len())
            .map(|tangents| self.push(BlockData::Tangents(tangents)));
        let stencil_uvs = mesh
            .second_uvs
            .as_deref()
            .filter(|_| primitives.iter().any(|drawn| drawn.stencil_uvs))
            .map(|coords| self.push(BlockData::Uvs(coords)));
        let colour_block = mesh
            .colours
            .as_ref()
            .filter(|colours| colours.len() == mesh.positions.len())
            .filter(|_| primitives.iter().any(|drawn| drawn.colours))
            .map(|colours| self.push(BlockData::Colours(colours)));
        let (joints, weights) = self.plan_skin(mesh, binds, remapped);
        let primitives = self.plan_primitives(&primitives, mesh.positions.len());
        self.meshes.push(MeshLayout {
            part,
            node: mesh.node,
            model_mesh,
            positions,
            normals,
            uvs,
            stencil_uvs,
            tangents,
            colours: colour_block,
            joints,
            weights,
            primitives,
            morphs: Vec::new(),
            min,
            max,
        });
    }

    pub(crate) fn push(&mut self, data: BlockData<'m>) -> usize {
        let len = data.len();
        self.blocks.push(Block {
            offset: self.len,
            len,
            data,
        });
        self.len = self.len.saturating_add(len.next_multiple_of(ALIGNMENT));
        self.blocks.len() - 1
    }

    /// Returns the material uses of the primitives of `part`, sorted, each once.
    pub(crate) fn part_materials(&self, part: usize) -> Vec<MaterialUse> {
        let mut uses: Vec<_> = self
            .meshes
            .iter()
            .filter(|mesh| mesh.part == part)
            .flat_map(|mesh| {
                mesh.primitives
                    .iter()
                    .map(move |primitive| mesh.material_use(primitive))
            })
            .collect();
        uses.sort_unstable();
        uses.dedup();
        uses
    }

    /// Plans an image block for each of the `lens` byte lengths, after every other block.
    pub(crate) fn push_images(&mut self, lens: impl IntoIterator<Item = u64>) {
        for len in lens {
            self.images.push(ImageBlock {
                offset: self.len,
                len,
            });
            self.len = self.len.saturating_add(len.next_multiple_of(ALIGNMENT));
        }
    }

    /// Writes every block with its padding to `out`, then the PNG bytes of `images` in the order
    /// of their blocks. Runs of small blocks are encoded in parallel, a window of at most
    /// [`WINDOW`] bytes at a time; a block alone in its window is streamed a batch of elements at
    /// a time through one reused buffer.
    pub(crate) fn write(
        &self,
        out: &mut impl Write,
        images: &[EncodedImage],
    ) -> std::io::Result<()> {
        let mut start = 0;
        while start < self.blocks.len() {
            let mut end = start;
            let mut bytes = 0_u64;
            while let Some(block) = self.blocks.get(end) {
                if end > start && bytes.saturating_add(block.len) > WINDOW {
                    break;
                }
                bytes = bytes.saturating_add(block.len);
                end += 1;
            }
            match self.blocks.get(start..end).unwrap_or_default() {
                [block] => block.stream(out)?,
                window => {
                    let encoded: Vec<Vec<u8>> = window.par_iter().map(Block::encoded).collect();
                    for bytes in &encoded {
                        out.write_all(bytes)?;
                    }
                }
            }
            start = end;
        }
        for (image, block) in images.iter().zip(&self.images) {
            out.write_all(&image.png)?;
            let padding = block.len.next_multiple_of(ALIGNMENT) - block.len;
            out.write_all(
                [0; 4]
                    .get(..usize::try_from(padding).unwrap_or(0))
                    .unwrap_or_default(),
            )?;
        }
        Ok(())
    }
}

impl Block<'_> {
    fn padding(&self) -> usize {
        usize::try_from(self.len.next_multiple_of(ALIGNMENT) - self.len).unwrap_or(0)
    }

    fn encoded(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(usize::try_from(self.len).unwrap_or(0) + 4);
        self.data.encode(&mut bytes);
        bytes.resize(bytes.len() + self.padding(), 0);
        bytes
    }

    fn stream(&self, out: &mut impl Write) -> std::io::Result<()> {
        let mut buffer = Vec::new();
        let count = self.data.count();
        for start in (0..count).step_by(BATCH) {
            buffer.clear();
            self.data
                .slice(start, (start + BATCH).min(count))
                .encode(&mut buffer);
            out.write_all(&buffer)?;
        }
        out.write_all([0; 4].get(..self.padding()).unwrap_or_default())
    }
}

fn bounds(positions: &[[f32; 3]]) -> ([f32; 3], [f32; 3]) {
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for &position in positions {
        for ((low, high), value) in min.iter_mut().zip(&mut max).zip(to_y_up(position)) {
            *low = low.min(value);
            *high = high.max(value);
        }
    }
    (min, max)
}
