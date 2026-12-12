// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_testkit::{ArchiveBuilder, TestEntry, TestModel};
use serde_json::{Value, json};

use super::{
    MODEL, TestResult, check_vertex_use, coordinate, listing, read_word, selected, submesh,
};

#[test]
fn model_summary_uses_first_indices_without_a_node_table() -> TestResult {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("Data.p4k");
    let bytes = TestModel::cube()
        .with_nodes(Vec::new())
        .single_file()
        .with_indices(vec![10, 11, 12, 0, 1, 2, 13, 14, 15, 0, 2, 3])
        .with_submeshes(vec![submesh(9, 0, 3, 3), submesh(9, 1, 9, 3)])
        .cgf();
    ArchiveBuilder::new()
        .entry(TestEntry::zstd(MODEL, bytes.clone()).encrypted())
        .write_to(&path)?;
    let report = listing(&path, Some(MODEL))?;
    assert_eq!(
        report.pointer("/lods/0/vertices"),
        Some(&json!(4)),
        "different authored node IDs share one retained vertex group"
    );
    assert_selection(&report, &bytes)
}

fn assert_selection(report: &Value, bytes: &[u8]) -> TestResult {
    let uses = selected(report, "/lods/0/vertices", MODEL, Some(true))?;
    let mut selections = Vec::new();
    let mut consumed = Vec::new();
    for usage in uses {
        let field = usage
            .pointer("/location/field")
            .and_then(Value::as_str)
            .ok_or("vertex input field")?;
        assert_ne!(field, "nodeId", "the synthesized root uses no node word");
        if field == "indexSelection" {
            selections.extend(index_selections(usage, bytes)?);
        }
        if let Some(words) = check_vertex_use(usage, field, bytes, 2)? {
            consumed.push(words);
        }
    }
    selections.sort_unstable();
    consumed.sort_unstable();
    assert_eq!(
        selections,
        [[3, 3], [9, 3]],
        "the physical first-index and count words select each submesh"
    );
    assert_eq!(
        consumed,
        [vec![0, 1, 2], vec![0, 2, 3]],
        "indices outside the selected ranges do not contribute"
    );
    Ok(())
}

fn index_selections(usage: &Value, bytes: &[u8]) -> TestResult<Vec<[u32; 2]>> {
    let coordinates = usage
        .pointer("/location/indices")
        .and_then(Value::as_array)
        .ok_or("index selection coordinates")?;
    let [_, start, end, stride, count] = coordinates.as_slice() else {
        return Err("index selection uses a physical word run".into());
    };
    let start = coordinate(start)?;
    let end = coordinate(end)?;
    if end.checked_sub(start) != Some(size_of::<[u32; 2]>()) {
        return Err("index selection contains two complete u32 words".into());
    }
    let stride = coordinate(stride)?;
    let count = coordinate(count)?;
    (0..count)
        .map(|occurrence| {
            let at = occurrence * stride;
            let words = bytes
                .get(start + at..end + at)
                .ok_or("original index selection bytes")?;
            let (first, count) = words.split_at_checked(4).ok_or("first-index word")?;
            Ok([read_word(first)?, read_word(count)?])
        })
        .collect()
}
