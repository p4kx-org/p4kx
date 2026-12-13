// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::fs;
use std::path::Path;

use serde_json::{Value, json};

use super::{TestResult, database, json as run_json, write_archive};

const CASES: [(&str, &[&str], &str); 8] = [
    ("info", &[], "/fieldOrigins/~1version"),
    ("fields", &["--path", "tagName"], "/fieldOrigins/~1records"),
    (
        "fields",
        &["from Tag where legacyGUID > 0", "--path", "tagName"],
        "/fieldOrigins/~1records",
    ),
    ("tags", &[], "/tags/0/fieldOrigins/~1guid"),
    ("tags", &["--tree"], "/tags/0/fieldOrigins/~1guid"),
    (
        "refs",
        &["libs/foundry/records/item.xml", "--outgoing"],
        "/records/0/fieldOrigins/~1record~1guid",
    ),
    ("refs", &["--files"], "/fieldOrigins/~1file_count"),
    ("refs", &["--unresolved"], "/fieldOrigins/~1count"),
];

#[test]
fn markers_default_to_the_same_values_and_encryption_as_full() -> TestResult {
    let dir = tempfile::tempdir()?;
    let archive = write_archive(dir.path())?;
    let file = dir.path().join("standalone.dcb");
    fs::write(&file, database().build())?;
    for (command, args, marker) in CASES {
        assert_modes(&archive, command, args, marker, &json!(true))?;
        assert_modes(&file, command, args, marker, &Value::Null)?;
    }
    Ok(())
}

fn assert_modes(
    input: &Path,
    command: &str,
    args: &[&str],
    marker: &str,
    encrypted: &Value,
) -> TestResult {
    let mut default = vec!["--json"];
    default.extend_from_slice(args);
    let markers = run_json(command, input, &default)?;
    let mut full_args = default.clone();
    full_args.extend_from_slice(&["--provenance", "full"]);
    let mut full = run_json(command, input, &full_args)?;
    assert!(
        full.pointer("/provenance/sources/0").is_some(),
        "{command} {args:?} retains the physical input in Full"
    );
    let pointer = format!("{marker}/containsEncryptedSource");
    assert_eq!(
        markers.pointer(&pointer),
        Some(encrypted),
        "{command} {args:?} proves the selected encryption marker"
    );
    remove_source_evidence(&mut full);
    assert_eq!(markers, full, "{command} {args:?} preserves the result");
    default.extend_from_slice(&["--provenance", "markers-only"]);
    assert_eq!(
        markers,
        run_json(command, input, &default)?,
        "default query profile"
    );
    Ok(())
}

fn remove_source_evidence(value: &mut Value) {
    match value {
        Value::Object(object) => {
            object.remove("provenance");
            object.remove("sourceProof");
            if object.contains_key("containsEncryptedSource") {
                object.remove("sourceUsesRefs");
                object.remove("sourceSetComplete");
            }
            object.values_mut().for_each(remove_source_evidence);
        }
        Value::Array(values) => values.iter_mut().for_each(remove_source_evidence),
        _ => {}
    }
}
