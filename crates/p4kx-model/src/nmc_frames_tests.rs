// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_chunks::{ChunkFile, ivo};
use p4kx_testkit::TestChunkFile;

use super::{NmcFrameField, NmcFrames};
use crate::{CorruptChunk, ModelNodeSources, NmcNodeTables};

const HEADER: usize = 32;
const STRIDE: usize = 208;

#[test]
fn nmc_frames_retain_original_ids_raw_words_and_filtered_helpers()
-> Result<(), Box<dyn std::error::Error>> {
    let source = fixture()?;
    let parsed = NmcFrames::read(&source)?;
    let helper = parsed.frame(0).ok_or("helper row must be retained")?;
    assert_eq!(parsed.len(), 3, "all physical records remain");
    assert_eq!(
        helper.ordinal(),
        0,
        "physical source identity is its ordered row"
    );
    assert_eq!(
        helper.stored_id(),
        1024,
        "stored ID remains distinct from source ordinal"
    );
    assert_eq!(
        helper.parent_word(),
        2,
        "forward parent occurrence is preserved"
    );
    assert_eq!(helper.geometry_type(), 3, "helper row is not filtered");
    assert_eq!(
        helper.scale_bits().first(),
        Some(&3.5_f32.to_bits()),
        "source scale stays separate"
    );
    assert_eq!(
        helper
            .local_matrix_bits()
            .first()
            .and_then(|row| row.first()),
        Some(&2.0_f32.to_bits()),
        "matrix retains exact words"
    );
    assert_eq!(
        helper
            .companion_matrix_bits()
            .first()
            .and_then(|row| row.first()),
        Some(&(-0.0_f32).to_bits()),
        "companion bits are never normalized"
    );
    assert_eq!(
        helper.range(NmcFrameField::StoredId),
        172..176,
        "original byte range"
    );
    assert!(
        NmcFrames::read(source.get(..source.len() - 1).ok_or("truncated fixture")?).is_err(),
        "a partial fixed-width row cannot be complete"
    );
    Ok(())
}

fn fixture() -> Result<[u8; HEADER + 3 * STRIDE], Box<dyn std::error::Error>> {
    let mut source = [0; HEADER + 3 * STRIDE];
    source
        .get_mut(4..8)
        .ok_or("count")?
        .copy_from_slice(&3_u32.to_le_bytes());
    let mut row = |index, within, input: &[u8]| {
        let at = HEADER + index * STRIDE + within;
        source
            .get_mut(at..at + input.len())
            .ok_or("fixture row")?
            .copy_from_slice(input);
        Ok::<(), &'static str>(())
    };
    row(0, 140, &1024_u32.to_le_bytes())?;
    row(0, 148, &2_u16.to_le_bytes())?;
    row(0, 150, &3_u16.to_le_bytes())?;
    row(0, 32, &(-0.0_f32).to_bits().to_le_bytes())?;
    row(0, 80, &2.0_f32.to_bits().to_le_bytes())?;
    row(0, 128, &3.5_f32.to_bits().to_le_bytes())?;
    row(2, 148, &u16::MAX.to_le_bytes())?;
    Ok(source)
}

fn named_fixture(padded: bool) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let mut bytes = fixture()?.to_vec();
    bytes.extend_from_slice(&[0; 32]);
    if !padded {
        bytes.drain(32..64);
    }
    let names = b"head\nextra\0\0root\0";
    let properties = b"class=AnimatedJoint\r\nlong=abcdefghijklmnopqrstuvwxyz\r\n\0\0\0";
    for (at, value) in [(12, 1), (16, 1), (20, names.len()), (24, properties.len())] {
        bytes
            .get_mut(at..at + 4)
            .ok_or("length")?
            .copy_from_slice(&u32::try_from(value)?.to_le_bytes());
    }
    bytes.extend_from_slice(&7_u16.to_le_bytes());
    bytes.extend_from_slice(&9_u16.to_le_bytes());
    bytes.extend_from_slice(names);
    bytes.extend_from_slice(properties);
    Ok(bytes)
}

