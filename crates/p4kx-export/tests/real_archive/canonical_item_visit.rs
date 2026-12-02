// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::env;
use std::fs::File;
use std::io::{BufRead as _, BufReader, Write as _};

use p4kx_export::catalog_queries::CatalogRecordSelection;
use p4kx_export::catalog_queries::equipment::visit_items_from;
use p4kx_extraction::{Archive, ArchiveWatch, Build, DataForgeEntry};
use p4kx_testkit::{real_archive_key, real_archive_path};
use serde_json::Value;

use crate::real_archive_catalog_table_parity::first_difference;
use crate::real_archive_verification::TestResult;

#[test]
#[ignore = "real Archive: requires matching canonical marker Item rows and capture receipt"]
fn installed_item_visit_matches_every_canonical_marker_row() -> TestResult {
    let archive = Archive::open_with_key(real_archive_path()?, Some(real_archive_key()?))?;
    let watch = ArchiveWatch::new(&archive);
    let build = archive.build().ok_or("Archive build required")?;
    let count = verified_count(build)?;
    let file = File::open(env::var("P4KX_ITEM_VISIT_ROWS")?)?;
    let mut expected = BufReader::new(file).lines();
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let summary = visit_items_from(
        &archive,
        &entry,
        CatalogRecordSelection::All,
        None,
        |index, item| -> TestResult {
            let line = expected.next().ok_or("SDK emitted an extra Item")??;
            let reference: Value = serde_json::from_str(&line)?;
            let record = forge
                .record(index)
                .ok_or("SDK Item has no original owner")?;
            let source = item.source().source();
            if source.record_index().value() != Some(&index)
                || source.guid().value() != Some(&record.guid())
                || source.record_path().value().copied() != Some(record.record_path()?)
            {
                return Err(format!("original Item identity differs at Record {index}").into());
            }
            let actual = serde_json::to_value(item)?;
            if let Some(path) = first_difference(&reference, &actual) {
                return Err(
                    format!("canonical Item differs at Record {index}, field {path}").into(),
                );
            }
            Ok(())
        },
    )?;
    if expected.next().transpose()?.is_some() || u64::try_from(summary.row_count)? != count {
        return Err("SDK and canonical Item counts differ".into());
    }
    watch.check()?;
    writeln!(
        std::io::stderr().lock(),
        "Item rows={} build={} unreadableHeaders={} unreadableBodies={} incompleteFields={}",
        summary.row_count,
        build.change_number(),
        summary.coverage.unreadable_headers.len(),
        summary.coverage.unreadable_bodies.len(),
        summary.coverage.incomplete_fields.len()
    )?;
    Ok(())
}

fn verified_count(build: &Build) -> Result<u64, Box<dyn std::error::Error>> {
    let reference = File::open(env::var("P4KX_ITEM_VISIT_CAPTURE")?)?;
    let receipt: Value = serde_json::from_reader(reference)?;
    let count = receipt
        .pointer("/counts/~1catalog~1items")
        .and_then(Value::as_u64)
        .ok_or("canonical Item row count is missing")?;
    if receipt
        .pointer("/build/changeNumber")
        .and_then(Value::as_str)
        != Some(build.change_number())
        || receipt.pointer("/build/buildId").and_then(Value::as_str) != Some(build.build_id())
        || count == 0
    {
        return Err("canonical capture must bind to the installed Archive Build".into());
    }
    Ok(count)
}
