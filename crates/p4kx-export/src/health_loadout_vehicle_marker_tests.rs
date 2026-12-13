// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::Path;
use std::sync::Arc;

use p4kx_extraction::{
    Archive, EntryOrigin, FieldOrigin, InputScope, ProvenanceMode, SourceEvidenceError,
    SourceInput, SourceLocation, SourceUse, SourceUseRole, SourceUses,
};
use p4kx_testkit::{ArchiveBuilder, TestEntry};

use super::{VehicleXmlInputs, VehicleXmlSites};
use crate::CatalogError;
use crate::build::original_input::test_support::TestResult;
use crate::catalog_read::original::{EntryFrame, OriginalDatum};

fn vehicle_files(directory: &Path) -> TestResult<(Archive, [EntryOrigin; 2])> {
    let path = directory.join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Clear.xml", "<Vehicle/>"))
        .entry(TestEntry::stored("Data/Protected.xml", "<Modifications/>").encrypted())
        .write_to(&path)?;
    let archive = Archive::open_with_key(path, Some(p4kx_testkit::test_key()))?;
    let [clear, protected] = archive.entries() else {
        return Err("expected clear and encrypted vehicle files".into());
    };
    let clear = archive.entry_origin(clear).ok_or("clear XML origin")?;
    let protected = archive
        .entry_origin(protected)
        .ok_or("encrypted XML origin")?;
    Ok((archive, [clear, protected]))
}

fn separately_observed_inputs(
    sources: &SourceUses,
    entry: &EntryOrigin,
) -> Result<VehicleXmlInputs, CatalogError> {
    let input = SourceInput::Archive(entry);
    Ok(VehicleXmlInputs {
        directory: sources.observe(input, InputScope::ArchiveDirectoryMetadata)?,
        payload: sources.observe(input, InputScope::Payload)?,
    })
}

fn xml_coordinate() -> SourceLocation {
    SourceLocation::Subresource {
        namespace: "vehicleXml".to_owned(),
        indices: vec![0],
        field: "flags".to_owned(),
    }
}

#[test]
fn direct_vehicle_markers_match_recorded_coordinates_and_opaque_inputs() -> TestResult {
    let directory = tempfile::tempdir()?;
    let (archive, [clear, protected]) = vehicle_files(directory.path())?;
    let markers = EntryFrame::new(
        &archive,
        &SourceUses::with_provenance_mode(ProvenanceMode::MarkersOnly),
    );
    let full = EntryFrame::new(
        &archive,
        &SourceUses::with_provenance_mode(ProvenanceMode::Full),
    );
    let coordinate = xml_coordinate();
    for (index, files) in [[&clear, &clear], [&clear, &protected], [&protected, &clear]]
        .into_iter()
        .enumerate()
    {
        let encrypted = index != 0;
        for location in [Some(&coordinate), None] {
            let marker = attribute_origin(&markers, files, location, &coordinate)?;
            let recorded = attribute_origin(&full, files, location, &coordinate)?;
            let expected = if encrypted {
                Some(true)
            } else {
                location.map(|_| false)
            };
            assert_eq!(
                marker.contains_encrypted_source(),
                expected,
                "effective marker"
            );
            assert_eq!(
                marker.contains_encrypted_source(),
                recorded.contains_encrypted_source(),
                "marker parity for clear and protected XML payloads"
            );
            assert_eq!(
                marker.source_set_complete(),
                location.is_some(),
                "an unavailable original coordinate leaves the source set incomplete"
            );
            assert_eq!(
                marker.source_set_complete(),
                recorded.source_set_complete(),
                "direct and recorded completeness agree"
            );
            assert_eq!(marker.source_uses_refs(), []);
            assert_ne!(recorded.source_uses_refs(), []);
        }
    }
    Ok(())
}

fn attribute_origin(
    frame: &EntryFrame,
    [original, selector]: [&EntryOrigin; 2],
    location: Option<&SourceLocation>,
    selector_location: &SourceLocation,
) -> TestResult<FieldOrigin> {
    let sources = frame.sources();
    let observe = |entry, coordinate, role| -> TestResult<FieldOrigin> {
        if sources.provenance_mode() == ProvenanceMode::MarkersOnly {
            return Ok(VehicleXmlInputs::observe(frame, entry)?.marker(sources, coordinate, role)?);
        }
        Ok(separately_observed_inputs(sources, entry)?
            .recorded(coordinate, role)?
            .into_cell(sources)
            .origin()
            .clone())
    };
    let original = observe(original, location, SourceUseRole::Conversion)?;
    let selector = observe(selector, Some(selector_location), SourceUseRole::Selector)?;
    Ok(sources.origin_with_origins([&original, &selector], true)?)
}

fn inventory_with_record(mode: ProvenanceMode) -> TestResult<SourceUses> {
    let sources = SourceUses::with_provenance_mode(mode);
    let scope = sources.observe(SourceInput::Unknown, InputScope::Payload)?;
    let field = SourceLocation::DataForge {
        record_index: 0,
        field: "vehicle".into(),
    };
    drop(scope.at(field, SourceUseRole::Payload)?);
    Ok(sources)
}

fn assert_same_sites(actual: &OriginalDatum<()>, expected: &OriginalDatum<()>) {
    let (uses, complete) = actual.contributions();
    let (originals, known) = expected.contributions();
    assert_eq!(complete, known, "coordinate availability");
    assert!(
        uses.iter()
            .map(SourceUse::description)
            .eq(originals.iter().map(SourceUse::description)),
        "ordered directory and payload contributions"
    );
}

