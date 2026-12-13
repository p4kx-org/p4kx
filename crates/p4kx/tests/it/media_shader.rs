// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use jsonschema::Validator;
use p4kx_extraction::OriginDigestWriter;
use p4kx_media::{Algorithm, Digest, Identity, Index, MediaKind, MediaRecord};
use p4kx_testkit::{ArchiveBuilder, TestContainer, TestEntry};
use serde_json::Value;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const DEFINITIONS: [(&str, &[u8]); 2] = [
    (
        "Shaders/Synthetic.EXT",
        b"Version(1)\nProperty { Name=%SYNTHETIC; Mask(0x20000000000001); Hidden; }",
    ),
    (
        "Shaders/Other.ext",
        b"Version(1)\nProperty { Name=%SYNTHETIC; Mask(0); Hidden; }",
    ),
];

fn source(directory: &Path) -> TestResult<PathBuf> {
    let mut nested = TestContainer::new();
    for (path, bytes) in DEFINITIONS {
        nested = nested.entry(TestEntry::stored(path, bytes));
    }
    let nested = nested
        .entry(TestEntry::stored("Shaders/include.CFIB", b"opaque include"))
        .entry(TestEntry::stored("Shaders/effect.cfxb", b"opaque effect"))
        .entry(TestEntry::stored("Shaders/cache.shcb", b"opaque shader"));
    let source = directory.join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("synthetic.pak", nested.build()))
        .write_to(&source)?;
    Ok(source)
}

fn verify_digest(bytes: &[u8], expected: &Digest) -> TestResult {
    use std::io::Write as _;

    let mut writer = OriginDigestWriter::new(io::sink());
    writer.write_all(bytes)?;
    assert_eq!(
        expected.algorithm,
        Algorithm::Sha256,
        "media artifact digest"
    );
    assert_eq!(
        writer.finish()?.sha256(),
        expected.hex,
        "published byte digest"
    );
    Ok(())
}

fn records(output: &Path, index: &Index, validator: &Validator) -> TestResult<Vec<MediaRecord>> {
    let artifact = &index.kinds.first().ok_or("shader summary")?.artifact;
    let stream = fs::read_to_string(output.join(&index.artifact_base).join(&artifact.path))?;
    verify_digest(stream.as_bytes(), &artifact.digest)?;
    let mut rows = Vec::new();
    for line in stream.lines() {
        let value: Value = serde_json::from_str(line)?;
        validator
            .validate(&value)
            .map_err(|error| error.to_string())?;
        rows.push(serde_json::from_value(value)?);
    }
    Ok(rows)
}

fn record_schema() -> Result<Value, Box<dyn std::error::Error>> {
    let output = p4kx_testkit::p4kx()?
        .args(["media", "schema", "--record"])
        .assert()
        .code(0)
        .get_output()
        .stdout
        .clone();
    Ok(serde_json::from_slice(&output)?)
}

#[test]
fn shader_cli_exports_nested_extension_and_all_three_opaque_cache_families() -> TestResult {
    let folder = tempfile::tempdir()?;
    let source = source(folder.path())?;
    let validator = jsonschema::validator_for(&record_schema()?)?;
    let first = export_shaders(&source, &folder.path().join("first"), &validator)?;
    let second = export_shaders(&source, &folder.path().join("second"), &validator)?;
    assert_eq!(
        first, second,
        "fresh exports retain identical index bytes and artifact digests"
    );
    Ok(())
}

