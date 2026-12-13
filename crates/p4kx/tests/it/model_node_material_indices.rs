// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_testkit::{TestChunkFile, TestCrchModel, TestModel};
use serde_json::json;

use super::{NODE_MESH_COMBO, Site, TestResult, archive_listing, assert_site, ivo_nodes, origin};

const NODE_RECORD: usize = 208;
const FIXED_EXTENT: usize = 64;
const OTHER_INDEX: u16 = 0xff01;

#[test]
fn model_info_keeps_each_original_node_material_index_occurrence() -> TestResult {
    let desired = [9, 3, 9];
    let (chunk, material) = replaced_materials(ivo_nodes(), 2, &desired)?;
    let file = TestChunkFile::ivo()
        .chunk(0x1111, 0, [0])
        .chunk(NODE_MESH_COMBO, 0, chunk);
    let offset = *file.offsets().get(1).ok_or("selected NMC chunk")?;
    let first = offset + material as u64;
    let report = archive_listing(file.bytes(), true)?;
    assert_eq!(
        report["node_material_indices"],
        json!(desired),
        "the exact list includes equal words in their original order",
    );
    let collection = "/node_material_indices";
    assert_site(
        &report,
        collection,
        Site {
            namespace: "cryEngineNodes",
            field: "materialIndices",
            role: "payload",
            indices: &[1, first, first + 6],
        },
        true,
    )?;
    for index in 0..desired.len() {
        let start = first + index as u64 * 2;
        assert_site(
            &report,
            &format!("{collection}/{index}"),
            Site {
                namespace: "cryEngineNodes",
                field: "materialIndex",
                role: "payload",
                indices: &[1, index as u64, start, start + 2],
            },
            true,
        )?;
    }
    assert_site(
        &report,
        "/node_material_indices/2",
        Site {
            namespace: "cryEngineNodes",
            field: "materialLayout",
            role: "selector",
            indices: &[1, offset + 12, offset + 20],
        },
        true,
    )
}

#[test]
fn empty_node_material_indices_use_only_the_applied_layout_selection() -> TestResult {
    let empty = TestModel::cube().with_nodes(Vec::new()).single_file();
    let (table, _) = replaced_materials(empty.nmc_chunk(), 0, &[9])?;
    let zero_nodes = empty.clone().with_chunk(NODE_MESH_COMBO, table).cgf();
    let absent = empty.cgf();
    let crch = TestCrchModel::cube().bytes();
    for bytes in [zero_nodes, absent, crch] {
        let report = archive_listing(bytes, true)?;
        let path = "/node_material_indices";
        assert_eq!(report["node_material_indices"], json!([]), "empty layout");
        let field = origin(&report, path)?;
        assert_eq!(
            field["sourceSetComplete"], true,
            "the selected empty branch is observed"
        );
        assert_eq!(
            field["containsEncryptedSource"], true,
            "the layout selector is encrypted"
        );
        let refs = field["sourceUsesRefs"]
            .as_array()
            .ok_or("layout selector references")?;
        let original = report["provenance"]["uses"]
            .as_array()
            .ok_or("original site rows")?;
        let mut selected = original
            .iter()
            .filter(|site| site.get("id").is_some_and(|id| refs.contains(id)));
        assert!(
            selected.clone().next().is_some(),
            "original selector retained"
        );
        assert!(
            selected.all(|site| site["role"] == "selector"),
            "unretained material words do not contribute"
        );
    }
    Ok(())
}

fn replaced_materials(
    mut chunk: Vec<u8>,
    nodes: usize,
    words: &[u16],
) -> Result<(Vec<u8>, usize), Box<dyn Error>> {
    let count = chunk.get_mut(16..20).ok_or("authored material count")?;
    let existing = usize::try_from(u32::from_le_bytes((&*count).try_into()?))?;
    count.copy_from_slice(&u32::try_from(words.len())?.to_le_bytes());
    chunk
        .get_mut(12..16)
        .ok_or("other index count")?
        .copy_from_slice(&1_u32.to_le_bytes());
    let start = FIXED_EXTENT + nodes * NODE_RECORD;
    let replaced = std::iter::once(OTHER_INDEX)
        .chain(words.iter().copied())
        .flat_map(u16::to_le_bytes);
    chunk.splice(start..start + existing * 2, replaced);
    Ok((chunk, start + 2))
}
