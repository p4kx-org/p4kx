// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::cell::Cell;
use std::error::Error;
use std::io::Write;

use p4kx_extraction::{Archive, CancelToken};
use p4kx_testkit::{
    ArchiveBuilder, CryXmlByteOrder, CryXmlSignature, DataForgeBuilder, TestChunkFile, TestElement,
    TestEntity, TestEntry, TestInstance, TestObjectContainer, TestStruct, TestType, TestValue,
};

use super::{Activity, observe};
use crate::CatalogError;
use crate::catalog_queries::equipment::InteriorFindingKind;
use crate::catalog_queries::{CatalogLanguageSelection, CatalogQuerySession};

type TestResult<T> = Result<T, Box<dyn Error>>;

const ROOM: &str = r"ObjectContainers\Ships\Sample\room.socpak";
const STREAM: &str = "a.soc";
const OTHER: &str = "b.soc";

thread_local! {
    static STOP: Cell<bool> = const { Cell::new(false) };
}

pub(crate) fn after_projection(cancel: Option<&CancelToken>) {
    if STOP.replace(false)
        && let Some(cancel) = cancel
    {
        cancel.cancel();
    }
}

#[derive(Debug, Clone, Copy)]
enum Layout {
    Adjacent,
    Encrypted,
    Interleaved,
    Siblings,
    Failed,
}

fn database() -> Vec<u8> {
    let ship = TestEntity::new(
        1,
        "SampleHost",
        "libs/foundry/records/entities/spaceships/sample.xml",
    )
    .vehicle("", "")
    .object_container(ROOM, "", [0.0; 3], [0.0; 3]);
    let seat = TestEntity::new(
        2,
        "SampleSeat",
        "libs/foundry/records/entities/scitem/sample/seat.xml",
    )
    .attach_type("Misc")
    .component(TestValue::Struct(
        TestInstance::new("SCItemSeatParams").value("seatType", TestValue::text("Sample")),
    ));
    p4kx_testkit::entity_schema(DataForgeBuilder::new().version(8))
        .enumeration("Seats", ["Sample"])
        .structure(
            TestStruct::new("SCItemSeatParams")
                .parent("DataForgeComponentParams")
                .field("seatType", TestType::Enum("Seats".to_owned())),
        )
        .record(ship.record())
        .record(seat.record())
        .build()
}

fn stream() -> Vec<u8> {
    let seat = TestElement::new("Entity")
        .attribute("Name", "sample")
        .attribute("EntityClass", "EntityComponent")
        .attribute("EntityClassGUID", "00000000-0000-0000-0000-000000000002")
        .attribute("Pos", "0,0,0")
        .attribute("Rotate", "1,0,0,0")
        .attribute("Scale", "1,1,1");
    let entities = TestElement::new("Entities").child(seat);
    TestChunkFile::crch()
        .chunk(0x0001, 5, vec![0; 64 * 1024])
        .chunk(
            0x0004,
            3,
            entities.to_cryxml(CryXmlSignature::CryXmlB, CryXmlByteOrder::Little),
        )
        .bytes()
}

fn room(layout: Layout) -> Vec<u8> {
    let root = TestObjectContainer::new("room");
    let root = match layout {
        Layout::Siblings => root.child("nested", [0.0; 3], [1.0, 0.0, 0.0, 0.0]).child(
            "nested",
            [1.0; 3],
            [1.0, 0.0, 0.0, 0.0],
        ),
        Layout::Interleaved => root.stream(STREAM).stream(OTHER).stream(STREAM),
        Layout::Failed => root.stream(STREAM).stream(STREAM).stream("missing.soc"),
        Layout::Adjacent | Layout::Encrypted => root.stream(STREAM).stream(STREAM),
    };
    let archive = ArchiveBuilder::v2().entry(TestEntry::stored("room.xml", root.cryxml()));
    let member = TestEntry::zstd(STREAM, stream());
    match layout {
        Layout::Siblings => {
            let child = TestObjectContainer::new("nested").stream(STREAM);
            let nested = ArchiveBuilder::v2()
                .entry(TestEntry::stored("nested.xml", child.cryxml()))
                .entry(member)
                .build();
            archive.entry(TestEntry::stored("nested.socpak", nested))
        }
        Layout::Encrypted => archive.entry(member.encrypted()),
        Layout::Interleaved => archive
            .entry(member)
            .entry(TestEntry::zstd(OTHER, stream())),
        Layout::Failed => archive.entry(TestEntry::zstd(STREAM, b"invalid SOC")),
        Layout::Adjacent => archive.entry(member),
    }
    .build()
}

fn fixture(layout: Layout) -> TestResult<(tempfile::TempDir, Archive)> {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored(r"Data\Game2.dcb", database()))
        .entry(TestEntry::stored(format!(r"Data\{ROOM}"), room(layout)))
        .write_to(&path)?;
    Ok((
        folder,
        Archive::open_with_key(path, Some(p4kx_testkit::test_key()))?,
    ))
}

