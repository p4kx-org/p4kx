// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::ops::Range;

use p4kx_chunks::{ChunkFile, ivo};

use crate::hierarchy::find_cycle;
use crate::model_node_coordinates::MatrixRead;
use crate::nmc_frames::{NmcFrame, NmcFrameField, NmcFrames};
use crate::nmc_layout::{NmcLayout, name_line};
use crate::nmc_properties;
use crate::{
    CorruptChunk, ModelFile, ModelNodePropertySource, ModelNodeSelection, ModelNodeSource,
    ModelNodeSources, Node, Transform,
};

const ROOT: u16 = 0xFFFF;
const EPSILON: f32 = 1e-5;

/// The contents of a `NodeMeshCombo` chunk the model reads.
#[derive(Debug)]
pub(crate) struct Nmc<'a> {
    pub(crate) frames: Option<NmcFrames<'a>>,
    pub(crate) nodes: Vec<Node>,
    pub(crate) material_indices: Vec<u16>,
}

pub(crate) struct NodeDecodeError {
    pub(crate) index: usize,
    pub(crate) source: CorruptChunk,
}

pub(crate) fn read_file_nodes<'a, B: AsRef<[u8]>>(
    file: &'a ChunkFile<B>,
    read: &mut Vec<(ModelFile, usize)>,
    mut sources: Option<&mut ModelNodeSources>,
) -> Result<Option<Nmc<'a>>, NodeDecodeError> {
    let selected = file.chunks_of(ivo::NODE_MESH_COMBO).next();
    if let Some(sources) = sources.as_mut() {
        sources.set_selection(ModelNodeSelection::ivo(
            file,
            selected.map(|(index, chunk)| (index, chunk.offset())),
        ));
    }
    let Some((index, chunk)) = selected else {
        return Ok(None);
    };
    read.push((ModelFile::Model, index));
    let data = file.chunk_data(index).unwrap_or_default();
    let sources = sources.map(|nodes| NodeMeshSources::new(nodes, index, chunk.offset()));
    let nodes = read_nodes(data, sources, NmcFrames::supports(chunk))
        .map_err(|source| NodeDecodeError { index, source })?;
    Ok((!nodes.nodes.is_empty()).then_some(nodes))
}

/// Reads the NMC node hierarchy and its material, name and property tables.
fn read_nodes<'a>(
    data: &'a [u8],
    mut sources: Option<NodeMeshSources<'_>>,
    measured_layout: bool,
) -> Result<Nmc<'a>, CorruptChunk> {
    let layout = NmcLayout::read(data)?;
    let material_indices = layout
        .material_bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&pair| u16::from_le_bytes(pair))
        .collect();
    if let Some(sources) = sources.as_mut() {
        sources.start(&layout);
    }
    let nodes = read_rows(layout.frames, layout.names, layout.properties, sources)?;
    let parents: Vec<Option<usize>> = nodes.iter().map(|node| node.parent).collect();
    if let Some(node) = find_cycle(&parents) {
        return Err(CorruptChunk::ParentCycle(node));
    }
    Ok(Nmc {
        frames: measured_layout.then_some(layout.frames),
        nodes,
        material_indices,
    })
}

fn read_rows(
    frames: NmcFrames<'_>,
    name_bytes: &[u8],
    property_bytes: &[u8],
    mut sources: Option<NodeMeshSources<'_>>,
) -> Result<Vec<Node>, CorruptChunk> {
    let count = frames.len();
    let mut names = name_bytes.split(|&byte| byte == 0);
    let mut properties = property_bytes.split(|&byte| byte == 0);

    let mut nodes = Vec::with_capacity(count);
    for frame in frames.frames() {
        let mut record = read_record(frame, count)?;
        let name = names.next();
        let line = name.map(name_line);
        let entry = properties.next();
        record.node.name = line.map_or_else(String::new, |bytes| {
            String::from_utf8_lossy(bytes).into_owned()
        });
        let props = nmc_properties::read_entry(entry, sources.as_ref().map(|s| s.properties.start));
        record.node.properties = props.values;
        if let Some(sources) = sources.as_mut() {
            sources.record(
                frame,
                &record,
                NodeStrings {
                    name: name.map(<[u8]>::len),
                    line: line.map(<[u8]>::len),
                    property: entry.map(<[u8]>::len),
                },
                props.sites,
            );
        }
        nodes.push(record.node);
    }
    Ok(nodes)
}

