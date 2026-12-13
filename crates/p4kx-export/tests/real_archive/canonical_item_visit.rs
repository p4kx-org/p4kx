// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::env;
use std::fs::File;
use std::io::{BufRead as _, BufReader, Write as _};

use p4kx_export::catalog_queries::equipment::{Item, ItemWithDefaultMountsVisitSummary};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use p4kx_extraction::{Archive, ArchiveWatch, Build, DataForge, DataForgeEntry, SourceValueState};
use p4kx_testkit::{real_archive_key, real_archive_path};
use serde_json::Value;

use crate::real_archive_catalog_table_parity::{TestResult, first_difference};

#[test]
#[ignore = "real Archive: requires matching canonical marker Item rows and capture receipt"]
fn installed_item_visit_matches_every_canonical_marker_row() -> TestResult {
    let archive = Archive::open_with_key(real_archive_path()?, Some(real_archive_key()?))?;
    let watch = ArchiveWatch::new(&archive);
    let build = archive.build().ok_or("Archive build required")?;
    let (count, historical) = verified_capture(build)?;
    let file = File::open(env::var("P4KX_ITEM_VISIT_ROWS")?)?;
    let mut expected = BufReader::new(file).lines();
    let entry = DataForgeEntry::read(&archive)?;
    let identities = entry.open()?;
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    let mut compared = 0_usize;
    let compare = |index, item: &Item<'_>| -> TestResult {
        let line = expected.next().ok_or("SDK emitted an extra Item")??;
        compare_row(&identities, index, item, &line, historical)?;
        if item.variant_source_use_set_ref().is_some()
            || !item.variant_failed_source_uses().is_empty()
        {
            return Err("the SDK returned detailed variant evidence".into());
        }
        compared += 1;
        if compared.is_multiple_of(4096) {
            writeln!(std::io::stderr().lock(), "Item rows compared={compared}")?;
        }
        Ok(())
    };
    let summary = if historical {
        session.visit_items(CatalogRecordSelection::All, None, compare)?
    } else {
        let result =
            session.visit_items_with_default_mounts(CatalogRecordSelection::All, None, compare)?;
        report_fleet(&result)?;
        result.items
    };
    if expected.next().transpose()?.is_some() || u64::try_from(summary.row_count)? != count {
        return Err("SDK and canonical Item counts differ".into());
    }
    watch.check()?;
    let inventory = summary.provenance.inventory();
    if inventory.use_count() != 0
        || inventory.source_count() != 0
        || !summary.provenance.variant_source_use_sets().is_empty()
    {
        return Err("the marker visit returned an original source inventory".into());
    }
    writeln!(
        std::io::stderr().lock(),
        "Item rows={} build={} uses={} sets=0 unreadableHeaders={} unreadableBodies={} incompleteFields={}",
        summary.row_count,
        build.change_number(),
        inventory.use_count(),
        summary.coverage.unreadable_headers.len(),
        summary.coverage.unreadable_bodies.len(),
        summary.coverage.incomplete_fields.len()
    )?;
    Ok(())
}

fn report_fleet(result: &ItemWithDefaultMountsVisitSummary) -> TestResult {
    if result.fleet.row_count != result.mounts.vehicle_records {
        return Err("vehicle and observed mount scopes differ".into());
    }
    writeln!(
        std::io::stderr().lock(),
        "Fleet owners={} rows={} observed={} dependenciesComplete={}",
        result.fleet.owner_count,
        result.fleet.row_count,
        result.mounts.vehicle_records,
        result.fleet.dependencies_complete
    )?;
    Ok(())
}

fn compare_row(
    forge: &DataForge<'_>,
    index: u32,
    item: &Item<'_>,
    line: &str,
    historical: bool,
) -> TestResult {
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
    let reference: Value = serde_json::from_str(line)?;
    let mut actual = serde_json::to_value(item)?;
    if historical {
        let mounts = item.default_mount_editability();
        if reference.get("defaultMountEditability").is_some()
            || mounts.state() != SourceValueState::Unreadable
            || mounts.origin().source_set_complete()
            || mounts.origin().contains_encrypted_source().is_some()
        {
            return Err("historical comparison requires an unsurveyed SDK fleet and a producer without mount data".into());
        }
        actual
            .as_object_mut()
            .and_then(|row| row.remove("defaultMountEditability"))
            .ok_or("the current SDK row must expose mount scope")?;
    }
    if let Some(path) = first_difference(&reference, &actual) {
        return Err(format!("canonical Item differs at Record {index}, field {path}").into());
    }
    Ok(())
}

fn verified_capture(build: &Build) -> TestResult<(u64, bool)> {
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
    let historical = env::var("P4KX_ITEM_VISIT_BEFORE_MOUNT_FRAME").ok();
    if let Some(frame) = &historical
        && (frame.len() != 64 || receipt.get("frameSha256").and_then(Value::as_str) != Some(frame))
    {
        return Err("historical scope must identify this exact sealed producer frame".into());
    }
    Ok((count, historical.is_some()))
}
