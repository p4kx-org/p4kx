// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::UNIX_EPOCH;

use p4kx_export::{CatalogOptions, build_catalog};
use p4kx_extraction::Archive;
use p4kx_testkit::{ArchiveBuilder, DataForgeBuilder, TestEntry, test_key};
use serde::de::DeserializeSeed as _;
use serde_json::Value;

use super::super::{Origins, TestResult};
use crate::{real_archive_flare_library_sdk as flares, real_archive_radar_audio_sdk as radar};

const FLARE_XML: &str = "Data/Libs/Flares/fixture.xml";
const RADAR_XML: &str = "Data/Libs/GameAudio/RadarAudioData.xml";

#[test]
fn public_media_queries_match_full_catalog_rows_and_retain_no_source_inventory() -> TestResult {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("Data.p4k");
    let flare_xml =
        br#"<LensFlareLibrary Name="Fixture"><FlareItem Name="fixture"/></LensFlareLibrary>"#;
    let radar_xml = br#"<RadarAudioData><DefaultZoom min="0.5" max="1"/></RadarAudioData>"#;
    let dcb = DataForgeBuilder::new().version(8).build();
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", dcb))
        .entry(TestEntry::stored(FLARE_XML, flare_xml.as_slice()).encrypted())
        .entry(TestEntry::stored(RADAR_XML, radar_xml.as_slice()))
        .write_to(&path)?;
    let archive = Archive::open_with_key(path, Some(test_key()))?;
    let mut origins = Origins::default();
    let flare = flares::read_complete_table(&archive, &mut origins)?;
    let [radar] = radar::read_sdk(&archive, &mut origins)?;
    assert_eq!(origins.contributing_counts(), (0, 0));

    let full = build_catalog(
        &archive,
        CatalogOptions::new(UNIX_EPOCH).with_full_provenance(),
    )?;
    let file: Value = serde_json::from_slice(full.json())?;
    let uses = file
        .pointer("/provenance/uses")
        .and_then(Value::as_array)
        .ok_or("file source uses")?;
    let sources = file
        .pointer("/provenance/sources")
        .and_then(Value::as_array)
        .ok_or("file physical sources")?;
    for (table, path, encrypted, entry) in [
        (flare, flares::TABLE, true, FLARE_XML),
        (radar, radar::TABLES[0], false, RADAR_XML),
    ] {
        let rows = file
            .pointer(path)
            .and_then(|table| table.get("rows"))
            .ok_or("file rows")?;
        assert_eq!(table.compared_rows(path).deserialize(rows)?, Value::from(1));
        check_xml_origin(rows, uses, sources, entry, encrypted)?;
    }
    Ok(())
}

fn check_xml_origin(
    rows: &Value,
    uses: &[Value],
    sources: &[Value],
    entry: &str,
    encrypted: bool,
) -> TestResult {
    let name = rows
        .pointer("/0/elements/0/authored/name")
        .ok_or("authored root name")?;
    assert_eq!(
        name.get("containsEncryptedSource"),
        Some(&Value::Bool(encrypted))
    );
    let references = name["sourceUsesRefs"]
        .as_array()
        .filter(|references| !references.is_empty())
        .ok_or("Full name source-use references")?;
    for reference in references {
        let declaration = uses
            .iter()
            .find(|declaration| &declaration["id"] == reference)
            .ok_or("Full name use")?;
        let source = sources
            .iter()
            .find(|source| source["id"] == declaration["source"])
            .ok_or("physical XML source")?;
        assert_eq!(
            source.pointer("/path/value").and_then(Value::as_str),
            Some(entry)
        );
        assert_eq!(declaration["scope"], "payload");
        assert_eq!(
            source["storedEncryption"],
            if encrypted {
                "encrypted"
            } else {
                "unencrypted"
            }
        );
    }
    Ok(())
}
