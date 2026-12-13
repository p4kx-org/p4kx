// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;
use std::ffi::OsStr;
use std::fs;
use std::io::{self, Write as _};

use p4kx_extraction::{
    DecimalU64, FieldPath, InputScope, OriginArtifactBinding, OriginArtifactName,
    OriginCompanionRow, OriginDigestWriter, OriginOutputAddress, OriginXmlField, SourceInput,
    SourceLocation, SourceUseRole, SourceUses, read_observed_file, write_origin_companion,
};
use serde_json::{Value, json};

type TestResult = Result<(), Box<dyn Error>>;

#[test]
fn checked_in_standalone_origin_schema_matches_the_typed_rows() -> TestResult {
    let schema = schemars::schema_for!(OriginCompanionRow<'static>).to_value();
    let generated = serde_json::to_string_pretty(&schema)? + "\n";
    let path = p4kx_testkit::cargo_manifest_dir(env!("CARGO_MANIFEST_DIR"))
        .join("../../schemas/p4kx-source-origin.schema.json");
    if std::env::var_os("P4KX_BLESS").is_some_and(|value| value == "1") {
        fs::write(&path, &generated)?;
    }
    assert_eq!(
        fs::read_to_string(&path)?,
        generated,
        "{} is stale",
        path.display()
    );
    jsonschema::validator_for(&schema)?;
    Ok(())
}

#[test]
fn emitted_origin_rows_and_binding_validate_with_required_markers() -> TestResult {
    let schema = schemars::schema_for!(OriginCompanionRow<'static>).to_value();
    let validator = jsonschema::validator_for(&schema)?;
    let rows = emitted_fixture_rows()?;
    assert_eq!(rows.first().ok_or("header")?["binding"]["byteLength"], "3");
    assert_eq!(
        rows.first().ok_or("header")?["binding"]["sha256"],
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    for row in &rows {
        validator
            .validate(row)
            .map_err(|error| format!("{error}: {row}"))?;
    }
    let header = rows.first().ok_or("header")?;
    let mut wrong = header.clone();
    wrong["formatVersion"] = json!("2.0");
    assert!(!validator.is_valid(&wrong));
    wrong = header.clone();
    wrong["binding"]["byteLength"] = json!(3);
    assert!(!validator.is_valid(&wrong));
    let field = rows
        .iter()
        .find(|row| row["type"] == "field")
        .ok_or("field")?;
    assert_eq!(field["containsEncryptedSource"], Value::Null);
    assert_eq!(field["sourceSetComplete"], true);
    let mut wrong = field.clone();
    wrong
        .as_object_mut()
        .ok_or("field object")?
        .remove("containsEncryptedSource");
    assert!(
        !validator.is_valid(&wrong),
        "each datum must expose its marker: {wrong}"
    );
    let mut wrong = field.clone();
    wrong["sourceUsesRefs"] = json!(["unknown", "unknown"]);
    assert!(
        !validator.is_valid(&wrong),
        "duplicates are invalid: {wrong}"
    );
    let mut wrong = field.clone();
    wrong["containsEncryptedSource"] = json!(false);
    wrong["sourceSetComplete"] = json!(false);
    assert!(
        !validator.is_valid(&wrong),
        "clear requires complete coverage: {wrong}"
    );
    Ok(())
}

fn emitted_fixture_rows() -> Result<Vec<Value>, Box<dyn Error>> {
    let folder = tempfile::tempdir()?;
    let source = folder.path().join("origin.txt");
    fs::write(&source, b"abc")?;
    let input = read_observed_file(&source)?;
    let uses = SourceUses::new();
    let observed = uses.observe(
        SourceInput::File(input.origin().ok_or("missing source")?),
        InputScope::Payload,
    )?;
    let datum = observed.at(
        SourceLocation::Subresource {
            namespace: "fixture".to_owned(),
            indices: Vec::new(),
            field: "value".to_owned(),
        },
        SourceUseRole::Conversion,
    )?;
    let origin = uses.origin(&[datum], true);
    let mut measured = OriginDigestWriter::new(io::sink());
    measured.write_all(input.bytes())?;
    let binding = OriginArtifactBinding::File {
        path: OriginArtifactName::from_basename(OsStr::new("result.json"))?,
        digest: measured.finish()?,
    };
    let address = OriginOutputAddress::JsonField {
        path: FieldPath::parse("/a~1b/0")?,
    };
    let mut bytes = Vec::new();
    write_origin_companion(&mut bytes, &binding, &uses.freeze()?, [(&address, &origin)])?;
    Ok(bytes
        .split(|&byte| byte == b'\n')
        .filter(|line| !line.is_empty())
        .map(serde_json::from_slice)
        .collect::<Result<Vec<Value>, _>>()?)
}

#[test]
fn ndjson_addresses_identify_the_line_and_its_relative_pointer() -> TestResult {
    let schema = schemars::schema_for!(OriginCompanionRow<'static>).to_value();
    let validator = jsonschema::validator_for(&schema)?;
    let origin = SourceUses::new().origin(&[], false);
    let address = OriginOutputAddress::NdjsonField {
        line: DecimalU64::new(1),
        path: FieldPath::parse("/part~1name/0")?,
    };
    let row = serde_json::to_value(OriginCompanionRow::Field {
        address: &address,
        origin: &origin,
    })?;
    assert_eq!(
        row.get("address"),
        Some(&json!({"type":"ndjsonField","line":"1","path":"/part~1name/0"})),
        "the address binds one physical line and a relative pointer"
    );
    validator
        .validate(&row)
        .map_err(|error| error.to_string())?;
    let mut numeric_line = row.clone();
    *numeric_line
        .pointer_mut("/address/line")
        .ok_or("address line")? = json!(1);
    assert!(
        !validator.is_valid(&numeric_line),
        "line ordinals are exact decimal strings"
    );
    let mut invalid_pointer = row;
    *invalid_pointer
        .pointer_mut("/address/path")
        .ok_or("address path")? = json!("part");
    assert!(
        !validator.is_valid(&invalid_pointer),
        "the field path is a JSON Pointer"
    );
    Ok(())
}
#[test]
fn text_fields_require_exact_decimal_ranges_and_a_logical_field() -> TestResult {
    let schema = schemars::schema_for!(OriginCompanionRow<'static>).to_value();
    let validator = jsonschema::validator_for(&schema)?;
    let uses = SourceUses::new();
    let origin = uses.origin(&[], false);
    let address = OriginOutputAddress::TextBytes {
        start: DecimalU64::new(2),
        end_exclusive: DecimalU64::new(4),
        field: FieldPath::parse("/changes/0/old")?,
    };
    let row = serde_json::to_value(OriginCompanionRow::Field {
        address: &address,
        origin: &origin,
    })?;
    assert_eq!(
        row["address"],
        json!({"type":"textBytes","start":"2","endExclusive":"4","field":"/changes/0/old"})
    );
    validator
        .validate(&row)
        .map_err(|error| error.to_string())?;
    let mut no_field = row.clone();
    no_field["address"]
        .as_object_mut()
        .ok_or("text address")?
        .remove("field");
    assert!(
        !validator.is_valid(&no_field),
        "a span needs its emitted logical field"
    );
    let mut numeric_start = row;
    numeric_start["address"]["start"] = json!(2);
    assert!(
        !validator.is_valid(&numeric_start),
        "offsets use exact decimal strings"
    );
    Ok(())
}

#[test]
fn glb_addresses_extend_the_canonical_schema_without_rejecting_older_addresses() -> TestResult {
    let schema = schemars::schema_for!(OriginCompanionRow<'static>).to_value();
    let validator = jsonschema::validator_for(&schema)?;
    let uses = SourceUses::new();
    let origin = uses.origin(&[], false);
    for (address, expected) in glb_address_cases()? {
        let row = serde_json::to_value(OriginCompanionRow::Field {
            address: &address,
            origin: &origin,
        })?;
        assert_eq!(
            row.get("address"),
            Some(&expected),
            "canonical address wire form"
        );
        validator
            .validate(&row)
            .map_err(|error| error.to_string())?;
        if matches!(address, OriginOutputAddress::GlbBinaryBytes { .. }) {
            let mut bad = row;
            bad["address"]["path"] = json!("/images/0");
            assert!(
                !validator.is_valid(&bad),
                "a binary span must identify a buffer view"
            );
        }
    }
    Ok(())
}

fn glb_address_cases() -> Result<[(OriginOutputAddress, Value); 6], Box<dyn Error>> {
    let start = DecimalU64::new(1024);
    let end_exclusive = DecimalU64::new(1101);
    let field = FieldPath::parse("/images/0/bufferView")?;
    let view = FieldPath::parse("/bufferViews/0")?;
    Ok([
        (
            OriginOutputAddress::OpaquePayload,
            json!({"type":"opaquePayload"}),
        ),
        (
            OriginOutputAddress::XmlBytes {
                start,
                end_exclusive,
                field: OriginXmlField::Text,
            },
            json!({"type":"xmlBytes","start":"1024","endExclusive":"1101","field":"text"}),
        ),
        (
            OriginOutputAddress::TextBytes {
                start,
                end_exclusive,
                field: field.clone(),
            },
            json!({"type":"textBytes","start":"1024","endExclusive":"1101","field":"/images/0/bufferView"}),
        ),
        (
            OriginOutputAddress::JsonField {
                path: field.clone(),
            },
            json!({"type":"jsonField","path":"/images/0/bufferView"}),
        ),
        (
            OriginOutputAddress::GlbJsonField { path: field },
            json!({"type":"glbJsonField","path":"/images/0/bufferView"}),
        ),
        (
            OriginOutputAddress::GlbBinaryBytes {
                path: view,
                start,
                end_exclusive,
            },
            json!({"type":"glbBinaryBytes","path":"/bufferViews/0","start":"1024","endExclusive":"1101"}),
        ),
    ])
}
