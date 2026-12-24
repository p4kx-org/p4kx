// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::Path;

use p4kx_export::VariantTarget;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};
use p4kx_extraction::{Archive, EntryIssue, OpenOptions, SourceValueState, SourcedValue};
use p4kx_testkit::{ArchiveBuilder, DataForgeBuilder, TestEntity, TestEntry};

use super::fixture::{self, Case};
use crate::commodity_v3_fixture::TestResult;
use crate::export_health_recovery;

const VEHICLES: &str = "Scripts/Entities/Vehicles/Implementations/Xml";
const IMPLICIT: &[u8] =
    br#"<Vehicle><Modifications><Modification name="Implicit"/></Modifications></Vehicle>"#;

#[derive(Debug, PartialEq)]
struct Row {
    index: u32,
    mass: Option<f64>,
    state: SourceValueState,
    target: Option<u32>,
}

fn observed(
    index: &SourcedValue<u32>,
    mass: Option<f64>,
    decision: Option<&SourcedValue<VariantTarget>>,
) -> TestResult<Row> {
    let decision = decision.ok_or("Ship decision")?;
    Ok(Row {
        index: *index.value().ok_or("physical Record index")?,
        mass,
        state: decision.state(),
        target: decision
            .value()
            .and_then(|base| base.target_record_index().value().copied()),
    })
}

fn compare(
    parsed: &ParsedCatalogQueries<'_>,
    selection: CatalogRecordSelection,
) -> TestResult<Vec<Row>> {
    let (values, unreadable) =
        parsed
            .values_only()
            .with_ships(selection, None, |snapshot| -> TestResult<_> {
                assert!(
                    snapshot.failed_roots.is_empty(),
                    "every readable owner resolves"
                );
                let mut rows = Vec::new();
                for row in &snapshot.rows {
                    rows.push(observed(
                        row.source.record_index(),
                        row.mass.map(|mass| mass.kg),
                        row.variant_of(),
                    )?);
                }
                Ok((rows, snapshot.selection.unreadable_bodies))
            })??;
    parsed.with_ships(selection, None, |snapshot| -> TestResult {
        assert_eq!(
            snapshot.sources().coverage().unreadable_bodies,
            unreadable,
            "physical failures"
        );
        let mut checked = Vec::new();
        for row in snapshot.rows() {
            checked.push(observed(
                row.source().record_index(),
                row.mass().value().copied(),
                row.variant_of(),
            )?);
        }
        assert_eq!(
            values, checked,
            "same physical rows, mass, decisions and targets"
        );
        Ok(())
    })??;
    Ok(values)
}

fn archive(path: &Path, recover: bool) -> TestResult<Archive> {
    let mut database = p4kx_testkit::entity_schema(DataForgeBuilder::new().version(8));
    for (guid, class, definition, modification) in [
        (1, "DirectBase", "Direct", ""),
        (2, "DirectPeer", "Direct", ""),
        (3, "FallbackBase", "Subdir/Fallback", ""),
        (4, "FallbackPeer", "Subdir/Fallback", ""),
        (5, "PatchBase", "Patch", "Implicit"),
        (6, "PatchPeer", "Patch", "Implicit"),
    ] {
        let record = TestEntity::new(
            guid,
            class,
            format!("libs/foundry/records/entities/spaceships/{class}.xml"),
        )
        .attach_type("NOITEM_Vehicle")
        .vehicle(format!("{VEHICLES}/{definition}.xml"), modification)
        .record();
        database = database.record(record);
    }
    let mut bytes = ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database.build()))
        .entry(TestEntry::stored(
            format!("Data/{VEHICLES}/Direct.xml"),
            b"<Vehicle/>",
        ))
        .entry(TestEntry::stored(
            format!("Data/{VEHICLES}/Fallback.xml"),
            b"<Vehicle/>",
        ))
        .entry(TestEntry::stored(
            format!("Data/{VEHICLES}/Patch.xml"),
            IMPLICIT,
        ))
        .entry(TestEntry::stored("Data/Unrelated.xml", b"<Unrelated/>"))
        .build();
    if recover {
        export_health_recovery::remove_directory_record_and_end(&mut bytes)?;
    }
    std::fs::write(path, bytes)?;
    let archive = Archive::open_with(path, OpenOptions::new().recover(true))?;
    assert_eq!(
        archive
            .issues()
            .iter()
            .any(|(_, issue)| matches!(issue, EntryIssue::Recovered)),
        recover,
        "directory state"
    );
    Ok(archive)
}

#[test]
fn only_actual_misses_depend_on_the_recovered_directory() -> TestResult {
    for recover in [false, true] {
        let folder = tempfile::tempdir()?;
        let source = archive(&folder.path().join("Data.p4k"), recover)?;
        let session =
            CatalogQuerySession::open(&source, CatalogLanguageSelection::Selected(&[]), None)?;
        let parsed = session.parsed(None)?;
        let rows = compare(&parsed, CatalogRecordSelection::All)?;
        assert_eq!(rows.len(), 6, "all fixture Ships");
        for row in rows {
            let expected = match row.index {
                2..=5 if recover => SourceValueState::Unreadable,
                1 | 3 | 5 => SourceValueState::Present,
                _ => SourceValueState::Absent,
            };
            assert_eq!(
                row.state, expected,
                "owner {}, recovered {recover}",
                row.index
            );
            let selected = compare(&parsed, CatalogRecordSelection::RecordIndex(row.index))?;
            assert_eq!(selected, [row], "same decision outside the full selection");
        }
    }
    Ok(())
}

#[test]
fn repaired_cryxml_does_not_supply_a_comparison_digest() -> TestResult {
    for case in [Case::RepairedWithMass, Case::RepairedWithoutMass] {
        let (_folder, archive) = fixture::open(case)?;
        let session =
            CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let parsed = session.parsed(None)?;
        for selection in [
            CatalogRecordSelection::All,
            CatalogRecordSelection::RecordIndex(0),
        ] {
            let rows = compare(&parsed, selection)?;
            let [owner] = rows.as_slice() else {
                return Err("single Ship with repaired implementation".into());
            };
            assert_eq!(
                owner.state,
                SourceValueState::Unreadable,
                "lossy vehicle base"
            );
        }
    }
    Ok(())
}

#[test]
fn fleet_groups_keep_physical_rows_and_body_failures() -> TestResult {
    let (_folder, archive) = fixture::open(Case::GroupedOwners)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let rows = compare(&parsed, CatalogRecordSelection::All)?;
    assert!(
        rows.iter().map(|row| row.index).eq((2..=65).chain([1])),
        "physical order through the group boundary"
    );
    for row in rows {
        assert_eq!(row.mass, Some(f64::from(row.index)), "physical mass");
    }
    for owner in [0, 66] {
        let values = compare(&parsed, CatalogRecordSelection::RecordIndex(owner))?;
        assert!(values.is_empty(), "no replacement for an unreadable owner");
    }
    Ok(())
}
