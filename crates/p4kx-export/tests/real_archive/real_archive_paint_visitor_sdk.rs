// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashSet;
use std::time::Instant;

use p4kx_export::catalog_queries::equipment::EquipmentDependencyCoverage;
use p4kx_export::catalog_queries::equipment::paints::{
    PaintCompatibilityRow, PaintCompatibilityVisitSummary,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, DatasetAvailability,
};
use p4kx_extraction::{Archive, Build, DataForgeEntry, FieldOrigin, FieldPath};
use serde::Serialize;

use crate::real_archive_catalog_table_parity::{TestResult, require_marker_inventory};
use crate::real_archive_marker_sequence::{self as markers, MarkerSequence, RecordClaim};
use crate::real_archive_scoped_equipment_sdk::{component_family_parity, equipment_input};
use crate::real_archive_verification::print_line;

#[path = "real_archive_paint_reduced_digest.rs"]
mod reduced_digest;

#[test]
#[ignore = "installed Archive: configure the exact Build"]
fn installed_paint_visitor_cold_all() -> TestResult {
    equipment_input::with_archive(|archive| {
        let build = archive
            .build()
            .ok_or("the installed Archive has no Build")?;
        let clock = Instant::now();
        let mut census = PaintCensus::default();
        let session =
            CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let summary = session.parsed(None)?.visit_paint_compatibility(
            CatalogRecordSelection::All,
            None,
            |row| census.observe(&row),
        )?;
        let elapsed = clock.elapsed().as_millis();
        census.check_complete(&summary, build)?;
        let inventory = &summary.source_inventory;
        let uses = inventory.use_count();
        let sources = inventory.source_count();
        require_marker_inventory(inventory)?;
        print_line(&format!(
            "Paint visitor SDK cold: build={} mode=markers-only rows={} matchedRows={} links={} skippedPaintLeftovers={} sourceUses={uses} physicalSources={sources} elapsedMillis={elapsed}",
            build.change_number(),
            summary.row_count,
            census.matched,
            census.links,
            summary.paint_records.skipped_leftovers,
        ));
        Ok(())
    })
}

pub(super) const PATH: &str = "/paints";

#[test]
#[ignore = "installed Archive: verify the complete Paint visitor in a separate SDK process"]
fn installed_paint_marker_cold_query() -> TestResult {
    markers::cold_records(PATH, |archive| {
        let entry = DataForgeEntry::read(archive)?;
        let (_, claim) = marked_visit(archive, &entry, |_| Ok(()))?;
        Ok(claim)
    })
}

pub(super) fn marked_visit(
    archive: &Archive,
    entry: &DataForgeEntry,
    mut retain: impl FnMut(&PaintCompatibilityRow<'_>) -> TestResult,
) -> TestResult<(PaintCompatibilityVisitSummary, RecordClaim)> {
    let build = archive
        .build()
        .ok_or("the installed Archive has no Build")?;
    let session = CatalogQuerySession::from_entry(
        archive,
        entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    let mut census = PaintCensus::default();
    let mut sequence = MarkerSequence::default();
    let summary = session.parsed(None)?.visit_paint_compatibility(
        CatalogRecordSelection::All,
        None,
        |row| {
            census.observe(&row)?;
            observe_addressed(
                &mut sequence,
                row.record_index(),
                row.ship_record_indices(),
                row.paint(),
            )?;
            retain(&row)
        },
    )?;
    census.check_complete(&summary, build)?;
    require_marker_inventory(&summary.source_inventory)?;
    let claim = RecordClaim::new(
        PATH,
        Some(build),
        summary.paint_records.skipped_leftovers,
        sequence,
    )?;
    Ok((summary, claim))
}

fn observe_addressed(
    sequence: &mut MarkerSequence,
    owner: u32,
    links: impl Iterator<Item = u32>,
    paint: &impl Serialize,
) -> TestResult {
    sequence.observe(&(owner, links.collect::<Vec<_>>(), paint))
}

#[test]
fn paint_claim_distinguishes_physical_owners_and_ordered_ship_links() -> TestResult {
    let claim = |owner, links: [u32; 2]| {
        let mut sequence = MarkerSequence::default();
        observe_addressed(&mut sequence, owner, links.into_iter(), &"same paint")?;
        sequence.record_value(PATH, ["123", "1.0", "fixture", "id"], 0)
    };
    let expected = claim(1, [2, 3])?;
    assert_ne!(claim(4, [2, 3])?, expected, "different physical owner");
    assert_ne!(claim(1, [3, 2])?, expected, "different physical link order");
    Ok(())
}

#[derive(Default)]
pub(super) struct PaintCensus {
    owners: HashSet<u32>,
    previous: Option<(String, u32)>,
    matched: usize,
    links: usize,
}

impl PaintCensus {
    pub(super) fn check_complete(
        &self,
        summary: &PaintCompatibilityVisitSummary,
        build: &Build,
    ) -> TestResult {
        component_family_parity::require_complete(
            PATH,
            summary.availability,
            summary.row_count,
            &summary.paint_records,
        )?;
        if summary.build.as_ref() != Some(build)
            || !matches!(summary.availability, DatasetAvailability::Available)
            || summary.row_count != self.owners.len()
            || self.matched == 0
            || self.links == 0
            || summary.ship_records.is_none()
            || !summary.is_complete()
            || !summary
                .vehicle_dependencies
                .as_ref()
                .is_some_and(EquipmentDependencyCoverage::is_complete)
        {
            return Err("the Paint visitor did not establish the complete installed fleet".into());
        }
        Ok(())
    }

    pub(super) fn observe(&mut self, row: &PaintCompatibilityRow<'_>) -> TestResult {
        let paint = row.paint();
        let owner = (paint.item_guid().to_string(), row.record_index());
        if self.previous.as_ref().is_some_and(|prior| prior >= &owner)
            || !self.owners.insert(owner.1)
        {
            return Err("Paint owners are duplicated or outside canonical order".into());
        }
        self.previous = Some(owner);
        check_origin(paint.item_guid_origin())?;

        let guids = paint.ship_guids();
        let indices = row.ship_record_indices();
        let links = guids.len();
        let origins = paint.ship_guid_origins();
        if indices.len() != links || origins.iter().count() != links {
            return Err(
                "Paint Ship positions and addressed origins must align with the GUIDs".into(),
            );
        }
        let mut previous = None;
        for (ordinal, (guid, index)) in guids.zip(indices).enumerate() {
            let ship = (guid.to_string(), index);
            if previous.as_ref().is_some_and(|prior| prior >= &ship) || index == row.record_index()
            {
                return Err(
                    "Paint Ship links must follow canonical GUID and physical Record order".into(),
                );
            }
            previous = Some(ship);
            let path = FieldPath::parse(&format!("/shipGuids/{ordinal}"))?;
            let origin = origins
                .get(&path)
                .ok_or("a Paint link lacks its addressed origin")?;
            check_origin(origin)?;
        }
        self.matched += usize::from(links > 0);
        self.links += links;
        Ok(())
    }
}

fn check_origin(origin: &FieldOrigin) -> TestResult {
    if !origin.source_set_complete()
        || origin.contains_encrypted_source().is_none()
        || !origin.source_uses_refs().is_empty()
    {
        return Err(
            "the Paint field must retain the known encryption marker without source-use IDs".into(),
        );
    }
    Ok(())
}