#[test]
fn interior_stream_reads_keep_each_physical_declaration_in_order() -> TestResult<()> {
    for (layout, reads, hits, rows) in [
        (Layout::Adjacent, &[0, 1, 1][..], 1, 2),
        (Layout::Encrypted, &[0, 1, 1], 1, 2),
        (Layout::Interleaved, &[0, 1, 2, 1], 0, 3),
        (Layout::Siblings, &[0, 0, 1, 0, 1], 0, 2),
        (Layout::Failed, &[0, 1, 1], 1, 0),
    ] {
        let (_folder, archive) = fixture(layout)?;
        let session =
            CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let parsed = session.parsed(None)?;
        let (snapshot, events) = observe(|| parsed.read_facility_interior_placements(0, None))?;
        let actual: Vec<_> = events
            .iter()
            .filter_map(|event| match event {
                Activity::ReadEntry(index) => Some(*index),
                _ => None,
            })
            .collect();
        assert_eq!(actual, reads, "{layout:?} {events:?}");
        let mut counts = Counts::default();
        counts.record(&events);
        assert_eq!(counts.consecutive, hits);
        assert_eq!(snapshot.rows.len(), rows);
        if matches!(layout, Layout::Failed) {
            let room = snapshot.coverage.rows.first().ok_or("coverage")?;
            let [first, second, last] = room.findings() else {
                return Err("expected two corrupt reads followed by a missing stream".into());
            };
            assert!(matches!(first.kind, InteriorFindingKind::UnreadableStream));
            assert!(matches!(second.kind, InteriorFindingKind::UnreadableStream));
            assert!(matches!(last.kind, InteriorFindingKind::MissingStream));
        }
    }
    Ok(())
}

#[test]
fn values_only_skips_field_and_entry_observations_without_changing_reads() -> TestResult<()> {
    use crate::catalog_read::original::{EntryCapture, OriginalValueFact};

    for layout in [Layout::Encrypted, Layout::Siblings, Layout::Failed] {
        let (_folder, archive) = fixture(layout)?;
        let session =
            CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let parsed = session.parsed(None)?;
        let fields = OriginalValueFact::observation_count();
        let entries = EntryCapture::optional_observation_count();
        let (values, reads) =
            observe(|| parsed.values_only().read_ship_facility_placements(0, None))?;
        assert_eq!(
            EntryCapture::optional_observation_count(),
            entries,
            "no optional Entry observations"
        );
        assert_eq!(
            OriginalValueFact::observation_count(),
            fields,
            "no optional field observations"
        );
        let (checked, control) = observe(|| parsed.read_ship_facility_placements(0, None))?;
        assert_eq!(
            reads, control,
            "physical Entry reads including failed streams"
        );
        assert_eq!(values.rows().len(), checked.rows.len(), "same placements");
        assert!(
            EntryCapture::optional_observation_count() > entries,
            "checked Entry observations"
        );
        assert!(
            OriginalValueFact::observation_count() > fields,
            "checked field observations"
        );
        let (_, ports) = observe(|| {
            parsed
                .values_only()
                .read_loadout_facility_placements(0, None)
        })?;
        assert!(ports.is_empty(), "Loadout-only projection opens no rooms");
    }
    Ok(())
}

#[test]
fn cancellation_after_the_first_projection_precedes_the_next_declaration() -> TestResult<()> {
    let (_folder, archive) = fixture(Layout::Adjacent)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let cancel = CancelToken::new();
    STOP.set(true);
    let (result, events) =
        observe(|| Ok(parsed.read_facility_interior_placements(0, Some(&cancel))))?;
    assert!(matches!(result, Err(CatalogError::Cancelled)));
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event, Activity::ReadEntry(1)))
            .count(),
        1
    );
    Ok(())
}

#[derive(Default, Debug)]
struct Counts {
    rooms: usize,
    xml: usize,
    soc: usize,
    consecutive: usize,
    payloads: usize,
}

impl Counts {
    fn record(&mut self, events: &[Activity]) {
        let mut previous = None;
        for event in events {
            match event {
                Activity::RoomOpened(_) => {
                    self.rooms += 1;
                    previous = None;
                }
                Activity::RoomXml(_) => self.xml += 1,
                Activity::RoomSoc(index) => {
                    self.soc += 1;
                    self.consecutive += usize::from(previous.replace(index) == Some(index));
                }
                Activity::ReadEntry(_) => self.payloads += 1,
                Activity::Stage(_) | Activity::SerializeCatalog => {}
            }
        }
    }
}

#[test]
#[ignore = "timing of scoped room traversal"]
fn bench_interior_rooms() -> TestResult<()> {
    let mut counts = Counts::default();
    let mut elapsed = std::time::Duration::ZERO;
    let mut rows = 0;
    for layout in [
        Layout::Adjacent,
        Layout::Encrypted,
        Layout::Interleaved,
        Layout::Siblings,
    ] {
        let (_folder, archive) = fixture(layout)?;
        let session =
            CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let parsed = session.parsed(None)?;
        let start = std::time::Instant::now();
        for _ in 0..256 {
            let (snapshot, events) = observe(|| parsed.read_facility_interior_placements(0, None))?;
            counts.record(&events);
            rows += snapshot.rows.len();
        }
        elapsed += start.elapsed();
    }
    assert_eq!(rows, 256 * 9);
    assert_eq!(counts.payloads, counts.xml + counts.soc);
    assert_eq!(counts.consecutive, 2 * 256);
    writeln!(
        std::io::stderr().lock(),
        "BENCH interior {counts:?} rows={rows} time_us={}",
        elapsed.as_micros()
    )?;
    Ok(())
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn installed_interior_room_reads() -> TestResult<()> {
    let archive = Archive::open_with_key(
        p4kx_testkit::real_archive_path()?,
        Some(p4kx_testkit::real_archive_key()?),
    )?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let start = std::time::Instant::now();
    let (summary, events) =
        observe(|| parsed.visit_facility_interior_placements::<CatalogError>(None, |_| Ok(())))?;
    let elapsed = start.elapsed();
    let mut counts = Counts::default();
    counts.record(&events);
    writeln!(
        std::io::stderr().lock(),
        "BENCH installed interior {counts:?} owners={} rows={} time_us={}",
        summary.owner_count,
        summary.placement_count,
        elapsed.as_micros()
    )?;
    assert!(counts.rooms > 0);
    Ok(())
}
