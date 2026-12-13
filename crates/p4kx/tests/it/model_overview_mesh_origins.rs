// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;
use std::fs;
use std::path::Path;

use p4kx_testkit::{
    ArchiveBuilder, TestCrchModel, TestEntry, TestModel, TestSubmesh, p4kx, test_key,
};
use serde_json::{Value, json};

#[path = "model_overview_geometry_origins.rs"]
mod geometry_origins;
#[path = "model_overview_mesh_origins_no_nodes.rs"]
mod no_nodes;

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

const MODEL: &str = "Data/Objects/Test/cube.cgf";
const BASE: &str = "Data/Objects/Test/cube.cgfm";
const LOD_MODEL: &str = "Data/Objects/Test/cube_lod1.cgf";
const LOD: &str = "Data/Objects/Test/cube_lod1.cgfm";

#[test]
fn model_summary_binds_each_material_and_only_the_consumed_index_words() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Data.p4k");
    let later = TestModel::cube()
        .with_wide_indices()
        .with_indices(vec![5, 5, 8, 20, 21, 22])
        .with_submeshes(vec![TestSubmesh {
            first_vertex: 4,
            ..submesh(3, 0, 0, 3)
        }]);
    let model = TestModel::cube()
        .with_indices(vec![0, 1, 2, 13, 14, 15, 1, 1, 2])
        .with_submeshes(vec![
            submesh(9, 0, 0, 3),
            submesh(9, 1, 6, 3),
            submesh(4, 1, 9, 0),
        ])
        .with_lod(later);
    let base = model.cgfm();
    let lod = model.lod_cgfm(1).ok_or("LOD geometry")?;
    ArchiveBuilder::new()
        .entry(TestEntry::zstd(MODEL, model.cgf()))
        .entry(TestEntry::zstd(BASE, base.clone()))
        .entry(TestEntry::zstd(
            LOD_MODEL,
            model.lod_cgf(1).ok_or("LOD model")?,
        ))
        .entry(TestEntry::zstd(LOD, lod.clone()).encrypted())
        .write_to(&path)?;
    let report = listing(&path, Some(MODEL))?;
    assert_eq!(
        report["material_ids"],
        json!([3, 9]),
        "same ordered distinct IDs"
    );
    let encrypted = Geometry {
        path: LOD,
        bytes: &lod,
        encrypted: Some(true),
    };
    assert_material(&report, "/material_ids/0", &encrypted, 3, 1)?;
    let clear = Geometry {
        path: BASE,
        bytes: &base,
        encrypted: None,
    };
    assert_material(&report, "/material_ids/1", &clear, 9, 2)?;
    assert_vertices(
        &report,
        "/lods/0/vertices",
        &clear,
        5,
        &[[0, 1, 2], [1, 1, 2]],
        2,
    )?;
    assert_vertices(&report, "/lods/1/vertices", &encrypted, 2, &[[5, 5, 8]], 4)?;
    Ok(())
}

#[test]
fn model_summary_records_generated_crch_material_and_its_original_vertex_count() -> TestResult {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("Data.p4k");
    let bytes = TestCrchModel::cube().bytes();
    ArchiveBuilder::new()
        .entry(TestEntry::zstd(MODEL, bytes.clone()).encrypted())
        .write_to(&path)?;
    let report = listing(&path, Some(MODEL))?;
    assert_eq!(report["material_ids"], json!([0]), "generated material ID");
    let material = selected(&report, "/material_ids/0", MODEL, Some(true))?;
    assert!(
        material.iter().any(|usage| usage["role"] == "selector"
            && usage.pointer("/location/field").and_then(Value::as_str) == Some("signature")),
        "CrCh layout determines the generated material ID"
    );
    let vertices = selected(&report, "/lods/0/vertices", MODEL, Some(true))?;
    let count = vertices
        .iter()
        .find(|usage| {
            usage["role"] == "conversion"
                && usage.pointer("/location/field").and_then(Value::as_str) == Some("vertexCount")
        })
        .ok_or("CrCh physical vertex count")?;
    assert_eq!(
        report["lods"][0]["vertices"],
        json!(read_word(
            bytes.get(range(count)?).ok_or("stored CrCh count")?
        )?),
        "the CrCh count comes from the admitted primitive"
    );
    Ok(())
}

