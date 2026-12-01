// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{HashMap, hash_map::Entry};
use std::env;
use std::slice;

use p4kx_export::catalog_queries::equipment::paints::{
    PaintCompatibilityRow, PaintCompatibilityVisitSummary,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogRecordSelection, ProvenanceMode,
};
use p4kx_extraction::{
    Archive, DataForge, DataForgeEntry, DataForgeOrigin, FieldPath, Guid, InputScope, SourceInput,
    SourceLocation, SourceScope, SourceUseRef, SourceUseRole, SourceUses,
};

use crate::real_archive_catalog_table_parity::{
    DefinitionOwner, StreamedDefinitionDigests, TestResult, wire_row,
    with_bound_measurement_from_producer,
};
use crate::real_archive_paint_visitor_sdk::PaintCensus;
use crate::real_archive_scoped_equipment_sdk::equipment_input;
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
        let summary = capture_visitor(archive, &mut evidence)?;
        evidence.record_availability(0, summary.availability)?;
        evidence.retain_terminal_inventory(&summary.source_inventory)?;
        let expected = summary.row_count;
        drop(summary);
        let counts = evidence.compare_arrays(measurement, [PATH])?;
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
    let session = equipment_input::full_source_session_from(
        archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
    )?;
    let summary = session.parsed(None)?.visit_paint_compatibility(
        CatalogRecordSelection::All,
        None,
        |row| {
            headers.check_row(&row)?;
            evidence.retain_pending_row(0, wire_row(row.paint())?)?;
            census.observe(&row, ProvenanceMode::Full)
        },
    )?;
    census.check_complete(&summary, build)?;
    if summary.source_inventory.provenance_mode() != ProvenanceMode::Full {
        return Err("the Paint comparison requires original Full evidence".into());
    }
    Ok(summary)
}

struct GuidHeaders<'source> {
    original: DataForge<'source>,
    dataforge: SourceScope,
    references: HashMap<u32, SourceUseRef>,
}

impl<'source> GuidHeaders<'source> {
    fn new(entry: &'source DataForgeEntry) -> TestResult<Self> {
        let DataForgeOrigin::Archive(origin) = entry.origin() else {
            return Err("the DataForge Entry has no original Archive binding".into());
        };
        let uses = SourceUses::with_provenance_mode(ProvenanceMode::Full);
        let dataforge = uses.observe(SourceInput::Archive(origin), InputScope::Payload)?;
        Ok(Self {
            original: entry.open()?,
            dataforge,
            references: HashMap::new(),
        })
    }

    fn check_row(&mut self, row: &PaintCompatibilityRow<'_>) -> TestResult {
        let paint = row.paint();
        let paint_header = self.reference(row.record_index(), paint.item_guid())?;
        if paint.item_guid_origin().source_uses_refs() != slice::from_ref(paint_header) {
            return Err("a Paint identity differs from its original GUID header".into());
        }
        let links = paint.ship_guid_origins();
        for (ordinal, (guid, record_index)) in paint
            .ship_guids()
            .zip(row.ship_record_indices())
            .enumerate()
        {
            let mut path = FieldPath::parse("/shipGuids")?;
            path.push_index(ordinal)?;
            let origin = links
                .get(&path)
                .ok_or("a Paint link lacks its addressed origin")?;
            if !origin
                .source_uses_refs()
                .contains(self.reference(record_index, guid)?)
            {
                return Err(
                    "a Paint link lacks the GUID header of the reported Ship Record".into(),
                );
            }
        }
        Ok(())
    }

    fn reference(&mut self, record_index: u32, guid: Guid) -> TestResult<&SourceUseRef> {
        if self
            .original
            .record(record_index)
            .is_none_or(|record| record.guid() != guid)
        {
            return Err("a Paint or Ship position differs from its stored Record GUID".into());
        }
        let reference = match self.references.entry(record_index) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => entry.insert(
                self.dataforge
                    .at(
                        SourceLocation::Subresource {
                            namespace: "dataforgeRecordHeader".to_owned(),
                            indices: vec![u64::from(record_index)],
                            field: "guid".to_owned(),
                        },
                        SourceUseRole::Payload,
                    )?
                    .reference()
                    .clone(),
            ),
        };
        Ok(reference)
    }
}
