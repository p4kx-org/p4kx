// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::cell::RefCell;
use std::collections::HashSet;
use std::io::{self, Read};

use p4kx_extraction::{Archive, Guid};
use p4kx_testkit::{ArchiveBuilder, TestContainer, TestEntry};
use rayon::ThreadPoolBuilder;

use crate::catalog_read::original::with_entry_capture;
use crate::harvest_locations::{self, HarvestSurvey, Located, Objects};
use crate::starmap_containers::{PlacementScope, Placements};
use crate::{CatalogError, StarmapTraversalBudget};

#[derive(Default, Debug)]
struct Counts {
    opened: Vec<(usize, u64)>,
    directories: usize,
    xml: usize,
    soc: usize,
}

thread_local! {
    static READS: RefCell<Option<Counts>> = const { RefCell::new(None) };
}

fn record(observe: impl FnOnce(&mut Counts)) {
    READS.with_borrow_mut(|reads| {
        if let Some(counts) = reads {
            observe(counts);
        }
    });
}

pub(super) fn opened(index: usize, decoded: u64) {
    record(|counts| counts.opened.push((index, decoded)));
}

pub(super) fn directory() {
    record(|counts| counts.directories += 1);
}

pub(crate) fn xml(len: usize) {
    record(|counts| counts.xml += len);
}

pub(crate) struct SocReader<R>(pub(crate) R);

impl<R: Read> Read for SocReader<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let read = self.0.read(buffer)?;
        record(|counts| counts.soc += read);
        Ok(read)
    }
}

type TestResult<T> = Result<T, Box<dyn std::error::Error>>;

fn measure(
    read: impl FnOnce() -> Result<Located, CatalogError> + Send,
) -> TestResult<(Located, Counts)> {
    // All parallel descriptor reads use this test's single private worker.
    let pool = ThreadPoolBuilder::new().num_threads(1).build()?;
    let (located, counts) = pool.install(|| {
        READS.set(Some(Counts::default()));
        (read(), READS.take())
    });
    let mut counts = counts.ok_or("missing read counters")?;
    counts.opened.sort_unstable();
    Ok((located?, counts))
}

const FOLDER: &str = "Data\\ObjectContainers\\PU\\system\\t\\";
const PRESET: &str = "10000000-0000-4000-8000-000000000004";
const CHILD: &str = "<ObjectContainer/>";

fn fixture(dir: &std::path::Path) -> TestResult<(Archive, usize, usize)> {
    let path = dir.join("Data.p4k");
    let child = |name| format!(r#"<Child name="{FOLDER}{name}.socpak" external="1"/>"#);
    let children = ["stored", "compressed", "selected"]
        .map(child)
        .concat()
        .repeat(2);
    let root = format!(
        "<ObjectContainer><ChildObjectContainers>{children}</ChildObjectContainers></ObjectContainer>"
    );
    let marker = format!("\0preset\0{PRESET}\0");
    let container = |name, xml: &str| {
        TestContainer::new().entry(TestEntry::stored(format!("{name}.xml"), xml.as_bytes()))
    };
    let selected = container("selected", CHILD)
        .entry(TestEntry::stored("member.SoC", marker.as_bytes()))
        .build();
    ArchiveBuilder::new()
        .entry(TestEntry::stored(
            format!("{FOLDER}tsystem.socpak"),
            container("tsystem", &root).build(),
        ))
        .entry(TestEntry::stored(
            format!("{FOLDER}stored.socpak"),
            container("stored", CHILD).build(),
        ))
        .entry(TestEntry::zstd(
            format!("{FOLDER}compressed.socpak"),
            container("compressed", CHILD).build(),
        ))
        .entry(TestEntry::stored(
            format!("{FOLDER}selected.socpak"),
            selected,
        ))
        .write_to(&path)?;
    Ok((
        Archive::open(path)?,
        root.len() + 3 * CHILD.len(),
        marker.len(),
    ))
}

fn harvest(archive: &Archive, presets: &HashSet<Guid>) -> Result<Located, CatalogError> {
    with_entry_capture(archive, |capture| {
        let survey = HarvestSurvey::new(presets);
        let placements = Placements::read_for_harvest(
            archive,
            None,
            StarmapTraversalBudget::default(),
            capture,
            &survey,
        )?;
        let (located, selected) = survey.finish(
            archive,
            &placements.opened,
            &Objects::new([]),
            None,
            capture,
        )?;
        if presets.is_empty() {
            assert_eq!(placements.harvest_occurrences.len(), 0);
            assert_eq!(selected.len(), 0);
        } else {
            assert_eq!(placements.harvest_occurrences.len(), 2);
            assert_eq!(selected.len(), 1);
            assert!(selected.contains_key(&3));
        }
        Ok(located)
    })
}

#[test]
fn harvest_walk_skips_repeated_negative_opens_and_still_reads_the_selected_soc() -> TestResult<()> {
    let folder = tempfile::tempdir()?;
    let (archive, xml, soc) = fixture(folder.path())?;
    let decoded = archive
        .entries()
        .get(2)
        .ok_or("compressed entry")?
        .uncompressed_size();
    let presets = HashSet::from([PRESET.parse()?]);
    let (full, direct) = measure(|| {
        with_entry_capture(&archive, |capture| {
            let rows = Placements::read(&archive, None, capture, PlacementScope::RecordSelection)?;
            assert_eq!(rows.opened.len(), 7);
            harvest_locations::locate(
                &archive,
                &rows.opened,
                &presets,
                &Objects::new([]),
                None,
                capture,
            )
        })
    })?;
    let (result, reads) = measure(|| harvest(&archive, &presets))?;
    assert_eq!(result.locations.len(), 1);
    assert_eq!(
        serde_json::to_value(result.locations)?,
        serde_json::to_value(full.locations)?
    );
    assert_eq!(result.ledger.entries, full.ledger.entries);
    assert_eq!(result.unreadable, full.unreadable);
    assert_eq!(
        direct.opened,
        [
            (0, 0),
            (0, 0),
            (1, 0),
            (1, 0),
            (2, decoded),
            (2, decoded),
            (3, 0),
            (3, 0)
        ]
    );
    assert_eq!(reads.opened, [(0, 0), (1, 0), (2, decoded), (3, 0), (3, 0)]);
    assert_eq!((direct.xml, direct.soc), (xml, soc));
    assert_eq!((reads.xml, reads.soc), (xml, soc));
    let (_, empty) = measure(|| harvest(&archive, &HashSet::new()))?;
    assert_eq!(empty.opened, [(0, 0), (1, 0), (2, decoded), (3, 0)]);
    assert_eq!((empty.xml, empty.soc, empty.directories), (xml, 0, 0));
    Ok(())
}