#[test]
fn model_summary_keeps_loose_mesh_sources_unknown() -> TestResult {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("cube.cgf");
    let model = TestModel::cube();
    fs::write(&path, model.cgf())?;
    fs::write(directory.path().join("cube.cgfm"), model.cgfm())?;
    let report = listing(&path, None)?;
    for path in ["/material_ids/0", "/lods/0/vertices"] {
        assert_eq!(
            report["fieldOrigins"].get(path),
            Some(
                &json!({"containsEncryptedSource":null,"sourceSetComplete":false,"sourceUsesRefs":[]})
            ),
            "loose bytes have no original Archive binding at {path}"
        );
    }
    Ok(())
}

const fn submesh(material_id: u16, node: u16, first_index: u32, index_count: u32) -> TestSubmesh {
    TestSubmesh {
        material_id,
        node,
        first_index,
        index_count,
        first_vertex: 0,
        vertex_count: 24,
    }
}

struct Geometry<'a> {
    path: &'a str,
    bytes: &'a [u8],
    encrypted: Option<bool>,
}

fn assert_vertices(
    report: &Value,
    path: &str,
    geometry: &Geometry<'_>,
    count: usize,
    expected: &[[u32; 3]],
    width: usize,
) -> TestResult {
    assert_eq!(
        report.pointer(path),
        Some(&json!(count)),
        "retained unique vertices at {path}"
    );
    let uses = selected(report, path, geometry.path, geometry.encrypted)?;
    let mut groups = Vec::new();
    let mut fields = std::collections::BTreeSet::new();
    for usage in uses {
        let field = usage
            .pointer("/location/field")
            .and_then(Value::as_str)
            .ok_or("vertex input field")?;
        fields.insert(field);
        if let Some(words) = check_vertex_use(usage, field, geometry.bytes, width)? {
            groups.push(words);
        }
    }
    groups.sort_unstable();
    assert_eq!(
        fields,
        std::collections::BTreeSet::from([
            "indexSelection",
            "indexStreamHeader",
            "indexWords",
            "nodeId",
            "vertexPageBase"
        ]),
        "every retained index and grouping operand contributes"
    );
    assert!(
        groups
            .iter()
            .map(Vec::as_slice)
            .eq(expected.iter().map(<[u32; 3]>::as_slice)),
        "repeated consumed indices are retained and gaps excluded"
    );
    Ok(())
}

fn check_vertex_use(
    usage: &Value,
    field: &str,
    content: &[u8],
    width: usize,
) -> TestResult<Option<Vec<u32>>> {
    match field {
        "indexWords" => {
            assert_eq!(
                usage["role"], "conversion",
                "decode the original index range"
            );
            let bytes = content.get(range(usage)?).ok_or("original index extent")?;
            if !bytes.len().is_multiple_of(width) {
                return Err("the recorded range contains a partial index word".into());
            }
            let words = bytes
                .chunks_exact(width)
                .map(read_word)
                .collect::<TestResult<Vec<_>>>()?;
            return Ok(Some(words));
        }
        "indexStreamHeader" => {
            assert_eq!(
                usage["role"], "selector",
                "original index layout selects the width"
            );
            let header = content.get(range(usage)?).ok_or("stream header")?;
            let stride = read_word(header.get(4..8).ok_or("stream stride")?)?;
            assert_eq!(
                usize::try_from(stride)?,
                width,
                "original 16-bit or 32-bit stream"
            );
        }
        "indexSelection" | "nodeId" => {
            assert_eq!(
                usage["role"], "selector",
                "{field} selects original decoded words"
            );
        }
        "vertexPageBase" => {
            assert_eq!(
                usage["role"], "conversion",
                "page base changes source vertex identity"
            );
        }
        _ => return Err(format!("unexpected vertex contribution {field}").into()),
    }
    Ok(None)
}

