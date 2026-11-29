// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{
    Archive, EntryOrigin, FieldOrigin, InputScope, ProvenanceMode, SourceInput, SourceLocation,
    SourceUseRole, SourceUses,
};
use p4kx_testkit::{ArchiveBuilder, TestEntry};

use super::VehicleXmlInputs;
use crate::build::original_input::test_support::TestResult;

#[test]
fn direct_vehicle_markers_match_recorded_coordinates_and_opaque_inputs() -> TestResult {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("Data.p4k");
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
    let markers = SourceUses::with_provenance_mode(ProvenanceMode::MarkersOnly);
    let full = SourceUses::with_provenance_mode(ProvenanceMode::Full);
    let coordinate = SourceLocation::Subresource {
        namespace: "vehicleXml".to_owned(),
        indices: vec![0],
        field: "flags".to_owned(),
    };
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
    sources: &SourceUses,
    [original, selector]: [&EntryOrigin; 2],
    location: Option<&SourceLocation>,
    selector_location: &SourceLocation,
) -> TestResult<FieldOrigin> {
    let observe = |entry, coordinate, role| -> TestResult<FieldOrigin> {
        let inputs = VehicleXmlInputs {
            directory: sources.observe(
                SourceInput::Archive(entry),
                InputScope::ArchiveDirectoryMetadata,
            )?,
            payload: sources.observe(SourceInput::Archive(entry), InputScope::Payload)?,
        };
        if sources.provenance_mode() == ProvenanceMode::MarkersOnly {
            return Ok(inputs.marker(sources, coordinate, role)?);
        }
        Ok(inputs
            .recorded(coordinate, role)?
            .into_cell(sources)
            .origin()
            .clone())
    };
    let original = observe(original, location, SourceUseRole::Conversion)?;
    let selector = observe(selector, Some(selector_location), SourceUseRole::Selector)?;
    Ok(sources.origin_with_origins([&original, &selector], true)?)
}