fn export_shaders(source: &Path, output: &Path, validator: &Validator) -> TestResult<Vec<u8>> {
    p4kx_testkit::p4kx()?
        .args(["media", "export"])
        .arg(source)
        .arg("--out")
        .arg(output)
        .args(["--kind", "shader", "--json"])
        .assert()
        .code(0);
    let bytes = fs::read(output.join("media-index.json"))?;
    let value: Value = serde_json::from_slice(&bytes)?;
    jsonschema::validator_for(&p4kx_media::index_schema())?
        .validate(&value)
        .map_err(|error| error.to_string())?;
    let index: Index = serde_json::from_value(value)?;
    assert_eq!(
        index.kinds.len(),
        1,
        "explicit shader selection does not emit the Archive provider stream"
    );
    assert_eq!(
        index.kinds.first().ok_or("shader summary")?.provider.kind,
        MediaKind::Shader,
        "the built-in shader provider is available"
    );
    let rows = records(output, &index, validator)?;
    assert_eq!(
        rows.len(),
        15,
        "two definition headers, ten declarations and three cache inventories"
    );
    verify_identities(&output.join(&index.artifact_base), &rows)?;
    verify_payloads(&rows);
    Ok(bytes)
}

fn verify_identities(directory: &Path, rows: &[MediaRecord]) -> TestResult {
    let mut identities = Vec::new();
    for row in rows {
        let namespace = row.subresource.namespace.as_str();
        if !matches!(namespace, "shader-definition" | "shader-property") {
            continue;
        }
        let Identity::Entry { containers, entry } = &row.source.identity else {
            return Err("expected nested shader entry".into());
        };
        let [container] = containers.as_slice() else {
            return Err("expected one enclosing shader container".into());
        };
        assert_eq!(container.entry_index, 0, "physical root entry");
        assert_eq!(container.path, "synthetic.pak", "original container name");
        let (path, bytes) = DEFINITIONS
            .get(entry.entry_index)
            .ok_or("unexpected shader ordinal")?;
        assert_eq!(
            entry.path,
            path.replace('/', "\\"),
            "container path with Archive separators at its physical ordinal"
        );
        let raw = row
            .source
            .raw
            .as_ref()
            .ok_or("missing retained shader bytes")?;
        let retained = fs::read(directory.join(&raw.path))?;
        assert_eq!(
            retained, *bytes,
            "retained bytes belong to the selected definition"
        );
        verify_digest(&retained, &raw.digest)?;
        identities.push((
            entry.entry_index,
            namespace,
            row.subresource.indices.as_slice(),
        ));
    }
    let expected: [(usize, &str, &[u64]); 4] = [
        (0, "shader-definition", &[]),
        (0, "shader-property", &[1]),
        (1, "shader-definition", &[]),
        (1, "shader-property", &[1]),
    ];
    assert_eq!(
        identities, expected,
        "equal property names keep separate physical identities"
    );
    Ok(())
}

fn verify_payloads(rows: &[MediaRecord]) {
    let caches: Vec<_> = rows
        .iter()
        .filter_map(|row| row.data.pointer("/payload/family").and_then(Value::as_str))
        .collect();
    assert_eq!(
        caches,
        ["cfib", "cfxb", "shcb"],
        "compiled caches are inventoried in source order"
    );
    let word = rows.iter().find_map(|row| {
        row.data
            .pointer("/payload/meaning/interpretation/word")
            .and_then(Value::as_str)
    });
    assert_eq!(
        word,
        Some("9007199254740993"),
        "mask bits above JSON's safe integer range remain exact decimal text"
    );
    for row in rows {
        assert!(
            row.source.raw.is_some(),
            "every emitted shader unit has usable retained source bytes"
        );
        if row.subresource.namespace == "shader-cache-inventory" {
            assert_eq!(
                row.data
                    .pointer("/payload/semantic_decode")
                    .and_then(Value::as_str),
                Some("unsupported"),
                "opaque cache bytes never acquire a semantic decoder claim"
            );
        }
    }
}

