// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};
use p4kx_export::{CatalogError, VariantTarget};
use p4kx_extraction::{
    Archive, CancelToken, EvidenceMode, EvidenceStatus, Guid, SourceValueState, SourcedValue,
};

use super::physical_fixture::{self, Identity, Key, Order};
use crate::commodity_v3_fixture::TestResult;
use crate::variants_fixture;

#[derive(Debug, PartialEq, Eq)]
struct Decision {
    owner: u32,
    guid: Guid,
    state: SourceValueState,
    base: Option<(u32, Guid)>,
}

fn decision(
    owner: &SourcedValue<u32>,
    guid: &SourcedValue<Guid>,
    variant: Option<&SourcedValue<VariantTarget>>,
    mode: EvidenceMode,
) -> TestResult<Decision> {
    let variant = variant.ok_or("canonical Ship decision")?;
    check_field(owner, mode);
    check_field(guid, mode);
    check_field(variant, mode);
    let base = if let Some(target) = variant.value() {
        let index = target.target_record_index();
        let id = target.guid();
        check_field(index, mode);
        check_field(&id, mode);
        Some((
            *index.value().ok_or("base index")?,
            *id.value().ok_or("base GUID")?,
        ))
    } else {
        None
    };
    Ok(Decision {
        owner: *owner.value().ok_or("Ship index")?,
        guid: *guid.value().ok_or("Ship GUID")?,
        state: variant.state(),
        base,
    })
}

fn check_field<T>(field: &SourcedValue<T>, mode: EvidenceMode) {
    let origin = field.origin();
    assert_eq!(
        origin.evidence_mode(),
        mode,
        "evidence applies to this query only"
    );
    if mode == EvidenceMode::ValuesOnly {
        assert_eq!(
            origin.contains_encrypted_source(),
            None,
            "unknown encryption"
        );
        assert!(!origin.source_set_complete(), "no completeness claim");
        assert!(
            origin.source_uses_refs().is_empty(),
            "no optional source uses"
        );
    }
}

fn compare(
    parsed: &ParsedCatalogQueries<'_>,
    selection: CatalogRecordSelection,
) -> TestResult<Vec<Decision>> {
    let values = parsed
        .values_only()
        .with_ships(selection, None, |snapshot| {
            assert!(
                matches!(snapshot.evidence, EvidenceStatus::Unassessed),
                "unassessed snapshot"
            );
            assert!(snapshot.failed_roots.is_empty(), "fixture Loadout roots");
            snapshot
                .rows
                .iter()
                .map(|row| {
                    assert!(
                        matches!(row.evidence, EvidenceStatus::Unassessed),
                        "unassessed Ship"
                    );
                    decision(
                        row.source.record_index(),
                        &row.source.guid(),
                        row.variant_of(),
                        EvidenceMode::ValuesOnly,
                    )
                })
                .collect::<TestResult<Vec<_>>>()
        })??;
    let checked = parsed.with_ships(selection, None, |snapshot| {
        snapshot
            .rows()
            .iter()
            .map(|row| {
                decision(
                    row.source().record_index(),
                    &row.source().guid(),
                    row.variant_of(),
                    EvidenceMode::Checked,
                )
            })
            .collect::<TestResult<Vec<_>>>()
    })??;
    assert_eq!(
        values, checked,
        "same physical rows, states, order and targets"
    );
    Ok(values)
}

#[test]
fn values_preserve_effective_structure_and_unfiltered_winners() -> TestResult {
    let dir = tempfile::tempdir()?;
    let archive = Archive::open_with_key(
        variants_fixture::write_archive(dir.path())?,
        Some(p4kx_testkit::test_key()),
    )?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let fleet = compare(&parsed, CatalogRecordSelection::All)?;
    assert_eq!(fleet.len(), 17, "all fixture Ships");
    assert_eq!(
        fleet.iter().filter(|row| row.base.is_some()).count(),
        8,
        "eight variants"
    );
    for row in &fleet {
        let filtered = compare(&parsed, CatalogRecordSelection::RecordIndex(row.owner))?;
        assert_eq!(
            filtered.as_slice(),
            std::slice::from_ref(row),
            "owner {}",
            row.owner
        );
    }
    Ok(())
}

