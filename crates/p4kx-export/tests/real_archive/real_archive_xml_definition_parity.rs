// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;
use std::env;

use p4kx_export::ExportEntryCounts;
use p4kx_export::catalog_queries::DatasetAvailability;
use p4kx_export::catalog_queries::particle_libraries::{
    ParticleLibrary, ParticleLibrarySelection, ParticleLibrarySnapshot, read_particle_libraries,
};
use p4kx_export::catalog_queries::subsumption_events::{
    SubsumptionEventLookup, SubsumptionEventSelection, SubsumptionEventSnapshot,
    read_subsumption_events,
};
use p4kx_extraction::{Archive, Build, FieldOrigin, Guid};
use serde::Serialize;
use sha2::{Digest as _, Sha256};

use crate::real_archive_catalog_table_parity::{
    DefinitionOwner, StreamedDefinitionDigests, TestResult, require_marker_inventory,
    with_bound_measurement_from_producer,
};
use crate::real_archive_marker_sequence::{self as markers, EntryClaim};
use crate::real_archive_scoped_equipment_sdk::equipment_input;
use crate::real_archive_verification::print_line;

const PARTICLES: &str = "/definitions/particleLibraries";
const EVENTS: &str = "/definitions/subsumptionEvents";

#[test]
#[ignore = "same Build: configure the installed Archive and sealed Normal Full producer"]
fn installed_archive_xml_definitions_match_one_complete_catalog() -> TestResult {
    let producer = env::var("P4KX_XML_DEFINITION_CATALOG_PRODUCER_REVISION")?;
    let claims = with_bound_measurement_from_producer(&producer, |archive, measurement| {
        let scratch = tempfile::tempdir()?;
        let mut proof = StreamedDefinitionDigests::new(
            scratch.path(),
            [DefinitionOwner::Entry, DefinitionOwner::Entry],
        );
        let (particles, particle_lookups) = {
            let snapshot = read_particles(archive, ParticleLibrarySelection::All)?;
            proof.retain(
                0,
                snapshot.availability,
                &snapshot.rows,
                &snapshot.source_inventory,
            )?;
            (
                particle_claim(&snapshot)?,
                verify_particle_lookup(archive, &snapshot.rows)?,
            )
        };
        let (events, event_lookups) = {
            let snapshot = read_events(archive, SubsumptionEventSelection::All)?;
            proof.retain(
                1,
                snapshot.availability,
                &snapshot.rows,
                &snapshot.source_inventory,
            )?;
            (
                event_claim(&snapshot)?,
                verify_event_lookups(archive, &snapshot)?,
            )
        };
        let counts =
            proof.compare_tables_with_retained_origins(measurement, [PARTICLES, EVENTS])?;
        let matched = event_lookups.matched();
        print_line(&format!("xmlLookupCoverage={}", event_lookups.report()));
        print_line(&format!(
            "Archive XML definition parity: rows={:?} particleLookups={particle_lookups} eventIdLookups={matched} sourceUses={} physicalSources={}",
            counts.rows, counts.source_uses, counts.physical_sources,
        ));
        Ok([particles, events])
    })?;
    for claim in claims {
        claim.report();
    }
    Ok(())
}

#[test]
#[ignore = "standalone cold query: configure the installed Archive and one exact dataset path"]
fn installed_archive_xml_definition_cold_query() -> TestResult {
    let dataset = env::var("P4KX_XML_DEFINITION_SDK_COLD_DATASET")?;
    equipment_input::with_archive(|archive| {
        let (availability, rows) = match dataset.as_str() {
            PARTICLES => {
                let snapshot = read_particles(archive, ParticleLibrarySelection::All)?;
                (snapshot.availability, snapshot.rows.len())
            }
            EVENTS => {
                let snapshot = read_events(archive, SubsumptionEventSelection::All)?;
                (snapshot.availability, snapshot.rows.len())
            }
            _ => return Err("configure one exact Archive XML definition dataset path".into()),
        };
        print_line(&format!(
            "Archive XML definition SDK: dataset={dataset} availability={availability:?} rows={rows} sourceUses=0 physicalSources=0",
        ));
        Ok(())
    })
}

#[test]
#[ignore = "installed Archive: verify one complete XML route against its retained marker claim"]
fn installed_xml_marker_cold_query() -> TestResult {
    markers::cold(cold_claim)
}

