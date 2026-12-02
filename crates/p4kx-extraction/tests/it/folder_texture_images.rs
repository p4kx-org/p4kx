// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fs;
use std::path::Path;

use p4kx_extraction::{
    ConflictPolicy, Exclusion, ExtractOptions, FolderSource, Texture, TextureConversion,
    TextureImageArtifact, convert_folder,
};
use p4kx_testkit::{SplitDds, TestTextureFormat};
use serde_json::Value;

type TestResult = Result<(), Box<dyn Error>>;

fn converted_images(
    input: &Path,
    target: &Path,
    merge: bool,
    level: u32,
    expected_sources: &[&str],
) -> Result<BTreeMap<String, Vec<u8>>, Box<dyn Error>> {
    let source = FolderSource::scan(input, None)?;
    let selection = source.select(None, &Exclusion::default());
    let report = convert_folder(
        &source,
        &selection,
        false,
        target,
        &ExtractOptions {
            policy: ConflictPolicy::Overwrite,
            textures: TextureConversion {
                merge,
                png: Some(level),
                keep_raw: false,
            },
            ..ExtractOptions::default()
        },
    )?;
    assert!(
        report.is_complete(),
        "the synthetic folder converts: {report:?}"
    );
    let [texture] = report.texture_artifacts() else {
        return Err("one loose image set must be published".into());
    };
    let mut images = BTreeMap::new();
    for image in &texture.images {
        images.insert(
            image.path.clone(),
            checked_image(target, image, expected_sources)?,
        );
    }
    assert_eq!(images.len(), 2, "both array layers are emitted");
    Ok(images)
}

fn required<'a>(value: &'a Value, pointer: &str) -> Result<&'a Value, Box<dyn Error>> {
    value
        .pointer(pointer)
        .ok_or_else(|| format!("missing receipt field {pointer}").into())
}

fn required_text<'a>(value: &'a Value, pointer: &str) -> Result<&'a str, Box<dyn Error>> {
    required(value, pointer)?
        .as_str()
        .ok_or_else(|| format!("non-text receipt field {pointer}").into())
}

fn rows_of_type<'a>(rows: &'a [Value], kind: &str) -> Result<Vec<&'a Value>, Box<dyn Error>> {
    let mut matching = Vec::new();
    for row in rows {
        if required_text(row, "/type")? == kind {
            matching.push(row);
        }
    }
    Ok(matching)
}

fn checked_image(
    target: &Path,
    image: &TextureImageArtifact,
    expected_sources: &[&str],
) -> Result<Vec<u8>, Box<dyn Error>> {
    assert!(
        image.origin.source_set_complete(),
        "actual file reads are bound"
    );
    assert_eq!(
        image.origin.contains_encrypted_source(),
        None,
        "P4K lineage is unknown"
    );
    let companion = image
        .origin_receipt
        .as_deref()
        .ok_or("portable image receipt")?;
    let rows = fs::read_to_string(target.join(companion))?
        .lines()
        .map(serde_json::from_str)
        .collect::<Result<Vec<Value>, _>>()?;
    let bytes = fs::read(target.join(&image.path))?;
    check_binding(&rows, image, bytes.len())?;
    let fields = rows_of_type(&rows, "field")?;
    let [field] = fields.as_slice() else {
        return Err("one payload origin is required".into());
    };
    assert_eq!(
        required_text(field, "/address/type")?,
        "opaquePayload",
        "the receipt identifies the image payload"
    );
    assert_eq!(
        required(field, "/sourceSetComplete")?,
        &Value::Bool(true),
        "every contributing read is bound"
    );
    assert_eq!(
        required(field, "/containsEncryptedSource")?,
        &Value::Null,
        "unknown encryption is an explicit null"
    );
    check_sources(&rows, expected_sources)?;
    check_uses(&rows, field)?;
    Ok(bytes)
}

fn check_binding(rows: &[Value], image: &TextureImageArtifact, byte_length: usize) -> TestResult {
    let header = rows.first().ok_or("image receipt header")?;
    assert_eq!(
        required_text(header, "/binding/sha256")?,
        image.digest.sha256(),
        "the companion binds the image digest"
    );
    assert_eq!(
        required_text(header, "/binding/byteLength")?,
        byte_length.to_string(),
        "the companion binds the written byte length"
    );
    assert_eq!(
        required_text(rows.last().ok_or("receipt end")?, "/type")?,
        "end",
        "the receipt is complete"
    );
    Ok(())
}

