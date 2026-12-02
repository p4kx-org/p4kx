// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashSet;
use std::env;
use std::time::Instant;

use p4kx_export::catalog_queries::equipment::EquipmentDependencyCoverage;
use p4kx_export::catalog_queries::equipment::paints::{
    PaintCompatibilityRow, PaintCompatibilityVisitSummary,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, DatasetAvailability,
    ProvenanceMode,
};
use p4kx_extraction::{Build, FieldOrigin, FieldPath};

use crate::real_archive_catalog_table_parity::TestResult;
use crate::real_archive_scoped_equipment_sdk::{component_family_parity, equipment_input};
use crate::real_archive_verification::print_line;

#[path = "real_archive_paint_reduced_digest.rs"]
mod reduced_digest;

const MODE: &str = "P4KX_PAINT_VISITOR_MODE";

#[test]
#[ignore = "installed Archive: configure the exact Build and Paint provenance mode"]
fn installed_paint_visitor_cold_all() -> TestResult {
    let mode_name = env::var(MODE)?;
    let mode = match mode_name.as_str() {
        "full" => ProvenanceMode::Full,
        "markers-only" => ProvenanceMode::MarkersOnly,
        _ => return Err("configure P4KX_PAINT_VISITOR_MODE as full or markers-only".into()),
    };
    equipment_input::with_archive(|archive| {
        let build = archive
            .build()
            .ok_or("the installed Archive has no Build")?;
        let clock = Instant::now();
        let mut census = PaintCensus::default();
        let session =
            CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?
                .with_provenance_mode(mode);
        let summary = session.parsed(None)?.visit_paint_compatibility(
            CatalogRecordSelection::All,
            None,
            |row| census.observe(&row, mode),
        )?;
        let elapsed = clock.elapsed().as_millis();
        census.check_complete(&summary, build)?;
        let inventory = &summary.source_inventory;
        let uses = inventory.use_count();
        let sources = inventory.source_count();
        if inventory.provenance_mode() != mode
            || (mode == ProvenanceMode::Full && (uses == 0 || sources == 0))
            || (mode == ProvenanceMode::MarkersOnly && (uses != 0 || sources != 0))
        {
            return Err(
                "the installed Paint inventory differs from the requested provenance mode".into(),
            );
        }
        print_line(&format!(
            "Paint visitor SDK cold: build={} mode={mode_name} rows={} matchedRows={} links={} skippedPaintLeftovers={} sourceUses={uses} physicalSources={sources} elapsedMillis={elapsed}",
            build.change_number(),
            summary.row_count,
            census.matched,
            census.links,
            summary.paint_records.skipped_leftovers,
        ));
        Ok(())
    })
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
            "/paints",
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

    pub(super) fn observe(
        &mut self,
        row: &PaintCompatibilityRow<'_>,
        mode: ProvenanceMode,
    ) -> TestResult {
        let paint = row.paint();
        let owner = (paint.item_guid().to_string(), row.record_index());
        if self.previous.as_ref().is_some_and(|prior| prior >= &owner)
            || !self.owners.insert(owner.1)
        {
            return Err("Paint owners are duplicated or outside canonical order".into());
        }
        self.previous = Some(owner);
        check_origin(paint.item_guid_origin(), mode)?;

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
            check_origin(origin, mode)?;
        }
        self.matched += usize::from(links > 0);
        self.links += links;
        Ok(())
    }
}

fn check_origin(origin: &FieldOrigin, mode: ProvenanceMode) -> TestResult {
    let has_references = !origin.source_uses_refs().is_empty();
    if !origin.source_set_complete()
        || origin.contains_encrypted_source().is_none()
        || has_references != (mode == ProvenanceMode::Full)
    {
        return Err("a Paint field lacks the complete origin required by its profile".into());
    }
    Ok(())
}