struct Record {
    node: Node,
    matrix_read: MatrixRead,
    scale_read: bool,
}

fn read_record(frame: NmcFrame<'_>, count: usize) -> Result<Record, CorruptChunk> {
    let index = frame.ordinal();
    let rows = frame.local_matrix_bits().map(|row| row.map(f32::from_bits));
    let scale = frame.scale_bits().map(f32::from_bits);
    let parent = frame.parent_word();
    let geometry_type = frame.geometry_type();
    if rows.iter().flatten().any(|value| !value.is_finite()) {
        return Err(CorruptChunk::NonFinite("node transform"));
    }
    if scale.iter().any(|value| !value.is_finite()) {
        return Err(CorruptChunk::NonFinite("node scale"));
    }
    let (transform, matrix_read) = if rows.iter().flatten().all(|value| value.abs() < EPSILON) {
        (Transform::IDENTITY, MatrixRead::Identity)
    } else {
        (Transform { rows }, MatrixRead::Rows)
    };
    let parent = match parent {
        ROOT => None,
        parent if usize::from(parent) < count => Some(usize::from(parent)),
        parent => {
            return Err(CorruptChunk::ParentRange {
                node: index,
                parent,
                nodes: count,
            });
        }
    };
    let mut node = Node::new(String::new(), parent, transform);
    let scale_read = scale.iter().any(|value| value.abs() >= EPSILON);
    if scale_read {
        node.scale = scale;
    }
    node.geometry_type = Some(geometry_type);
    Ok(Record {
        node,
        matrix_read,
        scale_read,
    })
}

#[derive(Clone, Copy)]
struct NodeStrings {
    name: Option<usize>,
    line: Option<usize>,
    property: Option<usize>,
}

struct NodeMeshSources<'a> {
    nodes: &'a mut ModelNodeSources,
    chunk: usize,
    base: u64,
    names: Range<u64>,
    properties: Range<u64>,
}

impl<'a> NodeMeshSources<'a> {
    const fn new(nodes: &'a mut ModelNodeSources, chunk: usize, base: u64) -> Self {
        Self {
            nodes,
            chunk,
            base,
            names: 0..0,
            properties: 0..0,
        }
    }

    const fn start(&mut self, layout: &NmcLayout<'_>) {
        let names = layout.names_range();
        self.names = self.base + names.start..self.base + names.end;
        let properties = layout.properties_range();
        self.properties = self.base + properties.start..self.base + properties.end;
        if !layout.frames.is_empty() {
            let material = layout.material_range();
            self.nodes
                .set_material_indices(self.base + material.start..self.base + material.end);
        }
    }

    fn record(
        &mut self,
        frame: NmcFrame<'_>,
        record: &Record,
        strings: NodeStrings,
        property_rows: Vec<ModelNodePropertySource>,
    ) {
        let range = |field| {
            let span = frame.range(field);
            self.base + span.start..self.base + span.end
        };
        let name = text_extent(&self.names, strings.line);
        if let Some(extent) = text_extent(&self.names, strings.name) {
            self.names.start = extent.end;
        }
        let properties = text_extent(&self.properties, strings.property);
        if let Some(extent) = &properties {
            self.properties.start = extent.end;
        }
        self.nodes.push(ModelNodeSource {
            chunk: self.chunk,
            name,
            parent: range(NmcFrameField::Parent),
            matrix: range(NmcFrameField::LocalMatrix),
            table: None,
            matrix_read: record.matrix_read,
            scale: Some(range(NmcFrameField::Scale)),
            scale_read: record.scale_read,
            geometry_type: Some(range(NmcFrameField::GeometryType)),
            properties,
            property_rows,
        });
    }
}

fn text_extent(table: &Range<u64>, length: Option<usize>) -> Option<Range<u64>> {
    let end = table.start + length? as u64;
    let with_separator = (end + 1).min(table.end);
    (with_separator > table.start).then_some(table.start..with_separator)
}