fn check_sources(rows: &[Value], expected: &[&str]) -> TestResult {
    let sources = rows_of_type(rows, "source")?;
    let mut names = Vec::new();
    for source in sources {
        assert_eq!(
            required_text(source, "/source/kind")?,
            "file",
            "the source is an observed loose file"
        );
        names.push(required_text(source, "/source/name/value")?);
    }
    assert_eq!(
        names.iter().copied().collect::<BTreeSet<_>>(),
        expected.iter().copied().collect(),
        "only contributing files are bound"
    );
    for header in expected.iter().filter(|name| Texture::is_header_path(name)) {
        assert_eq!(
            names.iter().filter(|name| *name == header).count(),
            2,
            "the layout and decoder header opens retain separate observations"
        );
    }
    Ok(())
}

fn check_uses(rows: &[Value], field: &Value) -> TestResult {
    let uses = rows_of_type(rows, "sourceUse")?;
    let identifiers = uses
        .iter()
        .map(|row| required_text(row, "/sourceUse/id"))
        .collect::<Result<BTreeSet<_>, _>>()?;
    for reference in required(field, "/sourceUsesRefs")?
        .as_array()
        .ok_or("payload references")?
    {
        assert!(
            identifiers.contains(reference.as_str().ok_or("text source-use reference")?),
            "each image reference resolves"
        );
    }
    assert!(
        uses.iter().any(|row| {
            row.pointer("/sourceUse/location/namespace")
                .and_then(Value::as_str)
                == Some("ddsHeader")
                && row.pointer("/sourceUse/role").and_then(Value::as_str) == Some("selector")
        }),
        "the original layout selector is observed"
    );
    assert!(
        uses.iter().any(|row| {
            row.pointer("/sourceUse/location/namespace")
                .and_then(Value::as_str)
                == Some("ddsMipPayload")
        }),
        "the chosen payload is observed"
    );
    Ok(())
}

#[test]
fn loose_png_colour_and_alpha_bind_split_replay_and_header_tail_reads() -> TestResult {
    let folder = tempfile::tempdir()?;
    let input = folder.path().join("input");
    fs::create_dir(&input)?;
    SplitDds::new(
        TestTextureFormat::Dx10Pixel {
            dxgi_format: 28,
            pixel_bytes: 4,
        },
        8,
        8,
    )
    .array(2)
    .split(2)
    .alpha(TestTextureFormat::R8)
    .write_files(&input, "glass.dds")?;
    for level in [0, 3] {
        let expected: &[&str] = if level == 0 {
            &["glass.dds", "glass.dds.a", "glass.dds.2", "glass.dds.2a"]
        } else {
            &["glass.dds", "glass.dds.a"]
        };
        let direct = converted_images(
            &input,
            &folder.path().join(format!("direct-{level}")),
            false,
            level,
            expected,
        )?;
        let replay = converted_images(
            &input,
            &folder.path().join(format!("replay-{level}")),
            true,
            level,
            expected,
        )?;
        assert_eq!(direct, replay, "capture preserves every selected PNG byte");
    }
    Ok(())
}

#[test]
fn loose_exr_binds_the_actual_hdr_header_and_selected_part() -> TestResult {
    let folder = tempfile::tempdir()?;
    let input = folder.path().join("input");
    fs::create_dir(&input)?;
    SplitDds::new(
        TestTextureFormat::Dx10Block {
            dxgi_format: 95,
            block_bytes: 16,
        },
        8,
        8,
    )
    .array(2)
    .split(2)
    .write_files(&input, "sky.dds")?;
    let expected = ["sky.dds", "sky.dds.2"];
    let direct = converted_images(&input, &folder.path().join("direct"), false, 0, &expected)?;
    let replay = converted_images(&input, &folder.path().join("replay"), true, 0, &expected)?;
    assert!(
        direct.keys().all(|path| Path::new(path)
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("exr"))),
        "every HDR image is written as OpenEXR"
    );
    assert_eq!(direct, replay, "capture preserves every selected EXR byte");
    Ok(())
}