fn cold_claim(archive: &Archive, dataset: &str) -> TestResult<EntryClaim> {
    match dataset {
        PARTICLES => particle_claim(&read_particles(archive, ParticleLibrarySelection::All)?),
        EVENTS => event_claim(&read_events(archive, SubsumptionEventSelection::All)?),
        _ => Err("expected one exact XML definition dataset path".into()),
    }
}

fn particle_claim(snapshot: &ParticleLibrarySnapshot) -> TestResult<EntryClaim> {
    EntryClaim::for_rows(
        PARTICLES,
        snapshot.build.as_ref(),
        snapshot.availability,
        snapshot.entries,
        &snapshot.rows,
    )
}

fn event_claim(snapshot: &SubsumptionEventSnapshot) -> TestResult<EntryClaim> {
    EntryClaim::for_rows(
        EVENTS,
        snapshot.build.as_ref(),
        snapshot.availability,
        snapshot.entries,
        &snapshot.rows,
    )
}

fn read_particles(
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

fn read_events(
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

fn verify_particle_lookup(archive: &Archive, rows: &[ParticleLibrary]) -> TestResult<usize> {
    let Some(canonical) = rows.first() else {
        return Ok(0);
    };
    let snapshot = read_particles(
        archive,
        ParticleLibrarySelection::EntryIndex(canonical.identity().entry_index()),
    )?;
    let [row] = snapshot.rows.as_slice() else {
        return Err("the requested particle Entry must have exactly one original row".into());
    };
    if fingerprint(row)? != fingerprint(canonical)? {
        return Err("the requested particle Entry differs from the canonical All row".into());
    }
    Ok(1)
}

#[derive(Debug, PartialEq, Eq)]
struct EventLookups {
    unique: Option<Guid>,
    ambiguous: Option<Guid>,
    not_found: Guid,
}

impl EventLookups {
    fn matched(&self) -> usize {
        usize::from(self.unique.is_some()) + usize::from(self.ambiguous.is_some())
    }

    fn report(&self) -> serde_json::Value {
        serde_json::json!({
            "unique": self.unique.map(|id| id.to_string()),
            "ambiguous": self.ambiguous.map(|id| id.to_string()),
            "notFound": self.not_found.to_string(),
        })
    }
}

fn verify_event_lookups(
    archive: &Archive,
    all: &SubsumptionEventSnapshot,
) -> TestResult<EventLookups> {
    let mut ids = BTreeMap::new();
    for row in &all.rows {
        for event in row.events() {
            if let Some(id) = event.id().value() {
                *ids.entry(id.get()).or_insert(0_usize) += 1;
            }
        }
    }
    let unique = ids
        .iter()
        .find_map(|(&id, &count)| (count == 1).then_some(id));
    let ambiguous = ids
        .iter()
        .find_map(|(&id, &count)| (count > 1).then_some(id));
    let not_found = (1..=u128::MAX)
        .map(|candidate| Guid::from_stored(candidate.to_le_bytes()))
        .find(|id| !ids.contains_key(id))
        .ok_or("no absent EventId available")?;
    if let Some(id) = unique {
        verify_event_lookup(archive, all, id, SubsumptionEventLookup::Unique)?;
    }
    if let Some(id) = ambiguous {
        verify_event_lookup(archive, all, id, SubsumptionEventLookup::Ambiguous)?;
    }
    verify_event_lookup(archive, all, not_found, SubsumptionEventLookup::NotFound)?;
    Ok(EventLookups {
        unique,
        ambiguous,
        not_found,
    })
}

fn verify_event_lookup(
    archive: &Archive,
    all: &SubsumptionEventSnapshot,
    id: Guid,
    expected: SubsumptionEventLookup,
) -> TestResult {
    let mut matching_documents = Vec::new();
    for row in &all.rows {
        if row
            .events()
            .iter()
            .any(|event| event.id().value().is_some_and(|value| value.get() == id))
        {
            matching_documents.push(fingerprint(row)?);
        }
    }
    let snapshot = read_events(archive, SubsumptionEventSelection::EventId(id))?;
    if snapshot.entries.selected != all.entries.selected {
        return Err("EventId lookup must account for every candidate in All".into());
    }
    let actual = snapshot
        .rows
        .iter()
        .map(fingerprint)
        .collect::<TestResult<Vec<_>>>()?;
    if snapshot.lookup != Some(expected) || actual != matching_documents {
        return Err(
            "EventId lookup differs from the original declarations and documents in All".into(),
        );
    }
    Ok(())
}

fn fingerprint(row: &impl Serialize) -> TestResult<[u8; 32]> {
    Ok(Sha256::digest(serde_json::to_vec(row)?).into())
}

#[test]
fn archive_xml_sdk_witness_checks_exact_entry_and_event_id_lookups() -> TestResult {
    use p4kx_testkit::{ArchiveBuilder, TestEntry, write_build_manifest};

    const SHARED: &str = "00000000-0000-4000-8000-000000000001";
    const UNIQUE: &str = "00000000-0000-4000-8000-000000000002";
    let scratch = tempfile::tempdir()?;
    write_build_manifest(scratch.path(), "sc-fixture", "1.0.0", "10000001", "fixture")?;
    let archive_path = scratch.path().join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored(
            "Data/Libs/Particles/kept.xml",
            "<ParticleLibrary><Particle Name='Fixture'/></ParticleLibrary>",
        ))
        .entry(TestEntry::stored(
            "Data/Libs/Particles/skipped.xml",
            "<OtherRoot/>",
        ))
        .entry(TestEntry::stored(
            "Data/Libs/Subsumption/Events/first.xml",
            format!("<Subsumption><Event ID='{SHARED}' Name='First'/><Event ID='{UNIQUE}' Name='Single'/></Subsumption>"),
        ))
        .entry(TestEntry::stored(
            "Data/Libs/Subsumption/Events/second.xml",
            format!("<Subsumption><Event ID='{SHARED}' Name='Second'/></Subsumption>"),
        ).encrypted())
        .write_to(&archive_path)?;
    let archive = Archive::open_with_key(archive_path, Some(p4kx_testkit::test_key()))?;
    let particles = read_particles(&archive, ParticleLibrarySelection::All)?;
    assert_eq!(
        cold_claim(&archive, PARTICLES)?,
        particle_claim(&particles)?,
        "the cold query retains skipped Entry counts and the selected particle markers",
    );
    assert_eq!(
        verify_particle_lookup(&archive, &particles.rows)?,
        1,
        "an exact particle Entry matches its All row despite an intentional XML skip",
    );
    let events = read_events(&archive, SubsumptionEventSelection::All)?;
    assert_eq!(
        cold_claim(&archive, EVENTS)?,
        event_claim(&events)?,
        "the cold query retains both physical documents and their encryption markers",
    );
    assert!(
        cold_claim(&archive, "/shops").is_err(),
        "an unrelated dataset must fail"
    );
    let lookups = verify_event_lookups(&archive, &events)?;
    assert_eq!(lookups.matched(), 2, "both positive cases were checked");
    assert_eq!(
        lookups.report(),
        serde_json::json!({
            "unique": UNIQUE,
            "ambiguous": SHARED,
            "notFound": lookups.not_found.to_string(),
        }),
        "the receipt identifies each verified lookup separately",
    );
    Ok(())
}

#[test]
fn event_lookup_evidence_distinguishes_single_document_cases() -> TestResult {
    use p4kx_testkit::{ArchiveBuilder, TestEntry, write_build_manifest};

    let first = Guid::from_stored(1_u128.to_le_bytes());
    let second = Guid::from_stored(2_u128.to_le_bytes());
    let declaration = format!("<Event ID='{first}' Name='Example'/>");
    for (count, unique, ambiguous, not_found) in [
        (0, None, None, first),
        (1, Some(first), None, second),
        (2, None, Some(first), second),
    ] {
        let scratch = tempfile::tempdir()?;
        write_build_manifest(scratch.path(), "sc-fixture", "1.0.0", "10000001", "fixture")?;
        let path = scratch.path().join("Data.p4k");
        ArchiveBuilder::new()
            .entry(TestEntry::stored(
                "Data/Libs/Subsumption/Events/only.xml",
                format!("<Subsumption>{}</Subsumption>", declaration.repeat(count)),
            ))
            .write_to(&path)?;
        let archive = Archive::open_with_key(path, Some(p4kx_testkit::test_key()))?;
        let mut all = read_events(&archive, SubsumptionEventSelection::All)?;
        let proof = verify_event_lookups(&archive, &all)?;
        assert_eq!(
            proof,
            EventLookups {
                unique,
                ambiguous,
                not_found
            },
            "count declarations within the document and probe a genuinely absent ID",
        );
        assert_eq!(proof.matched(), count.min(1), "absence is a separate check");
        all.entries.selected += 1;
        assert!(
            verify_event_lookup(&archive, &all, not_found, SubsumptionEventLookup::NotFound)
                .is_err(),
            "an incomplete search cannot establish absence",
        );
    }
    Ok(())
}
