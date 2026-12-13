// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_comparison::{
    CompareOptions, DataForgeEntry, DataForges, Filter, compare_with_dataforge_entries,
};
use p4kx_testkit::{DataForgeBuilder, TestRecord, TestStruct, TestType};
use serde_json::{Value, json};

use super::{TestResult, check_record, options, origin, resolve_sites, sites, write_forge};

pub(super) fn assert_record_decisions(
    json: &Value,
    moved: usize,
    removed: usize,
    unreadable: usize,
) -> TestResult {
    let decision = origin(json, moved, "change").ok_or("moved decision")?;
    assert_marker(decision, Some(true), false);
    let inputs = resolve_sites(json, decision)?;
    for (field, role) in [("guid", "selector"), ("fileName", "selector")] {
        assert_eq!(
            inputs
                .iter()
                .filter(|site| {
                    site.get("location")
                        == Some(&json!({"type": "dataForge", "recordIndex": 1, "field": field}))
                        && site.get("role").and_then(Value::as_str) == Some(role)
                })
                .count(),
            2,
            "both exact moved Record comparands"
        );
    }

    let inputs = sites(json, removed, "change", true)?;
    for count in ["3", "4"] {
        assert!(
            inputs.iter().any(|site| {
                site.get("location")
                    == Some(&json!({
                        "type": "subresource",
                        "namespace": "dataforgeRecordHeaderRange",
                        "field": "guid",
                        "indices": ["0", count]
                    }))
                    && site.get("role").and_then(Value::as_str) == Some("selector")
            }),
            "the scan proves the unmatched physical occurrence"
        );
    }

    check_failed_read(json, unreadable)?;

    for (name, count, encrypted, complete) in [
        ("added", 0, Some(true), true),
        ("removed", 1, Some(true), true),
        ("moved", 1, Some(true), false),
        ("changed", 0, None, false),
        ("unreadable", 1, Some(true), false),
    ] {
        check_count(json, name, count, encrypted, complete)?;
    }
    Ok(())
}

fn check_failed_read(json: &Value, unreadable: usize) -> TestResult {
    let diagnostic = origin(json, unreadable, "errors/0/reason").ok_or("read failure reason")?;
    assert_marker(diagnostic, None, false);
    assert_eq!(
        origin(json, unreadable, "errors/0/side"),
        Some(diagnostic),
        "both diagnostic members describe the failing original operation"
    );
    let sources = resolve_sites(json, diagnostic)?;
    let [source] = sources.as_slice() else {
        return Err("the failure reason retains one observed selector".into());
    };
    check_record(source, 2, "sourceType", "selector");
    assert_eq!(
        source.get("effectiveEncryption"),
        Some(&json!("unencrypted")),
        "the failure side is plain"
    );
    let attempted = json
        .pointer("/records/provenance/uses")
        .and_then(Value::as_array)
        .ok_or("use inventory")?;
    assert!(
        attempted.iter().any(|site| {
            site.get("source") == source.get("source")
                && site.get("role").and_then(Value::as_str) == Some("attempted")
        }),
        "the unbound body attempt is inventoried outside the data origins"
    );
    Ok(())
}

#[test]
fn bound_empty_records_prove_zero_counts() -> TestResult {
    let directory = tempfile::tempdir()?;
    let old = write_forge(
        &directory.path().join("old.p4k"),
        &DataForgeBuilder::new().structure(TestStruct::new("Ship").field("speed", TestType::Int32)),
        true,
    )?;
    let new = write_forge(
        &directory.path().join("new.p4k"),
        &DataForgeBuilder::new().structure(TestStruct::new("Ship").field("speed", TestType::Int32)),
        false,
    )?;
    let old_input = DataForgeEntry::read(&old)?;
    let new_input = DataForgeEntry::read(&new)?;
    let (old_forge, new_forge) = (old_input.open()?, new_input.open()?);
    let compare = compare_with_dataforge_entries(
        &old,
        &new,
        DataForges {
            old: &old_forge,
            new: &new_forge,
        },
        [&old_input, &new_input],
        &options(),
    )?;
    let report = serde_json::to_value(compare.report())?;
    check_count(&report, "added", 0, Some(false), true)?;
    for kind in ["removed", "moved", "changed", "unreadable"] {
        check_count(&report, kind, 0, Some(true), true)?;
    }
    Ok(())
}

#[test]
fn filtered_positive_count_retains_incomplete_exclusion_evidence() -> TestResult {
    let directory = tempfile::tempdir()?;
    let database = || {
        DataForgeBuilder::new().structure(TestStruct::new("Ship").field("speed", TestType::Int32))
    };
    let old = write_forge(
        &directory.path().join("old.p4k"),
        &database()
            .record(TestRecord::new(1, "Ship", "Ship.Keep", "ships/keep.xml"))
            .record(TestRecord::new(2, "Ship", "Ship.Drop", "ships/drop.xml")),
        true,
    )?;
    let new = write_forge(&directory.path().join("new.p4k"), &database(), false)?;
    let old_input = DataForgeEntry::read(&old)?;
    let new_input = DataForgeEntry::read(&new)?;
    let (old_forge, new_forge) = (old_input.open()?, new_input.open()?);
    let filter = Filter::new("*keep*");
    for (filter, count, complete) in [(None, 2, true), (Some(&filter), 1, false)] {
        let compare = compare_with_dataforge_entries(
            &old,
            &new,
            DataForges {
                old: &old_forge,
                new: &new_forge,
            },
            [&old_input, &new_input],
            &CompareOptions {
                filter,
                ..options()
            },
        )?;
        let report = serde_json::to_value(compare.report())?;
        check_count(&report, "removed", count, Some(true), complete)?;
        let individual = origin(&report, 0, "change").ok_or("removed row decision")?;
        assert_marker(individual, Some(true), true);
    }
    Ok(())
}

fn check_count(
    report: &Value,
    name: &str,
    count: usize,
    encrypted: Option<bool>,
    complete: bool,
) -> TestResult {
    let path = format!("/records/counts/{name}");
    assert_eq!(report.pointer(&path), Some(&json!(count)), "{name} count");
    let fields = report
        .pointer("/records/fieldOrigins")
        .ok_or("Record origin map")?;
    assert_marker(
        fields.get(path).ok_or("Record count origin")?,
        encrypted,
        complete,
    );
    Ok(())
}

fn assert_marker(origin: &Value, encrypted: Option<bool>, complete: bool) {
    assert_eq!(
        origin.get("containsEncryptedSource"),
        Some(&json!(encrypted)),
        "exact encryption marker"
    );
    assert_eq!(
        origin.get("sourceSetComplete"),
        Some(&json!(complete)),
        "source scope completeness"
    );
}
