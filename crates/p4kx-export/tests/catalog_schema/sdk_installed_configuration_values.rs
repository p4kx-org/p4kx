// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::CatalogError;
use p4kx_export::catalog_queries::equipment::{
    FlightConfigurationKind, InstalledConfigurationValues,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, DatasetAvailability, ParsedCatalogQueries,
};
use p4kx_extraction::{Archive, CancelToken, EvidenceStatus, SourceValueState};
use p4kx_testkit::{self as testkit, ArchiveBuilder, TestEntry};

use super::super::{SEAT_RECORD, fixture, flight_database};
use super::{
    BROKEN_SHIP_RECORD, DOCKED_RECORD, EMPTY_SHIP_RECORD, SHIP_ALIAS_RECORD, SHIP_RECORD,
    TestResult, UNREADABLE_SHIP_RECORD,
};
use crate::sdk_marker_values;

#[test]
fn installed_configuration_values_retain_physical_placements_and_failures() -> TestResult {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("installed-values.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored(r"Data\Game2.dcb", flight_database().build()).encrypted())
        .write_to(&path)?;
    let archive = Archive::open_with_key(path, Some(testkit::test_key()))?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let mut owners = Vec::new();
    let mut placements = 0;
    let mut owners_with_issues = 0;
    let summary =
        parsed
            .values_only()
            .visit_installed_configurations(None, |owner| -> TestResult {
                let index = owner.ship_record_index;
                owners.push(index);
                placements += owner.rows.len();
                owners_with_issues += usize::from(!owner.loadout_issues.is_empty());
                check_owner(&parsed, owner)
            })?;
    assert_eq!(
        owners,
        [
            SHIP_RECORD,
            SHIP_ALIAS_RECORD,
            DOCKED_RECORD,
            BROKEN_SHIP_RECORD,
            EMPTY_SHIP_RECORD,
            UNREADABLE_SHIP_RECORD
        ],
        "aliases, docked roots, resolved empty ships and failed roots retain catalog order"
    );
    assert_eq!(summary.owner_count, owners.len(), "one callback per ship");
    assert_eq!(
        summary.placement_count, placements,
        "one count per occurrence"
    );
    assert_eq!(
        summary.owners_with_issues, owners_with_issues,
        "the summary counts ships reporting resolver issues"
    );
    assert_eq!(
        summary.failed_roots,
        [UNREADABLE_SHIP_RECORD],
        "failed physical root"
    );
    assert!(
        matches!(summary.evidence, EvidenceStatus::Unassessed),
        "fleet status"
    );
    check_absences(&parsed)?;
    check_stop(&parsed)
}

#[test]
fn installed_configuration_values_preserve_encrypted_xml_positions() -> TestResult {
    let (_directory, archive) = fixture::encrypted_xml_archive()?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let checked = parsed.read_installed_configurations(SHIP_RECORD, None)?;
    let values = parsed
        .values_only()
        .read_installed_configurations(SHIP_RECORD, None)?;
    sdk_marker_values::check(&checked.rows, &values.rows)?;
    let [deck_seat, rack_seat] = checked.rows.as_slice() else {
        return Err("expected the deck seat and the seat below the empty rack".into());
    };
    for (row, path) in [(deck_seat, [0, 0]), (rack_seat, [1, 0])] {
        assert_eq!(
            row.position()
                .value()
                .ok_or("installed seat position")?
                .port_ordinals(),
            path,
            "the original XML parent and child ordinals survive",
        );
        assert_eq!(
            row.position().origin().contains_encrypted_source(),
            Some(true),
            "the checked path retains its encrypted XML selector",
        );
    }
    Ok(())
}

fn check_absences(parsed: &ParsedCatalogQueries<'_>) -> TestResult {
    for index in [SEAT_RECORD, u32::MAX] {
        let absent = parsed
            .values_only()
            .read_installed_configurations(index, None)?;
        assert_eq!(
            absent.loadout_state,
            SourceValueState::Absent,
            "non-ship {index}"
        );
        assert!(
            absent.rows.is_empty() && absent.resolution_error.is_none(),
            "no ship selected"
        );
    }
    Ok(())
}

fn check_owner(
    parsed: &ParsedCatalogQueries<'_>,
    owner: &InstalledConfigurationValues,
) -> TestResult {
    let index = owner.ship_record_index;
    let checked = parsed.read_installed_configurations(index, None)?;
    let selected = parsed
        .values_only()
        .read_installed_configurations(index, None)?;
    for actual in [owner, &selected] {
        assert_eq!(actual.loadout_state, checked.loadout_state, "ship {index}");
        assert!(
            matches!(actual.evidence, EvidenceStatus::Unassessed),
            "ship {index}"
        );
        assert!(
            matches!(actual.availability, DatasetAvailability::Available),
            "declared thrusters"
        );
        sdk_marker_values::check(&checked.rows, &actual.rows)?;
        check_failures(actual);
    }
    Ok(())
}

fn check_failures(owner: &InstalledConfigurationValues) {
    match owner.ship_record_index {
        SHIP_RECORD => assert!(
            owner.loadout_issues.contains(&"dangling_reference"),
            "the unresolved attachment remains visible in Loadout issues"
        ),
        BROKEN_SHIP_RECORD => {
            assert_eq!(owner.rows.len(), 1, "the valid sibling remains installed");
            assert!(
                owner.unreadable_configuration_bodies.iter().any(|failure| {
                    failure.record_index == BROKEN_SHIP_RECORD
                        && matches!(failure.kind, FlightConfigurationKind::Thruster)
                }),
                "the malformed component retains its physical owner and family"
            );
        }
        EMPTY_SHIP_RECORD => {
            assert!(
                owner.rows.is_empty(),
                "the resolved ship has no flight links"
            );
            assert_eq!(owner.loadout_state, SourceValueState::Present, "empty ship");
        }
        UNREADABLE_SHIP_RECORD => {
            assert!(
                owner.resolution_error.is_some(),
                "unreadable ship reports the root failure"
            );
        }
        _ => {}
    }
}

fn check_stop(parsed: &ParsedCatalogQueries<'_>) -> TestResult {
    let cancel = CancelToken::new();
    let mut seen = Vec::new();
    let result = parsed
        .values_only()
        .visit_installed_configurations(Some(&cancel), |owner| {
            seen.push(owner.ship_record_index);
            cancel.cancel();
            Ok(())
        });
    assert!(
        matches!(result, Err(CatalogError::Cancelled)),
        "the visit reports cancellation"
    );
    assert_eq!(seen, [SHIP_RECORD], "no later callbacks after cancellation");
    assert!(
        matches!(
            parsed
                .values_only()
                .read_installed_configurations(SHIP_RECORD, Some(&cancel)),
            Err(CatalogError::Cancelled)
        ),
        "selected reads honor cancellation"
    );
    seen.clear();
    let Err(error) =
        parsed
            .values_only()
            .visit_installed_configurations(None, |owner| -> TestResult {
                seen.push(owner.ship_record_index);
                Err("output failed".into())
            })
    else {
        return Err("visitor failure did not reach the caller".into());
    };
    assert_eq!(error.to_string(), "output failed", "original visitor error");
    assert_eq!(seen, [SHIP_RECORD], "no later callbacks after an error");
    let checked = parsed.read_installed_configurations(SHIP_RECORD, None)?;
    assert!(
        !checked.is_complete(),
        "checked reads still report the dangling attachment"
    );
    Ok(())
}