#[test]
fn selected_sites_match_an_independent_inventory_and_respect_sealing() -> TestResult {
    let directory = tempfile::tempdir()?;
    let (archive, [_, protected]) = vehicle_files(directory.path())?;
    let coordinate = xml_coordinate();
    for (mode, expected_reads) in [(ProvenanceMode::MarkersOnly, 1), (ProvenanceMode::Full, 3)] {
        let sites = VehicleXmlSites::default();
        let sources = inventory_with_record(mode)?;
        let reference = inventory_with_record(mode)?;
        let frame = Arc::new(EntryFrame::new(&archive, &sources));
        let mut reads = 0;
        for (location, role) in [
            (Some(&coordinate), SourceUseRole::Conversion),
            (None, SourceUseRole::Selector),
            (Some(&coordinate), SourceUseRole::Attempted),
        ] {
            let actual = sites.recorded(&frame, location, role, || {
                reads += 1;
                VehicleXmlInputs::observe(&frame, &protected)
            })?;
            let expected =
                separately_observed_inputs(&reference, &protected)?.recorded(location, role)?;
            assert_same_sites(&actual, &expected);
            assert_eq!(
                actual.into_cell(&sources).origin(),
                expected.into_cell(&reference).origin(),
                "effective origin for {mode:?} and {role:?}"
            );
            sources.compact_record_use_batch(|| Ok::<_, SourceEvidenceError>(()))?;
        }
        assert_eq!(reads, expected_reads, "binding reads for {mode:?}");
        if mode == ProvenanceMode::Full {
            assert_eq!(
                sources.packed_use_count()?,
                1,
                "the unrelated record was packed"
            );
        }
        let inventory = sources.finish_with(|| Ok::<_, SourceEvidenceError>(()))?;
        assert_eq!(
            serde_json::to_value(inventory)?,
            serde_json::to_value(reference.freeze()?)?,
            "complete inventory for {mode:?}"
        );
        let sealed = sites.recorded(&frame, Some(&coordinate), SourceUseRole::Conversion, || {
            VehicleXmlInputs::observe(&frame, &protected)
        });
        assert!(
            matches!(
                sealed,
                Err(CatalogError::SourceEvidence(
                    SourceEvidenceError::SealedInventory
                ))
            ),
            "a warm selection must respect sealing in {mode:?}"
        );
    }
    Ok(())
}

#[test]
fn marker_sites_retry_failed_reads_and_reuse_only_the_original_frame() -> TestResult {
    let directory = tempfile::tempdir()?;
    let (archive, [_, protected]) = vehicle_files(directory.path())?;
    let new_frame = || {
        let sources = SourceUses::with_provenance_mode(ProvenanceMode::MarkersOnly);
        Arc::new(EntryFrame::new(&archive, &sources))
    };
    let first = new_frame();
    let second = new_frame();
    let sites = VehicleXmlSites::default();
    let coordinate = xml_coordinate();
    let role = SourceUseRole::Conversion;
    let other = tempfile::tempdir()?;
    let (_foreign_archive, [_, foreign]) = vehicle_files(other.path())?;
    let failed = sites.recorded(&first, Some(&coordinate), role, || {
        VehicleXmlInputs::observe(&first, &foreign)
    });
    assert!(
        matches!(
            failed,
            Err(CatalogError::SourceEvidence(
                SourceEvidenceError::ForeignEvidence
            ))
        ),
        "the original binding failure must propagate"
    );
    let mut reads = 0;
    for (frame, expected_reads) in [(&first, 1), (&second, 2), (&first, 2)] {
        let datum = sites.recorded(frame, Some(&coordinate), role, || {
            reads += 1;
            VehicleXmlInputs::observe(frame, &protected)
        })?;
        assert_eq!(reads, expected_reads, "reuse only within the bound frame");
        let output = datum.into_cell(frame.sources());
        assert!(
            output.origin().source_set_complete(),
            "both uses belong to this frame"
        );
        assert_eq!(
            output.origin().contains_encrypted_source(),
            Some(true),
            "protected XML"
        );
    }
    Ok(())
}

#[test]
fn full_sites_register_both_references_again_after_a_batch_drain() -> TestResult {
    let directory = tempfile::tempdir()?;
    let (archive, [clear, _]) = vehicle_files(directory.path())?;
    let sources = SourceUses::with_batched_use_refs();
    let reference = SourceUses::with_batched_use_refs();
    let frame = Arc::new(EntryFrame::new(&archive, &sources));
    let sites = VehicleXmlSites::default();
    let coordinate = xml_coordinate();
    let drain = |registry: &SourceUses| -> TestResult<_> {
        let mut batch = Vec::new();
        registry.drain_use_batch(|row| {
            batch.push(row.clone());
            Ok(())
        })?;
        Ok(batch)
    };
    for _ in 0..2 {
        let datum = sites.recorded(&frame, Some(&coordinate), SourceUseRole::Payload, || {
            VehicleXmlInputs::observe(&frame, &clear)
        })?;
        let expected = separately_observed_inputs(&reference, &clear)?
            .recorded(Some(&coordinate), SourceUseRole::Payload)?;
        let (uses, complete) = datum.contributions();
        assert!(complete);
        assert_eq!(uses.len(), 2);
        assert_same_sites(&datum, &expected);
        let batch = drain(&sources)?;
        assert_eq!(batch, drain(&reference)?);
        for used in uses {
            assert!(batch.contains(used.description()));
        }
    }
    Ok(())
}
