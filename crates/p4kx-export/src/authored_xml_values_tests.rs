// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, CancelToken, EvidenceStatus};
use p4kx_testkit::{ArchiveBuilder, CryXmlByteOrder, CryXmlSignature, TestElement, TestEntry};
use serde::Serialize;

use crate::CatalogError;
use crate::build::original_input::test_support::TestResult;
use crate::catalog_queries::equipment::markers;
use crate::catalog_queries::flares::{self, FlareLibrarySelection};
use crate::catalog_queries::radar_audio::{self, RadarAudioSelection};
use crate::catalog_queries::sdk_scope::{self, Activity};
use crate::catalog_queries::subsumption_events::{self, SubsumptionEventSelection};
use crate::catalog_queries::{ArchiveValuesOnly, LooseDefinitionValues};
use crate::catalog_read::original::EntryCapture;

const EVENT: &str = "00000000-0000-0000-0000-000000000001";
const FLARE: &str = "Data/Libs/Flares/flare.xml";

fn with_xml(check: impl FnOnce(&Archive) -> TestResult) -> TestResult {
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("Data.p4k");
    let event =
        format!("<Subsumption><Event ID='{EVENT}' Name='A&amp;B' Range='01.5'/></Subsumption>");
    let radar = TestElement::new("RadarAudioData")
        .child(
            TestElement::new("DefaultZoom")
                .attribute("min", "0.25")
                .attribute("max", "1")
                .content("raw&unchanged"),
        )
        .child(
            TestElement::new("SoundEvents").child(
                TestElement::new("SoundEvent")
                    .attribute("name", "duplicate")
                    .attribute("value", "first")
                    .attribute("value", "second"),
            ),
        )
        .to_cryxml(CryXmlSignature::CryXmlB, CryXmlByteOrder::Little);
    let builder = ArchiveBuilder::new()
        .entry(
            TestEntry::stored(
                FLARE,
                "<LensFlareLibrary Name='A&amp;B'>\
            <FlareItem><Params><LensGhost Texture='textures/fixture.dds'/></Params><Extra>A&amp;B</Extra></FlareItem>\
            </LensFlareLibrary>",
            )
            .encrypted(),
        )
        .entry(TestEntry::stored("Data/textures/fixture.dds", "unopened").with_crc32c(0))
        .entry(TestEntry::stored(
            "Data/Libs/GameAudio/RadarAudioData.xml",
            radar,
        ))
        .entry(TestEntry::stored(
            "Data/Libs/Subsumption/Events/first.xml",
            event.as_bytes(),
        ))
        .entry(TestEntry::stored(
            "Data/Libs/Subsumption/Events/second.xml",
            event.as_bytes(),
        ))
        .entry(TestEntry::stored(
            "Data/Libs/Subsumption/Events/broken.xml",
            "<broken",
        ));
    builder.write_to(&file)?;
    check(&Archive::open_with_key(
        file,
        Some(p4kx_testkit::test_key()),
    )?)
}

fn parity<Row: Serialize>(
    checked: &[Row],
    values: &LooseDefinitionValues<Row>,
    count: usize,
) -> TestResult {
    assert_eq!(values.rows.len(), count, "selected XML documents");
    assert!(
        matches!(values.evidence, EvidenceStatus::Unassessed),
        "unassessed XML"
    );
    markers::check(checked, &values.rows)
}

#[test]
fn archive_values_keep_xml_fields_without_optional_observations() -> TestResult {
    with_xml(|archive| {
        let view = ArchiveValuesOnly::new(archive);
        let flares = FlareLibrarySelection::ArchivePath(FLARE);
        let radar = RadarAudioSelection::EntryIndex(2);
        let events = SubsumptionEventSelection::EventId(EVENT.parse()?);
        let before = EntryCapture::optional_observation_count();
        let (libraries, reads) = sdk_scope::observe(|| view.read_flare_libraries(flares, None))?;
        assert_eq!(
            reads,
            [Activity::ReadEntry(0)],
            "texture payload stays unopened"
        );
        let audio = view.read_radar_audio(radar, None)?;
        let documents = view.read_subsumption_events(events, None)?;
        assert_eq!(
            EntryCapture::optional_observation_count(),
            before,
            "no optional XML Entry observations"
        );
        assert!(
            libraries.failed_entries.is_empty(),
            "texture directory link"
        );
        assert!(audio.failed_entries.is_empty(), "readable configuration");
        let [failed] = documents.failed_entries.as_slice() else {
            return Err("expected one malformed XML document".into());
        };
        assert_eq!(failed.entry_index, 5, "unreadable event candidate");
        parity(
            &flares::read_flare_libraries(archive, flares, None)?.rows,
            &libraries,
            1,
        )?;
        parity(
            &radar_audio::read_radar_audio(archive, radar, None)?.rows,
            &audio,
            1,
        )?;
        let checked = subsumption_events::read_subsumption_events(archive, events, None)?;
        parity(&checked.rows, &documents, 2)?;
        assert!(
            EntryCapture::optional_observation_count() > before,
            "checked XML still records evidence"
        );
        Ok(())
    })
}

#[test]
fn archive_values_reject_cancellation_before_entry_selection() -> TestResult {
    with_xml(|archive| {
        let view = ArchiveValuesOnly::new(archive);
        let cancel = CancelToken::new();
        cancel.cancel();
        assert!(
            matches!(
                view.read_radar_audio(RadarAudioSelection::All, Some(&cancel)),
                Err(CatalogError::Cancelled)
            ),
            "cancelled XML selection"
        );
        Ok(())
    })
}
