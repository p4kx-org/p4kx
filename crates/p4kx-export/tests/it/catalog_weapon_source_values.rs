// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::CatalogError;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, DatasetAvailability,
};
use p4kx_extraction::{Archive, CancelToken, EvidenceMode, EvidenceStatus};
use p4kx_testkit::{DataForgeBuilder, TestRecord};

use super::{Case, DcbOrigin, TestResult, WEAPON, WEAPON_ALIAS, common, database, fixture};
use crate::sdk_marker_values;

const EMPTY: u32 = WEAPON_ALIAS + 1;
const UNREADABLE: u32 = EMPTY + 1;

#[test]
fn weapon_values_keep_action_slots_containers_and_bindings() -> TestResult {
    for case in [
        Case::Unique,
        Case::SecondWeapon,
        Case::InvalidAction,
        Case::UnreadableComponent,
        Case::SecondaryMagazine,
        Case::DanglingAmmo,
        Case::RepeatedAction,
    ] {
        let (_folder, archive) = common::open(&fixture::build(case), DcbOrigin::Encrypted)?;
        let session =
            CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
        let parsed = session.parsed(None)?;
        parsed
            .values_only()
            .with_weapon_sources(WEAPON, None, |view| -> TestResult {
                assert!(
                    matches!(view.evidence, EvidenceStatus::Unassessed),
                    "{case:?}"
                );
                assert!(view.requested_languages.is_empty(), "unlocalized family");
                assert_eq!(view.build.as_ref(), archive.build(), "owner build");
                let [row] = view.rows.as_slice() else {
                    return Err("one physical owner".into());
                };
                let first = row.weapon_actions.first().ok_or("weapon actions")?;
                assert_eq!(
                    first.fire_actions().origin().evidence_mode(),
                    EvidenceMode::ValuesOnly,
                    "unassessed fire slots"
                );
                parsed.with_weapon_sources(WEAPON, None, |checked| -> TestResult {
                    let [expected] = checked.rows() else {
                        return Err("one checked owner".into());
                    };
                    let original = expected.weapon_actions.first().ok_or("checked weapon")?;
                    assert_eq!(
                        original.fire_actions().origin().contains_encrypted_source(),
                        Some(true),
                        "checked evidence is still available"
                    );
                    sdk_marker_values::check(&expected.weapon_actions, &row.weapon_actions)?;
                    sdk_marker_values::check(&expected.ammo_containers, &row.ammo_containers)?;
                    sdk_marker_values::check(&expected.ammo_bindings, &row.ammo_bindings)
                })?
            })??;
    }
    Ok(())
}

fn mixed_owners() -> DataForgeBuilder {
    let extra = |guid, name: &str| {
        TestRecord::new(
            guid,
            "EntityClassDefinition",
            format!("EntityClassDefinition.{name}"),
            format!("libs/foundry/records/entities/scitem/fixture/{name}.xml"),
        )
    };
    database()
        .record(extra(0x501, "Empty"))
        .record(extra(0x502, "Unreadable").with_instance_index(u16::MAX))
}

