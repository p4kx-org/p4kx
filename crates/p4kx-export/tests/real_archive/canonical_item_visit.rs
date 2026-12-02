// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeSet;
use std::env;
use std::fs::File;
use std::io::{BufRead as _, BufReader, Write as _};

use p4kx_export::catalog_queries::equipment::{Item, ItemVisitSummary};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ProvenanceMode,
};
use p4kx_extraction::{Archive, ArchiveWatch, Build, DataForge, DataForgeEntry, SourceValueState};
use p4kx_testkit::{real_archive_key, real_archive_path};
use serde_json::Value;

use crate::real_archive_catalog_table_parity::{TestResult, first_difference};

#[test]
#[ignore = "real Archive: requires matching canonical marker Item rows and capture receipt"]
fn installed_item_visit_matches_every_canonical_marker_row() -> TestResult {
    verify_rows(ProvenanceMode::MarkersOnly)
}

#[test]
#[ignore = "real Archive: requires original Full canonical Item rows and capture receipt"]
fn installed_item_visit_matches_every_canonical_full_row() -> TestResult {
    verify_rows(ProvenanceMode::Full)
}

fn verify_rows(mode: ProvenanceMode) -> TestResult {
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
    )?
    .with_provenance_mode(mode);
    let mut observed_sets = BTreeSet::new();
    let mut compared = 0_usize;
    let summary = session.visit_items(
        CatalogRecordSelection::All,
        None,
        |index, item| -> TestResult {
            let line = expected.next().ok_or("SDK emitted an extra Item")??;
            compare_row(&identities, index, item, &line, historical)?;
            observed_sets.extend(item.variant_source_use_set_ref());
            compared += 1;
            if compared.is_multiple_of(4096) {
                writeln!(std::io::stderr().lock(), "Item rows compared={compared}")?;
            }
            Ok(())
        },
    )?;
    if expected.next().transpose()?.is_some() || u64::try_from(summary.row_count)? != count {
        return Err("SDK and canonical Item counts differ".into());
    }
    watch.check()?;
    verify_provenance(build.change_number(), mode, &summary, observed_sets)
}

fn verify_provenance(
    change: &str,
    mode: ProvenanceMode,
    summary: &ItemVisitSummary,
    observed_sets: BTreeSet<u32>,
) -> TestResult {
    let uses = summary.provenance.inventory().use_count();
    let sets = summary.provenance.variant_source_use_sets();
    if mode == ProvenanceMode::Full
        && (uses == 0
            || !sets
                .iter_sets()
                .map(p4kx_export::VariantSourceUseSet::id)
                .eq(observed_sets))
    {
        return Err("Full Item rows and terminal provenance disagree".into());
    }

    writeln!(
        std::io::stderr().lock(),
        "Item rows={} build={} uses={uses} sets={} unreadableHeaders={} unreadableBodies={} incompleteFields={}",
        summary.row_count,
        change,
        sets.iter_sets().len(),
        summary.coverage.unreadable_headers.len(),
        summary.coverage.unreadable_bodies.len(),
        summary.coverage.incomplete_fields.len()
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