#[test]
fn omission_selects_all_registered_providers() -> TestResult {
    let folder = tempfile::tempdir()?;
    let source = source(folder.path())?;
    let output = folder.path().join("export");
    p4kx_testkit::p4kx()?
        .args(["media", "export"])
        .arg(&source)
        .arg("--out")
        .arg(&output)
        .assert()
        .code(0);
    let index: Index = serde_json::from_slice(&fs::read(output.join("media-index.json"))?)?;
    let kinds: Vec<_> = index.kinds.iter().map(|kind| kind.provider.kind).collect();
    assert_eq!(
        kinds,
        [
            MediaKind::Archive,
            MediaKind::Shader,
            MediaKind::Material,
            MediaKind::Texture,
            MediaKind::Model,
            MediaKind::Animation,
            MediaKind::AnimationDefinition,
            MediaKind::Audio,
            MediaKind::AudioControl,
        ],
        "omission preserves registration order and includes the new available provider"
    );
    assert!(
        output
            .join(&index.artifact_base)
            .join("archive.jsonl")
            .is_file(),
        "permanent Archive metadata remains available"
    );
    assert!(
        output
            .join(&index.artifact_base)
            .join("shader.jsonl")
            .is_file(),
        "shader stream remains available in the complete default selection"
    );
    for name in [
        "material.jsonl",
        "texture.jsonl",
        "model.jsonl",
        "audio-control.jsonl",
    ] {
        let stream = output.join(&index.artifact_base).join(name);
        assert_eq!(
            fs::read(stream)?,
            b"",
            "{name} has no rows for a shader-only fixture"
        );
    }
    let audio = output.join(&index.artifact_base).join("audio.jsonl");
    verify_empty_audio_inventories(&audio)
}

fn verify_empty_audio_inventories(audio: &Path) -> TestResult {
    let rows = fs::read_to_string(audio)?
        .lines()
        .map(serde_json::from_str::<MediaRecord>)
        .collect::<Result<Vec<_>, _>>()?;
    assert_eq!(
        rows.len(),
        2,
        "root and nested shader-only directories each close their Audio inventory"
    );
    for row in rows {
        assert_eq!(
            row.subresource.namespace, "audio-loose-wem-inventory",
            "empty directories emit only inventory rows"
        );
        assert_eq!(
            row.data
                .pointer("/payload/observed_candidates")
                .and_then(Value::as_str),
            Some("0"),
            "no loose WEM candidates in the shader-only fixture"
        );
        assert_eq!(
            row.data
                .pointer("/payload/candidates_complete")
                .and_then(Value::as_bool),
            Some(true),
            "the original directory was fully observed"
        );
    }
    Ok(())
}

#[test]
fn cli_record_schema_uses_precise_builtins_while_generic_library_schema_stays_compatible()
-> TestResult {
    let schema = record_schema()?;
    assert_eq!(
        schema,
        p4kx_media::builtin_record_schema()?,
        "CLI schema follows the fallible common built-in factory"
    );
    let strict = jsonschema::validator_for(&schema)?;
    let generic = jsonschema::validator_for(&p4kx_media::record_schema())?;
    let folder = tempfile::tempdir()?;
    let source = source(folder.path())?;
    let output = folder.path().join("export");
    p4kx_testkit::p4kx()?
        .args(["media", "export"])
        .arg(&source)
        .arg("--out")
        .arg(&output)
        .args(["--kind", "shader"])
        .assert()
        .code(0);
    let index: Index = serde_json::from_slice(&fs::read(output.join("media-index.json"))?)?;
    let rows = records(&output, &index, &strict)?;
    let first = rows.first().ok_or("definition fixture")?;
    let mut mutation = serde_json::to_value(first)?;
    *mutation
        .pointer_mut("/data/payload/counts/definitions")
        .ok_or("definition count")? = serde_json::json!(0);
    assert!(
        !strict.is_valid(&mutation),
        "CLI schema refuses invalid built-in payloads"
    );
    assert!(
        generic.is_valid(&mutation),
        "existing generic library envelope does not acquire new data restrictions"
    );
    *mutation
        .pointer_mut("/subresource/namespace")
        .ok_or("provider namespace")? = serde_json::json!("custom.shader");
    strict
        .validate(&mutation)
        .map_err(|error| error.to_string())?;
    Ok(())
}
