// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};

use p4kx_export::{
    CancelToken, ConflictPolicy, NDJSON_FILE, RecordExportOptions, RecordForm, write_record_export,
    write_record_stream_with_origins,
};
use p4kx_extraction::ExtractionError;
use p4kx_testkit::{DataForgeBuilder, TestRecord, TestStruct, TestType, TestValue};
use serde_json::Value;

use super::TestResult;

#[test]
fn cancellation_after_one_observed_record_stops_before_the_next() -> TestResult {
    let dir = tempfile::tempdir()?;
    let bytes = super::items(&[("Item.A", "a.xml"), ("Item.B", "b.xml")]).build();
    let entry = super::ndjson_entry(&dir.path().join("Data.p4k"), &bytes)?;
    let forge = entry.open()?;
    let records: Vec<_> = forge.records().collect();
    let path = dir.path().join(NDJSON_FILE);
    fs::write(&path, b"existing")?;
    let cancel = CancelToken::new();
    let calls = AtomicUsize::new(0);
    let progress = || {
        calls.fetch_add(1, Ordering::Relaxed);
        cancel.cancel();
    };
    let result = write_record_stream_with_origins(
        &entry,
        &forge,
        &records,
        RecordForm::Ndjson,
        dir.path(),
        &RecordExportOptions {
            policy: ConflictPolicy::Overwrite,
            cancel: Some(&cancel),
            progress: Some(&progress),
            ..RecordExportOptions::default()
        },
        None,
    );
    assert_eq!(
        calls.load(Ordering::Relaxed),
        1,
        "no speculative second Record"
    );
    assert_eq!(result.cancelled(), 2, "neither Record was committed");
    assert_eq!(result.written(), 0, "pending counts were discarded");
    assert!(
        result.origin_receipts().is_empty(),
        "no companion committed"
    );
    assert_eq!(fs::read(path)?, b"existing", "the original file survives");
    assert_eq!(
        fs::read_dir(dir.path())?.count(),
        2,
        "no staging files remain"
    );
    Ok(())
}

#[test]
fn strict_csv_error_discards_an_already_staged_observed_record() -> TestResult {
    let bytes = DataForgeBuilder::new()
        .structure(TestStruct::new("Item").field("name", TestType::String))
        .record(
            TestRecord::new(1, "Item", "Item.A", "a.xml").value("name", TestValue::text("valid")),
        )
        .record(
            TestRecord::new(2, "Item", "Item.B", "b.xml")
                .value("name", TestValue::text("invalid\tcell")),
        )
        .build();
    let dir = tempfile::tempdir()?;
    let entry = super::ndjson_entry(&dir.path().join("Data.p4k"), &bytes)?;
    let forge = entry.open()?;
    let records: Vec<_> = forge.records().collect();
    let form = RecordForm::FlatCsvStrict;
    let path = dir.path().join(form.file().ok_or("CSV filename")?);
    let calls = AtomicUsize::new(0);
    let progress = || {
        calls.fetch_add(1, Ordering::Relaxed);
    };
    fs::write(&path, b"existing")?;
    let result = write_record_stream_with_origins(
        &entry,
        &forge,
        &records,
        form,
        dir.path(),
        &RecordExportOptions {
            policy: ConflictPolicy::Overwrite,
            progress: Some(&progress),
            ..RecordExportOptions::default()
        },
        None,
    );
    assert_eq!(
        calls.load(Ordering::Relaxed),
        2,
        "progress includes the failed Record"
    );
    assert!(
        matches!(result.error(), Some(ExtractionError::Write { source, .. })
        if source.kind() == std::io::ErrorKind::InvalidData),
        "invalid CSV fails the file"
    );
    assert_eq!(result.written(), 0, "pending counts were discarded");
    assert!(
        result.origin_receipts().is_empty(),
        "no companion committed"
    );
    assert_eq!(fs::read(path)?, b"existing", "the original file survives");
    assert_eq!(
        fs::read_dir(dir.path())?.count(),
        2,
        "no staging files remain"
    );
    Ok(())
}

#[test]
fn flat_csv_addresses_include_the_header_and_earlier_records() -> TestResult {
    let dir = tempfile::tempdir()?;
    let bytes = super::items(&[("Item.A", "a.xml"), ("Item.B", "b.xml")]).build();
    let entry = super::ndjson_entry(&dir.path().join("Data.p4k"), &bytes)?;
    let forge = entry.open()?;
    let records: Vec<_> = forge.records().collect();
    let form = RecordForm::FlatCsv;
    let result = write_record_stream_with_origins(
        &entry,
        &forge,
        &records,
        form,
        dir.path(),
        &RecordExportOptions::default(),
        None,
    );
    assert!(result.is_complete(), "{result:?}");
    let bytes = fs::read(dir.path().join(form.file().ok_or("CSV filename")?))?;
    let proof = fs::read_to_string(result.origin_receipts().first().ok_or("CSV proof")?)?;
    let mut names = Vec::new();
    for line in proof.lines() {
        let row: Value = serde_json::from_str(line)?;
        let Some(field) = row.pointer("/address/field").and_then(Value::as_str) else {
            continue;
        };
        if !field.ends_with("/record_name") {
            continue;
        }
        let start = row
            .pointer("/address/start")
            .and_then(Value::as_str)
            .ok_or("start")?
            .parse()?;
        let end = row
            .pointer("/address/endExclusive")
            .and_then(Value::as_str)
            .ok_or("end")?
            .parse()?;
        names.push(str::from_utf8(
            bytes.get(start..end).ok_or("CSV field extent")?,
        )?);
    }
    assert_eq!(
        names,
        ["Item.A", "Item.B"],
        "absolute offsets across Records"
    );
    Ok(())
}