fn assert_material(
    report: &Value,
    path: &str,
    geometry: &Geometry<'_>,
    expected: u32,
    count: usize,
) -> TestResult {
    let uses = selected(report, path, geometry.path, geometry.encrypted)?;
    let found = uses.iter().try_fold(0_u64, |sum, usage| -> TestResult<_> {
        assert_eq!(
            usage["role"], "conversion",
            "deduplicate the proven material occurrence"
        );
        assert_eq!(
            usage.pointer("/location/field"),
            Some(&json!("materialId")),
            "original material word"
        );
        let cells = usage
            .pointer("/location/indices")
            .and_then(Value::as_array)
            .ok_or("word run")?;
        let [_, start, end, stride, repeat] = cells.as_slice() else {
            return Err("material run coordinates".into());
        };
        let start = coordinate(start)?;
        let end = coordinate(end)?;
        let stride = coordinate(stride)?;
        let repeat = coordinate(repeat)?;
        for index in 0..repeat {
            let at = index * stride;
            let bytes = geometry
                .bytes
                .get(start + at..end + at)
                .ok_or("original material word")?;
            assert_eq!(
                read_word(bytes)?,
                expected,
                "the encoded ID belongs to this output slot"
            );
        }
        Ok(sum + u64::try_from(repeat)?)
    })?;
    assert_eq!(
        found,
        u64::try_from(count)?,
        "all retained material occurrences at {path}"
    );
    Ok(())
}

fn selected<'a>(
    report: &'a Value,
    path: &str,
    owner: &str,
    encrypted: Option<bool>,
) -> TestResult<Vec<&'a Value>> {
    let origin = report["fieldOrigins"]
        .get(path)
        .ok_or("emitted field origin")?;
    assert_eq!(
        origin["containsEncryptedSource"].as_bool(),
        encrypted,
        "immediate marker at {path}"
    );
    assert_eq!(
        origin["sourceSetComplete"], false,
        "full geometry search is incomplete"
    );
    origin["sourceUsesRefs"]
        .as_array()
        .ok_or("source references")?
        .iter()
        .map(|id| {
            let usage = row(report, "/provenance/uses", id)?;
            let source = row(report, "/provenance/sources", &usage["source"])?;
            assert_eq!(
                source.pointer("/path/value").and_then(Value::as_str),
                Some(owner),
                "physical input for {path}"
            );
            Ok(usage)
        })
        .collect()
}

fn row<'a>(report: &'a Value, path: &str, id: &Value) -> TestResult<&'a Value> {
    report
        .pointer(path)
        .and_then(Value::as_array)
        .and_then(|rows| rows.iter().find(|row| row.get("id") == Some(id)))
        .ok_or_else(|| format!("unresolved origin id {id} in {path}").into())
}

fn range(usage: &Value) -> TestResult<std::ops::Range<usize>> {
    let indices = usage
        .pointer("/location/indices")
        .and_then(Value::as_array)
        .ok_or("byte coordinates")?;
    let [start, end] = indices.as_slice() else {
        return Err("byte coordinate shape".into());
    };
    Ok(coordinate(start)?..coordinate(end)?)
}

fn coordinate(value: &Value) -> TestResult<usize> {
    Ok(value.as_str().ok_or("decimal coordinate")?.parse()?)
}

fn read_word(bytes: &[u8]) -> TestResult<u32> {
    match bytes {
        [a, b] => Ok(u32::from(u16::from_le_bytes([*a, *b]))),
        [a, b, c, d] => Ok(u32::from_le_bytes([*a, *b, *c, *d])),
        _ => Err("unexpected word width".into()),
    }
}

fn listing(path: &Path, entry: Option<&str>) -> TestResult<Value> {
    let mut command = p4kx()?;
    command
        .args(["--provenance", "full"])
        .args(["--json", "--key", &test_key().to_hex(), "model", "info"])
        .arg(path);
    if let Some(entry) = entry {
        command.arg(entry);
    }
    let output = command.output()?;
    assert!(output.status.success(), "model info finished: {output:?}");
    Ok(serde_json::from_slice(&output.stdout)?)
}