#[test]
fn weapon_visits_preserve_physical_aliases_probe_scope_and_read_failures() -> TestResult {
    let (_folder, archive) = common::open(&mixed_owners(), DcbOrigin::Plain)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let values = parsed.values_only();
    let guid = CatalogRecordSelection::Guid(common::guid(fixture::WEAPON).parse()?);
    let exact = CatalogRecordSelection::RecordIndex;
    let all: &[u32] = &[WEAPON, WEAPON_ALIAS];
    let failed: &[u32] = &[UNREADABLE];
    for (selection, expected, unreadable) in [
        (CatalogRecordSelection::All, all, failed),
        (guid, &[WEAPON, WEAPON_ALIAS], &[]),
        (exact(WEAPON_ALIAS), &[WEAPON_ALIAS], &[]),
        (exact(EMPTY), &[EMPTY], &[]),
        (exact(UNREADABLE), &[], &[UNREADABLE]),
        (exact(u32::MAX), &[], &[]),
    ] {
        let mut seen = Vec::new();
        let summary =
            values.visit_weapon_sources(selection, None, |index, owner| -> TestResult {
                assert!(
                    matches!(owner.evidence, EvidenceStatus::Unassessed),
                    "owner evidence"
                );
                assert_eq!(owner.rows.is_empty(), index == EMPTY, "owner {index}");
                seen.push(index);
                Ok(())
            })?;
        assert_eq!(seen, expected, "selection {selection:?}");
        assert_eq!(summary.owner_count, seen.len(), "owners");
        assert_eq!(
            summary.row_count,
            seen.iter().filter(|&&id| id != EMPTY).count(),
            "rows"
        );
        assert!(
            matches!(summary.availability, DatasetAvailability::Available),
            "declared family"
        );
        assert!(
            matches!(summary.evidence, EvidenceStatus::Unassessed),
            "visit evidence"
        );
        assert_eq!(
            summary.selection.unreadable_bodies, unreadable,
            "selection {selection:?}"
        );
    }
    values.with_weapon_sources(UNREADABLE, None, |view| {
        assert!(view.rows.is_empty(), "unreadable owner");
        assert_eq!(
            view.selection.unreadable_bodies,
            [UNREADABLE],
            "unreadable body"
        );
    })?;
    Ok(())
}

#[test]
fn callbacks_stop_on_a_visitor_error_or_cancellation() -> TestResult {
    let (_folder, archive) = common::open(&database(), DcbOrigin::Plain)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let values = parsed.values_only();
    let mut seen = Vec::new();
    let failure = values.visit_weapon_sources(
        CatalogRecordSelection::All,
        None,
        |index, _| -> TestResult {
            seen.push(index);
            Err("consumer stopped".into())
        },
    );
    assert_eq!(seen, [WEAPON], "no later callbacks");
    assert_eq!(
        failure.err().map(|error| error.to_string()).as_deref(),
        Some("consumer stopped"),
        "visitor error"
    );
    let cancel = CancelToken::new();
    seen.clear();
    let stopped = values.visit_weapon_sources(
        CatalogRecordSelection::All,
        Some(&cancel),
        |index, _| -> Result<(), CatalogError> {
            seen.push(index);
            cancel.cancel();
            Ok(())
        },
    );
    assert_eq!(seen, [WEAPON], "no later callbacks after cancellation");
    assert!(
        matches!(stopped, Err(CatalogError::Cancelled)),
        "cancelled visit"
    );
    assert!(
        matches!(
            values.with_weapon_sources(WEAPON, Some(&cancel), |_| ()),
            Err(CatalogError::Cancelled)
        ),
        "cancelled point read"
    );
    Ok(())
}

#[test]
fn changed_build_invalidates_a_values_visit_and_the_next_query() -> TestResult {
    let (folder, initial) = common::open(&database(), DcbOrigin::Encrypted)?;
    drop(initial);
    let manifest = |build| {
        p4kx_testkit::write_build_manifest(folder.path(), "test-main", "5.0.0", build, "fixture")
    };
    manifest("12345")?;
    let archive = Archive::open_with_key(
        folder.path().join("fixture.p4k"),
        Some(p4kx_testkit::test_key()),
    )?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let values = parsed.values_only();
    let result = values.visit_weapon_sources(
        CatalogRecordSelection::RecordIndex(WEAPON),
        None,
        |_, _| -> TestResult {
            manifest("12346")?;
            Ok(())
        },
    );
    let error = result.err().ok_or("visit must reject a Build change")?;
    assert!(
        matches!(
            error.downcast_ref::<CatalogError>(),
            Some(CatalogError::ArchiveChanged(_))
        ),
        "post-visit Archive check"
    );
    assert!(
        matches!(
            values.with_weapon_sources(WEAPON, None, |_| ()),
            Err(CatalogError::ArchiveChanged(_))
        ),
        "invalid session"
    );
    Ok(())
}