#[test]
fn guid_selection_preserves_aliases_and_the_exact_base_outside_the_filter() -> TestResult {
    for key in [Key::Same, Key::Different] {
        let (_folder, archive) = physical_fixture::open(Identity::Shared, key, Order::AliasFirst)?;
        let session =
            CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let parsed = session.parsed(None)?;
        let fleet = compare(&parsed, CatalogRecordSelection::All)?;
        let [alias, base, variant] = fleet.as_slice() else {
            return Err("three physical Ships".into());
        };
        let aliases = compare(&parsed, CatalogRecordSelection::Guid(base.guid))?;
        assert!(aliases.iter().eq([alias, base]), "physical alias order");
        assert_eq!(alias.base, None, "no self-link");
        let filtered = compare(&parsed, CatalogRecordSelection::Guid(variant.guid))?;
        assert_eq!(
            filtered.as_slice(),
            std::slice::from_ref(variant),
            "unfiltered winner"
        );
        assert_eq!(
            variant.base,
            Some((base.owner, base.guid)),
            "the second physical Ship wins"
        );
    }
    Ok(())
}

#[test]
fn missing_and_malformed_explicit_patches_have_distinct_effects_on_peers() -> TestResult {
    for patch in [None, Some(b"<Patch><Part".as_slice())] {
        let (_folder, archive) = physical_fixture::open_explicit_patch(patch)?;
        let session =
            CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let parsed = session.parsed(None)?;
        let fleet = compare(&parsed, CatalogRecordSelection::All)?;
        let [base, peer, modified] = fleet.as_slice() else {
            return Err("three physical Ships".into());
        };
        let filtered = compare(&parsed, CatalogRecordSelection::RecordIndex(peer.owner))?;
        assert_eq!(
            filtered.as_slice(),
            std::slice::from_ref(peer),
            "the patch owner is outside the selection"
        );
        if patch.is_some() {
            assert!(
                fleet
                    .iter()
                    .all(|row| row.state == SourceValueState::Unreadable),
                "unreadable structure blocks peers"
            );
        } else {
            assert_eq!(
                modified.state,
                SourceValueState::Absent,
                "missing explicit patch"
            );
            assert_eq!(peer.base, Some((base.owner, base.guid)), "remaining pair");
        }
    }
    Ok(())
}

#[test]
fn callbacks_preserve_cancellation_and_archive_checks() -> TestResult {
    let (folder, archive) = physical_fixture::open_explicit_patch(None)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let values = parsed.values_only();
    let cancel = CancelToken::new();
    let absent = CatalogRecordSelection::RecordIndex(u32::MAX);
    let result = values.with_ships(absent, Some(&cancel), |snapshot| {
        assert!(snapshot.rows.is_empty(), "no matching physical record");
        cancel.cancel();
    });
    assert!(
        matches!(result, Err(CatalogError::Cancelled)),
        "callback cancellation"
    );
    let mut called = false;
    let result = values.with_ships(CatalogRecordSelection::All, Some(&cancel), |_| {
        called = true;
    });
    assert!(
        matches!(result, Err(CatalogError::Cancelled)),
        "pre-cancelled query"
    );
    assert!(!called, "no callback after cancellation");
    let result = values.with_ships(CatalogRecordSelection::All, None, |_| {
        p4kx_testkit::write_build_manifest(folder.path(), "test-main", "5.0.0", "12345", "fixture")
    });
    assert!(
        matches!(result, Err(CatalogError::ArchiveChanged(_))),
        "changed Build invalidates the callback result"
    );
    Ok(())
}
