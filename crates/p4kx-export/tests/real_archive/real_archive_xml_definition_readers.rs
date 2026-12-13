// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::ExportEntryCounts;
use p4kx_export::catalog_queries::DatasetAvailability;
use p4kx_export::catalog_queries::particle_libraries::{
    ParticleLibrarySelection, ParticleLibrarySnapshot, read_particle_libraries,
};
use p4kx_export::catalog_queries::subsumption_events::{
    SubsumptionEventSelection, SubsumptionEventSnapshot, read_subsumption_events,
};
use p4kx_extraction::{Archive, Build, FieldOrigin};

use crate::real_archive_catalog_table_parity::{TestResult, require_marker_inventory};

pub(super) fn read_particles(
    archive: &Archive,
    selection: ParticleLibrarySelection,
) -> TestResult<ParticleLibrarySnapshot> {
    let snapshot = read_particle_libraries(archive, selection, None)?;
    require_marker_inventory(&snapshot.source_inventory)?;
    require_complete_entries(
        archive,
        snapshot.build.as_ref(),
        snapshot.availability,
        &snapshot.directory,
        snapshot.entries,
        snapshot.rows.len(),
    )?;
    Ok(snapshot)
}

pub(super) fn read_events(
    archive: &Archive,
    selection: SubsumptionEventSelection<'_>,
) -> TestResult<SubsumptionEventSnapshot> {
    let snapshot = read_subsumption_events(archive, selection, None)?;
    require_marker_inventory(&snapshot.source_inventory)?;
    require_complete_entries(
        archive,
        snapshot.build.as_ref(),
        snapshot.availability,
        &snapshot.directory,
        snapshot.entries,
        snapshot.rows.len(),
    )?;
    if matches!(selection, SubsumptionEventSelection::All) && snapshot.lookup.is_some() {
        return Err("the All selection must not report an exact EventId lookup".into());
    }
    Ok(snapshot)
}

fn require_complete_entries(
    archive: &Archive,
    build: Option<&Build>,
    availability: DatasetAvailability,
    directory: &FieldOrigin,
    entries: ExportEntryCounts,
    rows: usize,
) -> TestResult {
    if build.is_none() || build != archive.build() || !directory.source_set_complete() {
        return Err("the XML query must bind to the exact Build and complete directory".into());
    }
    if !matches!(
        (availability, rows),
        (DatasetAvailability::Available, 1..) | (DatasetAvailability::Absent, 0)
    ) {
        return Err("unexpected XML availability for the reported rows".into());
    }
    let expected = ExportEntryCounts {
        selected: entries.selected,
        read_successful: entries.selected,
        projected: rows,
        intentionally_skipped: entries.intentionally_skipped,
        ..ExportEntryCounts::default()
    };
    if entries != expected
        || rows.checked_add(entries.intentionally_skipped) != Some(entries.selected)
    {
        return Err("the XML query did not account for each required read and projection".into());
    }
    Ok(())
}