#[test]
fn both_node_layouts_agree_on_frames_tables_and_model_sources()
-> Result<(), Box<dyn std::error::Error>> {
    for (padded, shift) in [(false, 0_u64), (true, 32)] {
        let mut bytes = named_fixture(padded)?;
        bytes.extend_from_slice(&[0; 3]);
        let raw = NmcFrames::read(&bytes)?.frame(0).ok_or("first frame")?;
        let tables = NmcNodeTables::read(&bytes)?;
        let frame = tables.frames().frames().next().ok_or("first frame")?;
        for first in [raw, frame] {
            assert_eq!(first.stored_id(), 1024, "stored identifier");
            assert_eq!(first.parent_word(), 2, "forward parent");
            assert!(first.is_helper(), "helper geometry");
            assert_eq!(
                first.range(NmcFrameField::StoredId),
                140 + shift..144 + shift,
                "stored ID range"
            );
            assert_eq!(
                first
                    .companion_matrix_bits()
                    .first()
                    .and_then(|row| row.first()),
                Some(&(-0.0_f32).to_bits()),
                "signed zero companion"
            );
        }
        assert!(tables.material_indices().eq([9]), "material table");
        assert_eq!(tables.names_range().start, 660 + shift, "name table offset");
        let file = ChunkFile::parse(
            TestChunkFile::ivo()
                .chunk(ivo::NODE_MESH_COMBO.id(), 0x900, bytes)
                .bytes(),
        )?;
        let base = file.chunks().first().ok_or("node chunk")?.offset() + shift;
        let mut sources = ModelNodeSources::default();
        let model = crate::nmc::read_file_nodes(&file, &mut Vec::new(), Some(&mut sources))
            .map_err(|error| error.source)?
            .ok_or("nodes")?;
        let first = model.nodes.first().ok_or("first node")?;
        assert_eq!(first.name, "head", "first line of name");
        assert!(
            first
                .properties
                .iter()
                .any(|(key, value)| key == "class" && value == "AnimatedJoint"),
            "node properties follow names"
        );
        assert_eq!(first.parent, Some(2), "decoded parent");
        assert_eq!(first.scale.first(), Some(&3.5), "decoded scale");
        assert_eq!(model.material_indices, [9], "decoded material");
        let source = sources.node(0).ok_or("node spans")?;
        assert_eq!(source.matrix(), base + 80..base + 128, "matrix range");
        assert_eq!(source.parent(), base + 148..base + 150, "parent range");
        assert_eq!(
            source.name(),
            Some(base + 660..base + 665),
            "first name range"
        );
    }
    Ok(())
}

#[test]
fn node_layout_keeps_the_padded_default_when_both_extents_fit()
-> Result<(), Box<dyn std::error::Error>> {
    let mut bytes = named_fixture(false)?;
    bytes.extend_from_slice(&[0; 31]);
    assert_eq!(
        NmcNodeTables::read(&bytes)?.names_range().start,
        660,
        "only the short layout fits"
    );
    bytes.push(0);
    assert_eq!(
        NmcNodeTables::read(&bytes)?.names_range().start,
        692,
        "both extents fit"
    );
    Ok(())
}

#[test]
fn clipped_properties_and_ambiguous_names_keep_padded_offsets()
-> Result<(), Box<dyn std::error::Error>> {
    for terminator in [0, b'x'] {
        let mut bytes = named_fixture(true)?;
        bytes.copy_within(692..709, 660);
        *bytes.get_mut(708).ok_or("last name byte")? = terminator;
        bytes.truncate(bytes.len() - 12);
        let tables = NmcNodeTables::read(&bytes)?;
        assert_eq!(tables.names_range().start, 692, "padded name table");
        assert_eq!(
            tables.frames().frame(0).ok_or("first")?.stored_id(),
            1024,
            "padded frame"
        );
        let name = tables
            .nodes()
            .last()
            .and_then(|node| node.name())
            .ok_or("last name")?;
        assert_eq!(name.terminated(), terminator == 0, "name boundary");
        assert_eq!(
            tables.properties_range().end - tables.properties_range().start + 12,
            u64::from(tables.declared_property_bytes()),
            "property shortfall"
        );
    }
    Ok(())
}

#[test]
fn unseparated_property_text_is_not_a_second_name_table() -> Result<(), Box<dyn std::error::Error>>
{
    let name = b"root\0";
    let properties = b"class=AnimatedJoint\r\nlong=abcdefghijklmnopqrstuvwxyz\0";
    let mut bytes = vec![0; HEADER + STRIDE];
    for (at, value) in [(4, 1), (20, name.len()), (24, properties.len())] {
        bytes
            .get_mut(at..at + 4)
            .ok_or("length")?
            .copy_from_slice(&u32::try_from(value)?.to_le_bytes());
    }
    bytes.extend_from_slice(name);
    bytes.extend_from_slice(properties);
    let tables = NmcNodeTables::read(&bytes)?;
    assert_eq!(
        tables.names_range().start,
        u64::try_from(HEADER + STRIDE)?,
        "compact name table"
    );
    Ok(())
}

#[test]
fn invalid_parent_remains_raw_and_fails_model_in_both_node_layouts()
-> Result<(), Box<dyn std::error::Error>> {
    for (padded, at) in [(false, 148), (true, 180)] {
        let mut bytes = named_fixture(padded)?;
        bytes
            .get_mut(at..at + 2)
            .ok_or("parent")?
            .copy_from_slice(&9_u16.to_le_bytes());
        assert_eq!(
            NmcFrames::read(&bytes)?
                .frame(0)
                .ok_or("first")?
                .parent_word(),
            9,
            "raw parent remains available"
        );
        let file = ChunkFile::parse(
            TestChunkFile::ivo()
                .chunk(ivo::NODE_MESH_COMBO.id(), 0x900, bytes)
                .bytes(),
        )?;
        let result =
            crate::nmc::read_file_nodes(&file, &mut Vec::new(), None).map_err(|error| error.source);
        assert!(
            matches!(
                result,
                Err(CorruptChunk::ParentRange {
                    node: 0,
                    parent: 9,
                    nodes: 3
                })
            ),
            "invalid parent rejected"
        );
    }
    Ok(())
}
