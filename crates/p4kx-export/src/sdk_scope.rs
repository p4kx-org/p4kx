// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::cell::RefCell;
use std::error::Error;
use std::time::UNIX_EPOCH;

use p4kx_extraction::Archive;
use p4kx_testkit::{ArchiveBuilder, DataForgeBuilder, TestEntry};
use serde_json::Value;

use crate::catalog_queries::particle_libraries::{self, ParticleLibrarySelection};
use crate::options::CatalogStage;
use crate::{CatalogError, CatalogOptions, CatalogPublicationMode};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Activity {
    Stage(CatalogStage),
    ReadEntry(usize),
    RoomOpened(usize),
    RoomXml(usize),
    RoomSoc(usize),
    ReusedSoc(usize),
    SerializeCatalog,
}

thread_local! {
    // The XML projectors and JSON writer run on the calling thread.
    static TRACE: RefCell<Option<Vec<Activity>>> = const { RefCell::new(None) };
}

impl Activity {
    pub(crate) fn record(self) {
        TRACE.with_borrow_mut(|trace| {
            if let Some(events) = trace {
                events.push(self);
            }
        });
    }
}

pub(super) fn observe<T>(
    query: impl FnOnce() -> Result<T, CatalogError>,
) -> Result<(T, Vec<Activity>), Box<dyn Error>> {
    let previous = TRACE.replace(Some(Vec::new()));
    let result = query();
    let trace = TRACE.replace(previous).ok_or("missing SDK observation")?;
    Ok((result?, trace))
}

#[path = "sdk_scope_interiors.rs"]
pub(crate) mod interiors;

#[test]
fn exact_library_query_skips_other_inputs_and_catalog_output() -> Result<(), Box<dyn Error>> {
    const SELECTED: &str = "Data/Libs/Particles/selected.xml";
    const SIBLING: &str = "Data/Libs/Particles/sibling.xml";
    const FOREIGN: &str = "Data/Libs/Flares/unreadable.xml";
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored(
            "Data/Game2.dcb",
            DataForgeBuilder::new().version(8).build(),
        ))
        .entry(TestEntry::stored(SIBLING, "<ParticleLibrary/>"))
        .entry(TestEntry::stored(SELECTED, "<ParticleLibrary/>"))
        .entry(TestEntry::stored(FOREIGN, "<LensFlareLibrary/>").with_crc32c(1))
        .write_to(&path)?;
    let archive = Archive::open(path)?;
    let index = |name: &str| {
        archive
            .entries()
            .iter()
            .position(|entry| entry.path().eq_ignore_ascii_case(name))
            .ok_or("missing fixture Entry")
    };
    let selected = index(SELECTED)?;
    let physical = u32::try_from(selected)?;
    let selection = ParticleLibrarySelection::EntryIndex(physical);
    let (snapshot, activity) =
        observe(|| particle_libraries::read_particle_libraries(&archive, selection, None))?;
    assert!(snapshot.is_selection_complete(), "the exact query succeeds");
    let [row] = snapshot.rows.as_slice() else {
        return Err("expected one physical library".into());
    };
    assert_eq!(row.identity().entry_index(), physical, "selected library");
    assert_eq!(
        activity,
        [Activity::ReadEntry(selected)],
        "the query opens only its payload and enters no producer stage or JSON writer"
    );

    let mut options = CatalogOptions::new(UNIX_EPOCH);
    options.publication_mode = CatalogPublicationMode::DiagnosticPartial;
    let (built, control) =
        observe(|| crate::build_catalog(&archive, options.with_full_provenance()))?;
    for expected in [
        Activity::Stage(CatalogStage::ReadInputs),
        Activity::ReadEntry(selected),
        Activity::ReadEntry(index(SIBLING)?),
        Activity::Stage(CatalogStage::ProjectFlareLibraries),
        Activity::ReadEntry(index(FOREIGN)?),
        Activity::SerializeCatalog,
    ] {
        assert!(
            control.contains(&expected),
            "missing producer control {expected:?}"
        );
    }
    check_foreign_failure(built.json())
}

fn check_foreign_failure(json: &[u8]) -> Result<(), Box<dyn Error>> {
    let catalog: Value = serde_json::from_slice(json)?;
    let flares = catalog
        .pointer("/exportHealth/kinds")
        .and_then(Value::as_array)
        .and_then(|kinds| {
            kinds
                .iter()
                .find(|kind| kind.get("kind").and_then(Value::as_str) == Some("flareLibraries"))
        })
        .ok_or("missing flare health")?;
    assert_eq!(
        flares
            .pointer("/sourceEntries/failedRequiredReads")
            .and_then(Value::as_u64),
        Some(1),
        "the same archive has a genuinely unreadable unrelated library"
    );
    Ok(())
}
