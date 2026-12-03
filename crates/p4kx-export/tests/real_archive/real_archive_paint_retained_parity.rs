// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::env;

use p4kx_export::catalog_queries::equipment::paints::{
    PaintCompatibilityRow, PaintCompatibilityVisitSummary,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use p4kx_extraction::{Archive, DataForgeEntry};

use crate::real_archive_catalog_table_parity::{
    DefinitionOwner, GuidHeaders, StreamedDefinitionDigests, TestResult, require_marker_inventory,
    wire_row, with_bound_measurement_from_producer,
};
use crate::real_archive_paint_visitor_sdk::PaintCensus;
use crate::real_archive_verification::print_line;

const PRODUCER: &str = "P4KX_PAINT_VISITOR_CATALOG_PRODUCER_REVISION";
const PATH: &str = "/paints";

#[test]
#[ignore = "same Build: configure the exact producer revision and completed Normal Full Catalog"]
fn installed_paint_visitor_matches_complete_catalog() -> TestResult {
    let producer = env::var(PRODUCER)?;
    with_bound_measurement_from_producer(&producer, |archive, measurement| {
        let scratch = tempfile::tempdir()?;
        let mut evidence = StreamedDefinitionDigests::new(scratch.path(), [DefinitionOwner::Paint]);
        evidence.prepare_marker_table(0)?;
        let summary = capture_visitor(archive, &mut evidence)?;
        evidence.record_availability(0, summary.availability)?;
        let expected = summary.row_count;
        drop(summary);
        let counts = evidence.compare_arrays_with_retained_origins(measurement, [PATH])?;
        if counts.rows != [expected] {
            return Err("the retained Catalog differs from the terminal Paint row census".into());
        }
        print_line(&format!(
            "complete Paint visitor parity: rows={} sourceUses={} physicalSources={}",
            counts.rows[0], counts.source_uses, counts.physical_sources,
        ));
        Ok(())
    })
}

fn capture_visitor(
    archive: &Archive,
    evidence: &mut StreamedDefinitionDigests<'_, 1>,
) -> TestResult<PaintCompatibilityVisitSummary> {
    let build = archive
        .build()
        .ok_or("the installed Archive has no Build")?;
    let mut census = PaintCensus::default();
    let entry = DataForgeEntry::read(archive)?;
    let mut headers = GuidHeaders::new(&entry)?;
    let session = CatalogQuerySession::from_entry(
        archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    let summary = session.parsed(None)?.visit_paint_compatibility(
        CatalogRecordSelection::All,
        None,
        |row| {
            census.observe(&row)?;
            observe_row(&mut headers, evidence, &row)
        },
    )?;
    census.check_complete(&summary, build)?;
    require_marker_inventory(&summary.source_inventory)?;
    evidence.retain_independent_header_inventory(&headers.inventory()?)?;
    Ok(summary)
}

fn observe_row(
    headers: &mut GuidHeaders<'_>,
    evidence: &mut StreamedDefinitionDigests<'_, 1>,
    row: &PaintCompatibilityRow<'_>,
) -> TestResult {
    let paint = row.paint();
    let item_use = headers
        .reference(row.record_index(), paint.item_guid())?
        .clone();
    for (ordinal, (guid, index)) in paint
        .ship_guids()
        .zip(row.ship_record_indices())
        .enumerate()
    {
        let use_ref = headers.reference(index, guid)?;
        evidence.require_addressed_origin(
            item_use.as_str(),
            format!("/fieldOrigins/~1shipGuids~1{ordinal}/sourceUsesRefs"),
            use_ref.as_str().to_owned(),
        );
    }
    evidence.retain_addressed_marker_row(0, wire_row(paint)?, item_use.as_str())
}
