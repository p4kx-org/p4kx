// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::ops::Range;

use serde_json::{Value, json};

use super::assert_partial_origin;
use crate::model_item_origin_checks::uses;
use crate::support::TestResult;

pub(super) fn assert_triangles(reply: &Value, encrypted: bool) -> TestResult {
    let path = "items/0/triangles";
    assert_partial_origin(reply, path, encrypted)?;
    assert_eq!(
        reply.pointer("/items/0/triangles"),
        Some(&json!(12)),
        "the returned mesh has the twelve cube triangles",
    );
    let inputs = uses(reply, path)?;
    assert_eq!(inputs.len(), 2, "one use per original cube submesh");
    for position in 0..2 {
        let count = format!("items/0/submeshes/{position}/index_count");
        let original = uses(reply, &count)?;
        let [word] = original.as_slice() else {
            return Err("one original count word".into());
        };
        assert!(
            inputs.iter().any(|input| {
                input["role"] == "conversion"
                    && input["location"] == word["location"]
                    && input["source"] == word["source"]
            }),
            "the mesh count uses the current page's original word at {count}"
        );
    }
    Ok(())
}

pub(super) fn assert_vertices(
    reply: &Value,
    encrypted: bool,
    entry: &str,
    geometry: &[u8],
) -> TestResult {
    const PATH: &str = "items/0/vertices";
    assert_partial_origin(reply, PATH, encrypted)?;
    assert_eq!(
        reply.pointer("/items/0/vertices"),
        Some(&json!(24)),
        "the cube still has four vertices on each of its six faces"
    );
    let sources = reply
        .pointer("/provenance/sources")
        .and_then(Value::as_array)
        .ok_or("physical sources")?;
    let mut index_ranges = Vec::new();
    let mut header = false;
    let mut page_base = false;
    for site in uses(reply, PATH)? {
        let source = sources
            .iter()
            .find(|row| row.get("id") == site.get("source"))
            .ok_or("original geometry source")?;
        assert_eq!(
            source.pointer("/path/value").and_then(Value::as_str),
            Some(entry),
            "vertex counts use the selected page's physical geometry"
        );
        match site.pointer("/location/field").and_then(Value::as_str) {
            Some("indexStreamHeader") => {
                check_header(site, geometry)?;
                header = true;
            }
            Some("indexWords") => {
                assert_eq!(site["role"], "conversion", "authored indices");
                index_ranges.push(byte_range(site)?);
            }
            Some("vertexPageBase") => {
                check_page_bases(site, geometry)?;
                page_base = true;
            }
            _ => {}
        }
    }
    assert!(
        header && page_base,
        "the admitted width and page bases contribute"
    );
    check_indices(index_ranges, geometry)
}

fn check_header(site: &Value, geometry: &[u8]) -> TestResult {
    const IVO_INDEX_STREAM: u32 = 0xeecd_c168;
    assert_eq!(
        site["role"], "selector",
        "the index header chooses the layout"
    );
    let bytes = geometry
        .get(byte_range(site)?)
        .ok_or("index header bytes")?;
    let tag = bytes.get(..4).ok_or("header tag")?;
    let stride = bytes.get(4..8).ok_or("index stride")?;
    assert_eq!(
        u32::from_le_bytes(tag.try_into()?),
        IVO_INDEX_STREAM,
        "the selected source bytes are the index stream header"
    );
    assert_eq!(
        u32::from_le_bytes(stride.try_into()?),
        2,
        "the fixture's original index width is two bytes"
    );
    Ok(())
}

fn check_page_bases(site: &Value, geometry: &[u8]) -> TestResult {
    assert_eq!(
        site["role"], "conversion",
        "the page bases change vertex identity"
    );
    assert_eq!(
        site.pointer("/location/namespace").and_then(Value::as_str),
        Some("model-submesh-words"),
        "page base words come from original submesh records"
    );
    let [_, start, end, stride, count] = coordinates(site)? else {
        return Err("expected an original page-base run".into());
    };
    let (start, end) = (offset(start)?, offset(end)?);
    let stride = offset(stride)?;
    assert_eq!(end.checked_sub(start), Some(4), "each page base is a u32");
    assert_eq!(offset(count)?, 2, "both cube submeshes supply a page base");
    assert_eq!(stride, 48, "the two source records are consecutive");
    for shift in [0, stride] {
        let word = geometry
            .get(start + shift..end + shift)
            .ok_or("original page base")?;
        assert_eq!(
            u32::from_le_bytes(word.try_into()?),
            0,
            "both cube submeshes use page zero"
        );
    }
    Ok(())
}

fn check_indices(mut ranges: Vec<Range<usize>>, geometry: &[u8]) -> TestResult {
    ranges.sort_unstable_by_key(|range| range.start);
    let mut indices = Vec::new();
    for range in ranges {
        let bytes = geometry.get(range).ok_or("consumed index bytes")?;
        let (words, tail) = bytes.as_chunks::<2>();
        assert!(tail.is_empty(), "the receipt uses complete index words");
        for word in words {
            indices.push(u16::from_le_bytes(*word));
        }
    }
    let expected = (0_u16..6).flat_map(|face| [0, 1, 2, 0, 2, 3].map(|index| 4 * face + index));
    assert!(
        indices.iter().copied().eq(expected),
        "the receipt retains exactly the cube's 36 authored index words"
    );
    Ok(())
}

fn byte_range(site: &Value) -> TestResult<Range<usize>> {
    assert_eq!(
        site.pointer("/location/namespace").and_then(Value::as_str),
        Some("model-byte-range"),
        "index header and word stream are decoded file ranges"
    );
    let [start, end] = coordinates(site)? else {
        return Err("expected half-open index coordinates".into());
    };
    Ok(offset(start)?..offset(end)?)
}

fn coordinates(site: &Value) -> TestResult<&[Value]> {
    site.pointer("/location/indices")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .ok_or_else(|| "original index coordinates".into())
}

fn offset(value: &Value) -> TestResult<usize> {
    Ok(value.as_str().ok_or("decimal coordinate")?.parse()?)
}
