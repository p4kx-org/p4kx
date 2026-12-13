// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_testkit::{ArchiveBuilder, TestEntry, TestModel};
use serde_json::{Value, json};

use super::{BASE, LOD, MODEL, TestResult, listing, row, selected};

#[test]
fn the_geometry_name_cites_the_chosen_physical_companion() -> TestResult {
    let folder = tempfile::tempdir()?;
    let archive = folder.path().join("Data.p4k");
    let cube = TestModel::cube();
    ArchiveBuilder::new()
        .entry(TestEntry::zstd(MODEL, cube.cgf()))
        .entry(TestEntry::zstd(BASE, cube.cgfm()).encrypted())
        .write_to(&archive)?;
    let report = listing(&archive, Some(MODEL))?;
    assert_eq!(
        report["geometry"],
        json!("cube.cgfm"),
        "unchanged companion name",
    );
    let origin = report
        .pointer("/fieldOrigins/~1geometry")
        .ok_or("geometry field origin")?;
    assert_eq!(
        origin["containsEncryptedSource"], true,
        "successfully interpreted companion contents affect the geometry field",
    );
    assert_eq!(
        origin["sourceSetComplete"], false,
        "lookup history is partial"
    );
    let refs = origin["sourceUsesRefs"]
        .as_array()
        .ok_or("geometry input refs")?;
    let observed = refs
        .iter()
        .map(|reference| {
            let used = row(&report, "/provenance/uses", reference)?;
            let source = row(&report, "/provenance/sources", &used["source"])?;
            Ok((
                source.pointer("/path/value").and_then(Value::as_str),
                used["scope"].as_str(),
                used["role"].as_str(),
                used.pointer("/location/field").and_then(Value::as_str),
            ))
        })
        .collect::<TestResult<Vec<_>>>()?;
    assert_eq!(observed.len(), 3, "the used path and read admission");
    for expected in [
        (MODEL, "archiveDirectoryMetadata", "conversion", "path"),
        (BASE, "archiveDirectoryMetadata", "selector", "path"),
        (BASE, "payload", "selector", "signature"),
    ] {
        let (source, scope, role, field) = expected;
        assert!(
            observed.contains(&(Some(source), Some(scope), Some(role), Some(field))),
            "geometry consumed {expected:?}",
        );
    }
    Ok(())
}

#[test]
fn inline_geometry_excludes_encrypted_companion_candidates() -> TestResult {
    let folder = tempfile::tempdir()?;
    let archive = folder.path().join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::zstd(
            MODEL,
            TestModel::cube().single_file().cgf(),
        ))
        .entry(TestEntry::zstd(BASE, b"corrupt base".to_vec()).encrypted())
        .entry(TestEntry::zstd(LOD, b"corrupt LOD".to_vec()).encrypted())
        .write_to(&archive)?;
    let report = listing(&archive, Some(MODEL))?;
    assert_eq!(
        report.get("geometry"),
        Some(&Value::Null),
        "the primary model supplies its own meshes",
    );
    let uses = selected(&report, "/geometry", MODEL, None)?;
    let [accepted] = uses.as_slice() else {
        return Err("one selected in-file mesh word".into());
    };
    assert_eq!(accepted["role"], "selector", "the inline selection");
    assert_eq!(
        accepted.pointer("/location/field").and_then(Value::as_str),
        Some("typeId"),
        "the accepted mesh type rules out the encrypted candidates",
    );
    Ok(())
}