#[test]
fn one_large_record_crosses_source_groups_without_losing_field_links() -> TestResult {
    const COUNT: u32 = 17_000;
    let bytes = DataForgeBuilder::new()
        .structure(TestStruct::new("Item").array("numbers", TestType::UInt32))
        .record(TestRecord::new(1, "Item", "Item.A", "a.xml").value(
            "numbers",
            TestValue::Array((0..COUNT).map(TestValue::UInt32).collect()),
        ))
        .build();
    let dir = tempfile::tempdir()?;
    let entry = super::ndjson_entry(&dir.path().join("Data.p4k"), &bytes)?;
    let forge = entry.open()?;
    let records: Vec<_> = forge.records().collect();
    let options = RecordExportOptions::default();
    let plain = tempfile::tempdir()?;
    let result = write_record_export(&forge, &records, RecordForm::Ndjson, plain.path(), &options);
    assert!(result.is_complete(), "{result:?}");
    let expected = fs::read(plain.path().join(NDJSON_FILE))?;
    let export = |path: &std::path::Path| -> Result<String, Box<dyn std::error::Error>> {
        let result = write_record_stream_with_origins(
            &entry,
            &forge,
            &records,
            RecordForm::Ndjson,
            path,
            &options,
            None,
        );
        assert!(result.is_complete(), "{result:?}");
        assert_eq!(
            fs::read(path.join(NDJSON_FILE))?,
            expected,
            "identical payload"
        );
        Ok(fs::read_to_string(
            result.origin_receipts().first().ok_or("proof")?,
        )?)
    };
    let first = export(dir.path())?;
    let other = tempfile::tempdir()?;
    let second = export(other.path())?;
    assert!(first == second, "the full companion is deterministic");
    verify_links(&first, &bytes, COUNT)
}

fn verify_links(proof: &str, bytes: &[u8], count: u32) -> TestResult {
    let mut groups = BTreeSet::new();
    let mut sources = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for line in proof.lines() {
        let row: Value = serde_json::from_str(line)?;
        if let Some(source) = row.get("sourceUse") {
            let id = source.get("id").and_then(Value::as_str).ok_or("use ID")?;
            groups.insert(id.split_once('.').ok_or("batch reference")?.0.to_owned());
            let element = original_element(source, bytes)?;
            assert!(
                sources.insert(id.to_owned(), element).is_none(),
                "unique use ID"
            );
        }
        let Some(ids) = row.get("sourceUsesRefs").and_then(Value::as_array) else {
            continue;
        };
        let path = row
            .pointer("/address/path")
            .and_then(Value::as_str)
            .ok_or("field path")?;
        let mut linked = None;
        for id in ids {
            let element = sources
                .get(id.as_str().ok_or("reference")?)
                .ok_or("dangling use")?;
            if let Some(value) = *element {
                assert!(
                    linked.replace(value).is_none(),
                    "one source element per row"
                );
            }
        }
        if let Some(index) = path.strip_prefix("/numbers/") {
            let index = index.parse::<u32>()?;
            assert_eq!(
                linked,
                Some(index),
                "original input bytes for element {index}"
            );
            assert!(seen.insert(index), "unique element {index}");
        }
    }
    assert!(
        groups.len() > 1,
        "one large Record releases intermediate uses"
    );
    assert!(
        seen.into_iter().eq(0..count),
        "every array position has evidence"
    );
    Ok(())
}

fn original_element(
    source: &Value,
    bytes: &[u8],
) -> Result<Option<u32>, Box<dyn std::error::Error>> {
    if source.pointer("/location/field").and_then(Value::as_str) != Some("arrayElement") {
        return Ok(None);
    }
    let start: usize = source
        .pointer("/location/indices/0")
        .and_then(Value::as_str)
        .ok_or("start")?
        .parse()?;
    let end: usize = source
        .pointer("/location/indices/1")
        .and_then(Value::as_str)
        .ok_or("end")?
        .parse()?;
    let span = bytes.get(start..end).ok_or("decoded array element")?;
    Ok(Some(u32::from_le_bytes(span.try_into()?)))
}
